//! Builds one `Fragment`: interns people/threads/targets, turns text into features and
//! owner-only vocabulary, and records skips. Message text is borrowed, never stored.

use rustc_hash::FxHashMap;

use super::text;
use super::{Fragment, ScanInfo};
use crate::config::Thresholds;
use crate::ids::hash_parts;
use crate::model::{
    Action, ActionKind, App, Channel, ExportInfo, FileCategory, Inference, InferenceKind, Model, Msg,
    Notice, NoticeCode, Person, Precision, Skip, SkipReason, SourceKind, Thread, ThreadKind, Ts, flags,
};

/// Stable person key: hash(app, identity). Same app + same name = same person.
pub fn person_key(app: App, identity: &str) -> u64 {
    hash_parts(&[b"person", app_tag(app), identity.as_bytes()])
}

/// Stable thread key: hash(channel, identity). Never depends on timestamps.
pub fn thread_key(channel: Channel, identity: &str) -> u64 {
    hash_parts(&[b"thread", channel_tag(channel), identity.as_bytes()])
}

pub fn app_tag(a: App) -> &'static [u8] {
    match a {
        App::Messenger => b"messenger",
        App::Instagram => b"instagram",
        App::Whatsapp => b"whatsapp",
    }
}

fn channel_tag(c: Channel) -> &'static [u8] {
    match c {
        Channel::Messenger => b"messenger",
        Channel::MessengerE2ee => b"messenger_e2ee",
        Channel::Instagram => b"instagram",
        Channel::Whatsapp => b"whatsapp",
    }
}

/// One message as a parser sees it. `text` is borrowed and dropped after `add_msg`.
pub struct RawMsg<'t> {
    pub ts: Ts,
    pub thread: u32,
    pub sender: u32,
    pub text: &'t str,
    /// Flags known from structure (MEDIA, CALL, UNSENT, ...). Text flags are added here.
    pub flags: u16,
    pub reactions: usize,
    /// Text must not be analysed (system placeholder, location, contact card...).
    pub opaque: bool,
    /// Identity of the conversation for dedupe hashing (family + participants).
    pub conv: u64,
    /// ts used for the dedupe hash (WhatsApp: truncated to the minute).
    pub hash_ts: Ts,
}

/// (redacted path, category, reason, first record index, count)
type BadRecords = (Option<String>, FileCategory, SkipReason, Option<u32>, u32);

pub struct Builder<'a> {
    pub frag: Fragment,
    pub t: &'a Thresholds,
    people: FxHashMap<u64, u32>,
    threads: FxHashMap<u64, u32>,
    targets: FxHashMap<String, u32>,
    /// Skips aggregated per (path, reason): first bad record index + count.
    bad: Vec<BadRecords>,
    notices: Vec<(NoticeCode, Option<SourceKind>, Option<u32>)>,
    pub owner: Option<String>,
}

impl<'a> Builder<'a> {
    pub fn new(file_id: &str, scan: ScanInfo, t: &'a Thresholds) -> Self {
        Builder {
            frag: Fragment { file_id: file_id.to_owned(), scan, ..Fragment::default() },
            t,
            people: FxHashMap::default(),
            threads: FxHashMap::default(),
            targets: FxHashMap::default(),
            bad: Vec::new(),
            notices: Vec::new(),
            owner: None,
        }
    }

    pub fn model(&mut self) -> &mut Model {
        &mut self.frag.model
    }

    pub fn person(&mut self, app: App, name: &str, username: Option<&str>) -> u32 {
        let identity = match (app, username) {
            (App::Instagram, Some(u)) if !u.is_empty() => u,
            _ => name,
        };
        self.person_with_identity(app, identity, name, username)
    }

    /// For people whose identity is not their display name (e.g. unsaved WhatsApp numbers).
    pub fn person_with_identity(&mut self, app: App, identity: &str, name: &str, username: Option<&str>) -> u32 {
        let key = person_key(app, identity);
        if let Some(&i) = self.people.get(&key) {
            return i;
        }
        let is_owner = self.owner.as_deref() == Some(name);
        let m = &mut self.frag.model;
        let idx = m.people.len() as u32;
        m.people.push(Person {
            key,
            app,
            name: name.to_owned(),
            username: username.map(str::to_owned),
            is_owner,
        });
        self.people.insert(key, idx);
        idx
    }

