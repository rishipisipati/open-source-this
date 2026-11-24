//! Process-wide call state, RAM only (ADR section 5): single-use tickets (sha256 -> binding),
//! the registry of open calls (one per user, global cap), wipes since boot, model refcounts for
//! deferred unloads, and the end signals used by logout and shutdown.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tokio::sync::{watch, Notify};

use crate::config::EngineMode;
use crate::domain::wipe::EndReason;

pub const TICKET_TTL: Duration = Duration::from_secs(30);
const MAX_TICKETS: usize = 10_000;

#[derive(Debug, Clone)]
pub struct Ticket {
    pub user_id: i64,
    pub session_hash: Vec<u8>,
    pub persona_id: i64,
    pub mode: EngineMode,
    pub expires: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    CallActive,
    AtCapacity,
    /// Lock poisoned or table full: fail closed.
    Unavailable,
}

pub struct CallEntry {
    pub call_id: String,
    /// Random label shown on The Vow (not linked to the user or persona).
    pub label: String,
    pub user_id: i64,
    pub mode: EngineMode,
    pub model: String,
    pub started: Instant,
    pub audio_bytes: AtomicU64,
    pub context_bytes: AtomicU64,
    /// Still counts toward the model's refcount (cleared at W6).
    pub holds_model: AtomicBool,
    end_tx: watch::Sender<Option<EndReason>>,
}

impl CallEntry {
    pub fn end(&self, reason: EndReason) {
        self.end_tx.send_if_modified(|cur| {
            if cur.is_none() {
                *cur = Some(reason);
                true
            } else {
                false
            }
        });
    }
}

#[derive(Default)]
struct Inner {
    tickets: HashMap<[u8; 32], Ticket>,
    calls: HashMap<String, Arc<CallEntry>>,
}

pub struct CallHub {
    inner: Mutex<Inner>,
    max_calls: usize,
    wipes: AtomicU64,
    emptied: Notify,
}

pub struct ResidentSnapshot {
    pub label: String,
    pub user_id: i64,
    pub elapsed_ms: u64,
    pub audio_bytes: u64,
    pub context_bytes: u64,
}

pub fn random_bytes<const N: usize>() -> Option<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).ok()?;
    Some(b)
}

pub fn ticket_hash(raw: &str) -> [u8; 32] {
    Sha256::digest(raw.as_bytes()).into()
}

impl CallHub {
    pub fn new(max_calls: usize) -> Self {
        CallHub { inner: Mutex::new(Inner::default()), max_calls, wipes: AtomicU64::new(0), emptied: Notify::new() }
    }

