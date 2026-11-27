//! Delivery guardrails: contactability, frequency cap (rolling window over the profile's queued +
//! sent messages, all journeys) and quiet hours in the profile's timezone. Every non-send decision
//! carries a human explanation for the trace and the outbox.

use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::Serialize;

use super::{Channel, Profile};

#[derive(Debug, Clone, PartialEq)]
pub struct Guardrails {
    pub cap_enabled: bool,
    pub cap_max_messages: i64,
    pub cap_window_hours: i64,
    pub quiet_enabled: bool,
    pub quiet_start: NaiveTime,
    pub quiet_end: NaiveTime,
    pub quiet_channels: Vec<Channel>,
    pub default_timezone: String,
}

impl Default for Guardrails {
    fn default() -> Self {
        Guardrails {
            cap_enabled: true,
            cap_max_messages: 2,
            cap_window_hours: 24,
            quiet_enabled: true,
            quiet_start: NaiveTime::from_hms_opt(22, 0, 0).unwrap_or_default(),
            quiet_end: NaiveTime::from_hms_opt(8, 0, 0).unwrap_or_default(),
            quiet_channels: vec![Channel::Sms, Channel::Push],
            default_timezone: "UTC".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    FrequencyCap,
    NoContact,
    Unsubscribed,
    RenderError,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::FrequencyCap => "frequency_cap",
            Reason::NoContact => "no_contact",
            Reason::Unsubscribed => "unsubscribed",
            Reason::RenderError => "render_error",
        }
    }
    pub fn parse(s: &str) -> Option<Reason> {
        match s {
            "frequency_cap" => Some(Reason::FrequencyCap),
            "no_contact" => Some(Reason::NoContact),
            "unsubscribed" => Some(Reason::Unsubscribed),
            "render_error" => Some(Reason::RenderError),
            _ => None,
        }
    }
}

/// A message already queued/sent to the profile (any journey), for the cap.
#[derive(Debug, Clone, PartialEq)]
pub struct LedgerEntry {
    pub at: DateTime<Utc>,
    pub template_name: String,
    pub outbox_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    Send,
    Suppress { reason: Reason, text: String, caused_by: Option<i64> },
    Defer { until: DateTime<Utc>, text: String },
}

/// Parse an IANA timezone name.
pub fn parse_tz(name: &str) -> Option<Tz> {
    name.parse::<Tz>().ok()
}

/// Profile timezone, falling back to the default, then UTC.
pub fn profile_tz(g: &Guardrails, p: &Profile) -> Tz {
    parse_tz(&p.timezone).or_else(|| parse_tz(&g.default_timezone)).unwrap_or(Tz::UTC)
}

/// Before rendering: can this profile be reached on the channel at all?
pub fn contact_check(channel: Channel, p: &Profile) -> Option<(Reason, String)> {
    if p.unsubscribed() {
        return Some((Reason::Unsubscribed, "Profile is unsubscribed (unsubscribed = true)".into()));
    }
    let missing = match channel {
        Channel::Email => p.email.as_deref().is_none_or(str::is_empty).then_some("email address"),
        Channel::Sms => p.phone.as_deref().is_none_or(str::is_empty).then_some("phone number"),
        Channel::Push => matches!(p.attributes.get("push_enabled"), Some(serde_json::Value::Bool(false)))
            .then_some("push permission"),
    };
    missing.map(|m| (Reason::NoContact, format!("No {m} for {}", channel.as_str())))
}

fn in_quiet(start: NaiveTime, end: NaiveTime, t: NaiveTime) -> bool {
    if start == end {
        false
    } else if start < end {
        t >= start && t < end
    } else {
        t >= start || t < end
    }
}

/// End of the current quiet period (next local `end` time), as UTC.
fn quiet_end_after(tz: Tz, end: NaiveTime, at: DateTime<Utc>) -> DateTime<Utc> {
    let local = at.with_timezone(&tz);
    let mut day = local.date_naive();
    if local.time() >= end {
        day = day.succ_opt().unwrap_or(day);
    }
    let naive = day.and_time(end);
    // DST gaps: take the earliest valid instant, else shift an hour.
    tz.from_local_datetime(&naive)
        .earliest()
        .or_else(|| tz.from_local_datetime(&(naive + Duration::hours(1))).earliest())
        .map_or(at + Duration::hours(1), |t| t.with_timezone(&Utc))
}