    pub fn is_owner(&self, person: u32) -> bool {
        self.frag.model.people.get(person as usize).is_some_and(|p| p.is_owner)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn thread(
        &mut self,
        channel: Channel,
        identity: &str,
        kind: ThreadKind,
        title: &str,
        participants: Vec<u32>,
        precision: Precision,
        me: Option<u32>,
    ) -> u32 {
        let key = thread_key(channel, identity);
        if let Some(&i) = self.threads.get(&key) {
            // Same thread split across message_N.json files: union participants.
            let th = &mut self.frag.model.threads[i as usize];
            for p in participants {
                if !th.participants.contains(&p) {
                    th.participants.push(p);
                }
            }
            return i;
        }
        let m = &mut self.frag.model;
        let idx = m.threads.len() as u32;
        m.threads.push(Thread {
            key,
            channel,
            kind,
            title: title.to_owned(),
            participants,
            export: 0,
            covered_until: 0,
            precision,
            me,
        });
        self.threads.insert(key, idx);
        idx
    }

    pub fn target(&mut self, name: &str) -> Option<u32> {
        let name = name.trim();
        if name.is_empty() || name.len() > 200 {
            return None;
        }
        if let Some(&i) = self.targets.get(name) {
            return Some(i);
        }
        let i = self.frag.model.targets.len() as u32;
        self.frag.model.targets.push(name.to_owned());
        self.targets.insert(name.to_owned(), i);
        Some(i)
    }

    pub fn action(&mut self, ts: Ts, kind: ActionKind, source: SourceKind, target: Option<&str>) -> bool {
        if ts <= 0 {
            return false;
        }
        let target = target.and_then(|t| self.target(t));
        self.frag.model.actions.push(Action { ts, kind, source, export: 0, target });
        true
    }

    pub fn inference(&mut self, source: SourceKind, kind: InferenceKind, label: &str) {
        let label = strip_interest_prefix(label.trim());
        if label.is_empty() || label.len() > 200 {
            return;
        }
        let m = &mut self.frag.model;
        if m.inferences.iter().any(|i| i.kind == kind && i.source == source && i.label == label) {
            return;
        }
        m.inferences.push(Inference { source, export: 0, kind, label: label.to_owned() });
    }

    /// Add one message. Text is read here and nowhere else, then dropped by the caller.
    pub fn add_msg(&mut self, raw: RawMsg<'_>) {
        if raw.ts <= 0 {
            return;
        }
        let mut f = raw.flags;
        // FROM_OWNER may be preset by the parser (WhatsApp "Which one is you?" answer).
        let from_owner = self.is_owner(raw.sender) || raw.flags & flags::FROM_OWNER != 0;
        if from_owner {
            f |= flags::FROM_OWNER;
        }
        let analyse = !raw.opaque && f & (flags::UNSENT | flags::CALL) == 0;
        let (len, words, emoji) = if analyse {
            let feat = text::features(raw.text);
            f |= feat.flags;
            (feat.len, feat.words, feat.emoji)
        } else {
            (0, 0, 0)
        };
        if analyse && from_owner {
            let ch = self.frag.model.threads.get(raw.thread as usize).map_or(0, |t| t.channel.index());
            let vocab = &mut self.frag.model.vocabulary.counts;
            let max_vocab = self.t.max_vocabulary;
            text::tokens(raw.text, self.t.max_token_chars, |tok| {
                if let Some(c) = vocab.get_mut(tok) {
                    c[ch] = c[ch].saturating_add(1);
                } else if vocab.len() < max_vocab {
                    let mut c = [0u32; 4];
                    c[ch] = 1;
                    vocab.insert(tok.to_owned(), c);
                }
            });
        }
        let sender_key = self.frag.model.people.get(raw.sender as usize).map_or(0, |p| p.key);
        let h = hash_parts(&[
            &raw.conv.to_le_bytes(),
            &sender_key.to_le_bytes(),
            &raw.hash_ts.to_le_bytes(),
            &(f & (flags::MEDIA | flags::UNSENT | flags::CALL | flags::STICKER)).to_le_bytes(),
            raw.text.as_bytes(),
        ]);
        self.frag.msg_hashes.push(h);
        self.frag.model.msgs.push(Msg {
            ts: raw.ts,
            thread: raw.thread,
            sender: raw.sender,
            len,
            words,
            flags: f,
            emoji,
            reactions: raw.reactions.min(255) as u8,
        });
    }

    /// Record a bad record inside a file (aggregated: first index + count).
    pub fn bad_record(&mut self, path: Option<&str>, cat: FileCategory, reason: SkipReason, index: usize) {
        if let Some(b) = self.bad.iter_mut().find(|b| b.0.as_deref() == path && b.2 == reason) {
            b.4 = b.4.saturating_add(1);
            return;
        }
        self.bad.push((path.map(str::to_owned), cat, reason, Some(index.min(u32::MAX as usize) as u32), 1));
    }

    /// Record a whole file/entry that could not be used.
    pub fn skip(&mut self, path: Option<&str>, cat: FileCategory, reason: SkipReason) {
        self.frag.model.skips.push(Skip {
            file_id: self.frag.file_id.clone(),
            path: path.map(str::to_owned),
            category: cat,
            reason,
            record_index: None,
            count: 1,
        });
    }

    pub fn notice(&mut self, code: NoticeCode, source: Option<SourceKind>, count: Option<u32>) {
        if let Some(n) = self.notices.iter_mut().find(|n| n.0 == code && n.1 == source) {
            if let (Some(a), Some(b)) = (n.2.as_mut(), count) {
                *a = a.saturating_add(b);
            }
            return;
        }
        self.notices.push((code, source, count));
    }

    /// Close the fragment: export info, coverage, aggregated skips and notices.
    pub fn finish(mut self, source: Option<SourceKind>, layout: &'static str, sample: bool) -> Fragment {
        let file_id = self.frag.file_id.clone();
        for (path, category, reason, record_index, count) in self.bad.drain(..) {
            self.frag.model.skips.push(Skip { file_id: file_id.clone(), path, category, reason, record_index, count });
        }
        for (code, source, count) in self.notices.drain(..) {
            self.frag.model.notices.push(Notice { code, source, count });
        }
        let m = &mut self.frag.model;
        if let Some(source) = source {
            let msg_range = m.msgs.iter().map(|x| x.ts);
            let act_range = m.actions.iter().map(|x| x.ts);
            let first = msg_range.clone().chain(act_range.clone()).min();
            let last = msg_range.chain(act_range).max();
            // Account-wide exports: every thread is covered to the last record of any kind.
            // WhatsApp: each chat only to its own last message.
            let mut per_thread: Vec<Ts> = vec![0; m.threads.len()];
            for msg in &m.msgs {
                if let Some(x) = per_thread.get_mut(msg.thread as usize) {
                    *x = (*x).max(msg.ts);
                }
            }
            for (i, th) in m.threads.iter_mut().enumerate() {
                th.covered_until = if source == SourceKind::Whatsapp { per_thread[i] } else { last.unwrap_or(0) };
            }
            m.exports.push(ExportInfo {
                key: hash_parts(&[file_id.as_bytes()]),
                source,
                layout,
                file_ids: vec![file_id],
                sample,
                owner_name: self.owner.clone().or_else(|| self.frag.scan.owner_name.clone()),
                first,
                last,
            });
        }
        self.frag.scan.source = source.or(self.frag.scan.source);
        if self.frag.scan.owner_name.is_none() {
            self.frag.scan.owner_name = self.owner.take();
        }
        self.frag
    }
}

/// "The user might be interested in Cooking" -> "Cooking".
pub fn strip_interest_prefix(s: &str) -> &str {
    for p in ["The user might be interested in ", "You might be interested in ", "Interested in "] {
        if let Some(rest) = s.strip_prefix(p) {
            return rest.trim().trim_end_matches('.');
        }
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn interest_prefix() {
        assert_eq!(super::strip_interest_prefix("The user might be interested in Cooking"), "Cooking");
        assert_eq!(super::strip_interest_prefix("Running"), "Running");
    }
}