    fn lock(&self) -> Option<MutexGuard<'_, Inner>> {
        self.inner.lock().ok()
    }

    /// Cleanup paths must always run, even after a panic elsewhere poisoned the lock.
    fn lock_always(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn admit(&self, inner: &Inner, user_id: i64) -> Result<(), Admission> {
        if inner.calls.values().any(|c| c.user_id == user_id) {
            return Err(Admission::CallActive);
        }
        if inner.calls.len() >= self.max_calls {
            return Err(Admission::AtCapacity);
        }
        Ok(())
    }

    pub fn check_admission(&self, user_id: i64) -> Result<(), Admission> {
        let inner = self.lock().ok_or(Admission::Unavailable)?;
        self.admit(&inner, user_id)
    }

    /// Mint a ticket: returns the raw value (24 random bytes, base64url, 32 chars).
    pub fn issue_ticket(&self, t: Ticket) -> Result<String, Admission> {
        use base64::Engine as _;
        let raw_bytes = random_bytes::<24>().ok_or(Admission::Unavailable)?;
        let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw_bytes);
        let mut inner = self.lock().ok_or(Admission::Unavailable)?;
        let now = Instant::now();
        inner.tickets.retain(|_, t| t.expires > now);
        if inner.tickets.len() >= MAX_TICKETS {
            return Err(Admission::Unavailable);
        }
        inner.tickets.insert(ticket_hash(&raw), t);
        Ok(raw)
    }

    /// Consume a ticket (single use): removed whenever presented; valid only when unexpired and
    /// bound to this session.
    pub fn take_ticket(&self, raw: &str, session_hash: &[u8]) -> Option<Ticket> {
        if raw.is_empty() || raw.len() > 64 {
            return None;
        }
        let mut inner = self.lock()?;
        let t = inner.tickets.remove(&ticket_hash(raw))?;
        (t.expires > Instant::now() && t.session_hash == session_hash).then_some(t)
    }

    /// Admission re-check + registration in one critical section (closes the ticket/upgrade race).
    pub fn register(
        &self,
        user_id: i64,
        mode: EngineMode,
        model: &str,
    ) -> Result<(Arc<CallEntry>, watch::Receiver<Option<EndReason>>), Admission> {
        let id = random_bytes::<16>().ok_or(Admission::Unavailable)?;
        let label = random_bytes::<2>().ok_or(Admission::Unavailable)?;
        let mut inner = self.lock().ok_or(Admission::Unavailable)?;
        self.admit(&inner, user_id)?;
        let (end_tx, end_rx) = watch::channel(None);
        let entry = Arc::new(CallEntry {
            call_id: hex::encode(id),
            label: format!("c-{}", hex::encode(label)),
            user_id,
            mode,
            model: model.to_string(),
            started: Instant::now(),
            audio_bytes: AtomicU64::new(0),
            context_bytes: AtomicU64::new(0),
            holds_model: AtomicBool::new(true),
            end_tx,
        });
        inner.calls.insert(entry.call_id.clone(), entry.clone());
        Ok((entry, end_rx))
    }

    /// W6: stop holding the model; true when another open local call still uses it.
    pub fn release_model(&self, call_id: &str) -> bool {
        let inner = self.lock_always();
        let Some(me) = inner.calls.get(call_id) else { return false };
        me.holds_model.store(false, Ordering::SeqCst);
        inner.calls.values().any(|c| {
            c.call_id != call_id
                && c.mode == EngineMode::Local
                && c.model == me.model
                && c.holds_model.load(Ordering::SeqCst)
        })
    }

    /// W7: drop the entry and count the wipe. `wiped` = false for an upgrade that never started.
    pub fn remove(&self, call_id: &str, wiped: bool) {
        let mut inner = self.lock_always();
        if inner.calls.remove(call_id).is_some() && wiped {
            self.wipes.fetch_add(1, Ordering::SeqCst);
        }
        if inner.calls.is_empty() {
            self.emptied.notify_waiters();
        }
    }

    pub fn wipes_since_boot(&self) -> u64 {
        self.wipes.load(Ordering::SeqCst)
    }

    pub fn active(&self) -> usize {
        self.lock_always().calls.len()
    }

    pub fn snapshot(&self) -> Vec<ResidentSnapshot> {
        let inner = self.lock_always();
        let mut v: Vec<ResidentSnapshot> = inner
            .calls
            .values()
            .map(|c| ResidentSnapshot {
                label: c.label.clone(),
                user_id: c.user_id,
                elapsed_ms: c.started.elapsed().as_millis() as u64,
                audio_bytes: c.audio_bytes.load(Ordering::Relaxed),
                context_bytes: c.context_bytes.load(Ordering::Relaxed),
            })
            .collect();
        v.sort_by_key(|c| std::cmp::Reverse(c.elapsed_ms));
        v
    }

    /// Logout / session end: close that user's call (4003).
    pub fn end_user(&self, user_id: i64, reason: EndReason) {
        for c in self.lock_always().calls.values().filter(|c| c.user_id == user_id) {
            c.end(reason);
        }
    }

    /// Shutdown: every actor wipes in parallel.
    pub fn end_all(&self, reason: EndReason) {
        for c in self.lock_always().calls.values() {
            c.end(reason);
        }
    }

    /// Wait until no call is open (or the budget runs out). Returns true when empty.
    pub async fn wait_empty(&self, budget: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + budget;
        loop {
            let notified = self.emptied.notified();
            if self.active() == 0 {
                return true;
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return self.active() == 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticket(user: i64, sess: &[u8], ttl: Duration) -> Ticket {
        Ticket { user_id: user, session_hash: sess.to_vec(), persona_id: 1, mode: EngineMode::Sim, expires: Instant::now() + ttl }
    }

    #[test]
    fn tickets_are_single_use_and_session_bound() {
        let hub = CallHub::new(2);
        let raw = hub.issue_ticket(ticket(1, b"s1", TICKET_TTL)).unwrap();
        assert_eq!(raw.len(), 32);
        assert!(hub.take_ticket(&raw, b"other").is_none());
        // presenting it with the wrong session burned it
        assert!(hub.take_ticket(&raw, b"s1").is_none());
        let raw = hub.issue_ticket(ticket(1, b"s1", TICKET_TTL)).unwrap();
        assert!(hub.take_ticket(&raw, b"s1").is_some());
        assert!(hub.take_ticket(&raw, b"s1").is_none());
        let raw = hub.issue_ticket(ticket(1, b"s1", Duration::ZERO)).unwrap();
        assert!(hub.take_ticket(&raw, b"s1").is_none());
    }

    #[tokio::test]
    async fn admission_refcount_and_wipes() {
        let hub = CallHub::new(2);
        let (a, _ra) = hub.register(1, EngineMode::Local, "m").unwrap();
        assert_eq!(hub.register(1, EngineMode::Local, "m").err(), Some(Admission::CallActive));
        let (b, _rb) = hub.register(2, EngineMode::Local, "m").unwrap();
        assert_eq!(hub.register(3, EngineMode::Sim, "sim").err(), Some(Admission::AtCapacity));
        assert!(hub.release_model(&a.call_id), "b still holds m: deferred");
        assert!(!hub.release_model(&b.call_id), "last one unloads");
        hub.remove(&a.call_id, true);
        hub.end_all(EndReason::ServerShutdown);
        hub.remove(&b.call_id, true);
        assert_eq!(hub.wipes_since_boot(), 2);
        assert!(hub.wait_empty(Duration::from_millis(10)).await);
    }
}
