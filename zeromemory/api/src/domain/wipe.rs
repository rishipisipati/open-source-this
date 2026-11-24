//! End causes, the wipe receipt and its counters (ws-protocol section 6).

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    Hangup,
    IdleTimeout,
    MaxDuration,
    ServerShutdown,
    EngineFailure,
    SessionEnded,
}

impl EndReason {
    pub fn close_code(self) -> u16 {
        match self {
            EndReason::Hangup => 1000,
            EndReason::ServerShutdown => 1001,
            EndReason::IdleTimeout => 4000,
            EndReason::MaxDuration => 4001,
            EndReason::EngineFailure => 4002,
            EndReason::SessionEnded => 4003,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            EndReason::Hangup => "hangup",
            EndReason::IdleTimeout => "idle_timeout",
            EndReason::MaxDuration => "max_duration",
            EndReason::ServerShutdown => "server_shutdown",
            EndReason::EngineFailure => "engine_failure",
            EndReason::SessionEnded => "session_ended",
        }
    }
}

/// How a call ended, as seen by the actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallEnd {
    /// A receipt-bearing end (W1-W7 with the receipt sent when the socket is open).
    Reason(EndReason),
    /// The socket went away (read error, close frame, missed pongs): W7 without send.
    SocketDrop,
    /// Protocol violation (1008) or frame too large (1009): wiped, no receipt.
    Protocol(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelCache {
    Unloaded,
    Deferred,
    Kept,
    NotSupported,
    Sim,
}

impl ModelCache {
    pub fn as_str(self) -> &'static str {
        match self {
            ModelCache::Unloaded => "unloaded",
            ModelCache::Deferred => "deferred",
            ModelCache::Kept => "kept",
            ModelCache::NotSupported => "not_supported",
            ModelCache::Sim => "sim",
        }
    }
}

/// W6 decision before any IO: Some(outcome) is final; None means "send keep_alive 0 now".
pub fn model_cache_decision(sim: bool, unload_setting: bool, other_calls_on_model: bool) -> Option<ModelCache> {
    if sim {
        Some(ModelCache::Sim)
    } else if !unload_setting {
        Some(ModelCache::Kept)
    } else if other_calls_on_model {
        Some(ModelCache::Deferred)
    } else {
        None
    }
}

/// The `wiped` message: counts only, never content.
#[derive(Debug, Clone, Serialize)]
pub struct Receipt {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub reason: EndReason,
    pub duration_ms: u64,
    pub turns: u32,
    pub audio_bytes_zeroed: u64,
    pub context_tokens_dropped: u64,
    pub model_cache: ModelCache,
}

/// PCM bytes zeroized during the call (in = mic, out = agent audio), cumulative.
#[derive(Debug, Default, Clone, Copy)]
pub struct AudioCounter {
    pub bytes_in: u64,
    pub bytes_out: u64,
}

impl AudioCounter {
    pub fn add_in(&mut self, n: usize) {
        self.bytes_in = self.bytes_in.saturating_add(n as u64);
    }
    pub fn add_out(&mut self, n: usize) {
        self.bytes_out = self.bytes_out.saturating_add(n as u64);
    }
    pub fn total(&self) -> u64 {
        self.bytes_in.saturating_add(self.bytes_out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decisions_and_codes() {
        assert_eq!(model_cache_decision(true, true, false), Some(ModelCache::Sim));
        assert_eq!(model_cache_decision(false, false, false), Some(ModelCache::Kept));
        assert_eq!(model_cache_decision(false, true, true), Some(ModelCache::Deferred));
        assert_eq!(model_cache_decision(false, true, false), None);
        assert_eq!(EndReason::Hangup.close_code(), 1000);
        assert_eq!(EndReason::SessionEnded.close_code(), 4003);
        let r = Receipt {
            kind: "wiped",
            reason: EndReason::IdleTimeout,
            duration_ms: 1,
            turns: 0,
            audio_bytes_zeroed: 2,
            context_tokens_dropped: 3,
            model_cache: ModelCache::NotSupported,
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["reason"], "idle_timeout");
        assert_eq!(v["model_cache"], "not_supported");
        let mut c = AudioCounter::default();
        c.add_in(640);
        c.add_out(1920);
        assert_eq!(c.total(), 2560);
    }
}