/// At send time (after contact + render passed): quiet hours (defer, only when `allow_defer`) then the cap.
pub fn delivery_check(g: &Guardrails, channel: Channel, p: &Profile, ledger: &[LedgerEntry], at: DateTime<Utc>, allow_defer: bool) -> Decision {
    if allow_defer && g.quiet_enabled && g.quiet_channels.contains(&channel) {
        let tz = profile_tz(g, p);
        let local = at.with_timezone(&tz).time();
        if in_quiet(g.quiet_start, g.quiet_end, local) {
            let until = quiet_end_after(tz, g.quiet_end, at);
            let text = format!(
                "Deferred until {} ({}): quiet hours {}-{}",
                g.quiet_end.format("%H:%M"),
                tz.name(),
                g.quiet_start.format("%H:%M"),
                g.quiet_end.format("%H:%M")
            );
            return Decision::Defer { until, text };
        }
    }
    if g.cap_enabled {
        let from = at - Duration::hours(g.cap_window_hours);
        let mut n = 0i64;
        let mut last: Option<&LedgerEntry> = None;
        for e in ledger.iter().filter(|e| e.at > from && e.at <= at) {
            n += 1;
            if last.is_none_or(|l| e.at >= l.at) {
                last = Some(e);
            }
        }
        if n >= g.cap_max_messages {
            let tz = profile_tz(g, p);
            let (name, when, id) = last.map_or((String::new(), String::new(), None), |l| {
                (l.template_name.clone(), l.at.with_timezone(&tz).format("%H:%M").to_string(), l.outbox_id)
            });
            let text = format!(
                "Frequency cap {} / {} h hit by '{}' at {}",
                g.cap_max_messages, g.cap_window_hours, name, when
            );
            return Decision::Suppress { reason: Reason::FrequencyCap, text, caused_by: id };
        }
    }
    Decision::Send
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&Utc)).unwrap_or_default()
    }

    fn berlin() -> Profile {
        Profile { id: 1, external_id: "u".into(), email: Some("a@b.co".into()), timezone: "Europe/Berlin".into(), ..Default::default() }
    }

    #[test]
    fn quiet_hours_defer_to_local_end() {
        let g = Guardrails::default();
        // 23:30 in Berlin (UTC+1 in November) -> deferred until 08:00 Berlin = 07:00Z next day.
        let d = delivery_check(&g, Channel::Push, &berlin(), &[], t("2026-11-20T22:30:00Z"), true);
        match d {
            Decision::Defer { until, text } => {
                assert_eq!(until, t("2026-11-21T07:00:00Z"));
                assert!(text.starts_with("Deferred until 08:00 (Europe/Berlin)"), "{text}");
            }
            other => panic!("{other:?}"),
        }
        // 06:00 local is also quiet, ends the same day.
        let d = delivery_check(&g, Channel::Push, &berlin(), &[], t("2026-11-21T05:00:00Z"), true);
        assert!(matches!(d, Decision::Defer { until, .. } if until == t("2026-11-21T07:00:00Z")));
        // Email is not a quiet channel by default; deferral disabled on the retry.
        assert_eq!(delivery_check(&g, Channel::Email, &berlin(), &[], t("2026-11-20T22:30:00Z"), true), Decision::Send);
        assert_eq!(delivery_check(&g, Channel::Push, &berlin(), &[], t("2026-11-20T22:30:00Z"), false), Decision::Send);
        assert!(!in_quiet(NaiveTime::default(), NaiveTime::default(), NaiveTime::default()));
    }

    #[test]
    fn frequency_cap_explains_the_cause() {
        let g = Guardrails::default();
        let ledger = vec![
            LedgerEntry { at: t("2026-11-20T08:02:00Z"), template_name: "Welcome #1".into(), outbox_id: Some(7) },
            LedgerEntry { at: t("2026-11-19T07:00:00Z"), template_name: "Old".into(), outbox_id: Some(3) },
            LedgerEntry { at: t("2026-11-20T09:00:00Z"), template_name: "Tips".into(), outbox_id: Some(9) },
        ];
        match delivery_check(&g, Channel::Email, &berlin(), &ledger, t("2026-11-20T10:00:00Z"), true) {
            Decision::Suppress { reason, text, caused_by } => {
                assert_eq!(reason, Reason::FrequencyCap);
                assert_eq!(text, "Frequency cap 2 / 24 h hit by 'Tips' at 10:00");
                assert_eq!(caused_by, Some(9));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(delivery_check(&g, Channel::Email, &berlin(), &ledger[..1], t("2026-11-20T10:00:00Z"), true), Decision::Send);
    }

    #[test]
    fn contactability() {
        let mut p = berlin();
        assert_eq!(contact_check(Channel::Email, &p), None);
        assert_eq!(contact_check(Channel::Sms, &p).map(|r| r.0), Some(Reason::NoContact));
        p.attributes.insert("unsubscribed".into(), serde_json::json!(true));
        assert_eq!(contact_check(Channel::Email, &p).map(|r| r.0), Some(Reason::Unsubscribed));
        p.timezone = "Not/AZone".into();
        assert_eq!(profile_tz(&Guardrails::default(), &p), Tz::UTC);
    }
}
