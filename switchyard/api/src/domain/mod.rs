//! Pure domain rules (no IO, no clock, no global RNG): time and data are arguments.
//! - `graph`: journey graph DTO, validation, compilation for the engine
//! - `rules`: segment RuleGroup validation + evaluation with predicate texts
//! - `template`: `{{ var | default: "x" }}` parse/render with line/col errors
//! - `guardrails`: frequency cap + quiet hours decisions with explained reasons
//! - `engine`: THE step function shared by simulate, seed and the live runner
//! - `replay`: replays one profile's events through the engine (simulate + seed)
//! - `simulator`: seeded synthetic profiles/events (simulate + seed_demo)
//! - `stats`: holdout uplift with Newcombe/Wilson 95% CI
//! - `hash`: deterministic holdout assignment

pub mod engine;
pub mod graph;
pub mod guardrails;
pub mod hash;
pub mod replay;
pub mod rules;
pub mod simulator;
pub mod stats;
pub mod template;

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;

/// Event-name pattern `^[a-z][a-z0-9_]{0,63}$`.
pub fn valid_event_name(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && b[0].is_ascii_lowercase()
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

/// Node-id pattern `^[A-Za-z0-9_-]{1,32}$`.
pub fn valid_node_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// RFC3339 UTC with seconds, as used in every DTO and rule comparison.
pub fn ts_string(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Round a fraction to 4 decimals (DTO convention).
pub fn round4(x: f64) -> f64 {
    if x.is_finite() {
        (x * 10_000.0).round() / 10_000.0
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Email,
    Sms,
    Push,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Email => "email",
            Channel::Sms => "sms",
            Channel::Push => "push",
        }
    }
    pub fn parse(s: &str) -> Option<Channel> {
        match s {
            "email" => Some(Channel::Email),
            "sms" => Some(Channel::Sms),
            "push" => Some(Channel::Push),
            _ => None,
        }
    }
}

/// A profile as the engine sees it (hot columns + attributes).
#[derive(Debug, Clone, Default)]
pub struct Profile {
    pub id: i64,
    pub external_id: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub timezone: String,
    pub signed_up_at: Option<DateTime<Utc>>,
    pub attributes: Map<String, Value>,
}

impl Profile {
    /// Same rule as the `display_name` generated column.
    pub fn display_name(&self) -> String {
        let full = format!(
            "{} {}",
            self.first_name.as_deref().unwrap_or(""),
            self.last_name.as_deref().unwrap_or("")
        );
        let t = full.trim();
        if t.is_empty() {
            self.external_id.clone()
        } else {
            t.to_string()
        }
    }

    /// Attribute lookup: hot columns first, then the attributes object. Missing / null -> None.
    pub fn lookup(&self, key: &str) -> Option<Value> {
        let s = |v: &Option<String>| v.as_ref().map(|x| Value::String(x.clone()));
        let v = match key {
            "email" => s(&self.email),
            "phone" => s(&self.phone),
            "first_name" => s(&self.first_name),
            "last_name" => s(&self.last_name),
            "name" => Some(Value::String(self.display_name())),
            "external_id" => Some(Value::String(self.external_id.clone())),
            "timezone" => Some(Value::String(self.timezone.clone())),
            "signed_up_at" => self.signed_up_at.map(|t| Value::String(ts_string(t))),
            _ => self.attributes.get(key).cloned(),
        };
        v.filter(|v| !v.is_null())
    }

    pub fn unsubscribed(&self) -> bool {
        matches!(self.attributes.get("unsubscribed"), Some(Value::Bool(true)))
    }
}

/// Interned event names (u16 ids) so replay compares integers, not strings.
#[derive(Debug, Default, Clone)]
pub struct Names {
    map: HashMap<String, u16>,
    list: Vec<String>,
}

impl Names {
    pub fn intern(&mut self, s: &str) -> u16 {
        if let Some(i) = self.map.get(s) {
            return *i;
        }
        let i = u16::try_from(self.list.len()).unwrap_or(u16::MAX);
        self.map.insert(s.to_string(), i);
        self.list.push(s.to_string());
        i
    }
    pub fn get(&self, s: &str) -> Option<u16> {
        self.map.get(s).copied()
    }
    pub fn name(&self, i: u16) -> &str {
        self.list.get(usize::from(i)).map_or("", String::as_str)
    }
}

/// One event in a profile's history.
#[derive(Debug, Clone, Copy)]
pub struct Ev {
    pub ts: DateTime<Utc>,
    pub name: u16,
}

/// One profile's events, sorted by ts (ascending).
#[derive(Debug, Clone, Copy)]
pub struct History<'a> {
    pub events: &'a [Ev],
    pub names: &'a Names,
}

impl<'a> History<'a> {
    pub fn new(events: &'a [Ev], names: &'a Names) -> Self {
        History { events, names }
    }
    /// Number of `name` events with from <= ts <= to.
    pub fn count(&self, name: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> i64 {
        let Some(id) = self.names.get(name) else { return 0 };
        let start = self.events.partition_point(|e| e.ts < from);
        let mut n = 0;
        for e in &self.events[start..] {
            if e.ts > to {
                break;
            }
            if e.name == id {
                n += 1;
            }
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn patterns() {
        assert!(valid_event_name("add_to_cart"));
        assert!(!valid_event_name("Add"));
        assert!(!valid_event_name(""));
        assert!(valid_node_id("msg-1_a"));
        assert!(!valid_node_id("a b"));
    }

    #[test]
    fn history_counts_window_inclusive() {
        let mut names = Names::default();
        let s = names.intern("session_start");
        let p = names.intern("purchase");
        let t = |h| Utc.with_ymd_and_hms(2026, 11, 1, h, 0, 0).single().unwrap_or_default();
        let evs = vec![Ev { ts: t(1), name: s }, Ev { ts: t(2), name: p }, Ev { ts: t(3), name: s }];
        let h = History::new(&evs, &names);
        assert_eq!(h.count("session_start", t(1), t(3)), 2);
        assert_eq!(h.count("session_start", t(2), t(3)), 1);
        assert_eq!(h.count("unknown", t(0), t(9)), 0);
    }

    #[test]
    fn display_name_falls_back_to_external_id() {
        let mut p = Profile { external_id: "u_1".into(), ..Default::default() };
        assert_eq!(p.display_name(), "u_1");
        p.first_name = Some("Ada".into());
        assert_eq!(p.display_name(), "Ada");
        assert_eq!(p.lookup("first_name"), Some(Value::String("Ada".into())));
        assert_eq!(p.lookup("plan"), None);
    }
}
