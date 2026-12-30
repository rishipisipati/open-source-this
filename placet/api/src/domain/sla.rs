//! Regulatory clocks: expedited 72 h, standard 7 x 24 h from receipt (exact hours, UTC).
//! `now` is always a parameter; the API echoes it as `as_of`.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;

use super::types::Urgency;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SlaState {
    OnTrack,
    DueSoon,
    Overdue,
    Met,
    Missed,
}

impl SlaState {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "on_track" => Some(SlaState::OnTrack),
            "due_soon" => Some(SlaState::DueSoon),
            "overdue" => Some(SlaState::Overdue),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Sla {
    pub due_at: DateTime<Utc>,
    pub state: SlaState,
}

pub fn window(u: Urgency) -> Duration {
    match u {
        Urgency::Expedited => Duration::hours(72),
        Urgency::Standard => Duration::hours(168),
    }
}

pub fn due_at(received: DateTime<Utc>, u: Urgency) -> DateTime<Utc> {
    received + window(u)
}

/// Undecided: overdue at/after due; due_soon when under 25% of the window is left; else on_track.
/// Decided: met when decided by due_at, else missed.
pub fn state(received: DateTime<Utc>, due: DateTime<Utc>, decided: Option<DateTime<Utc>>, now: DateTime<Utc>) -> SlaState {
    if let Some(d) = decided {
        return if d <= due { SlaState::Met } else { SlaState::Missed };
    }
    let left = due - now;
    if left <= Duration::zero() {
        SlaState::Overdue
    } else if left * 4 < due - received {
        SlaState::DueSoon
    } else {
        SlaState::OnTrack
    }
}

pub fn sla(received: DateTime<Utc>, due: DateTime<Utc>, decided: Option<DateTime<Utc>>, now: DateTime<Utc>) -> Sla {
    Sla { due_at: due, state: state(received, due, decided, now) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn windows_and_states() {
        let r = Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).single().expect("ts");
        let exp = due_at(r, Urgency::Expedited);
        let std = due_at(r, Urgency::Standard);
        assert_eq!(exp - r, Duration::hours(72));
        assert_eq!(std - r, Duration::days(7));
        // 25% of 72 h = 18 h
        assert_eq!(state(r, exp, None, exp - Duration::hours(19)), SlaState::OnTrack);
        assert_eq!(state(r, exp, None, exp - Duration::hours(18)), SlaState::OnTrack);
        assert_eq!(state(r, exp, None, exp - Duration::hours(17)), SlaState::DueSoon);
        assert_eq!(state(r, exp, None, exp), SlaState::Overdue);
        assert_eq!(state(r, exp, None, exp + Duration::minutes(1)), SlaState::Overdue);
        assert_eq!(state(r, std, Some(std), std + Duration::days(3)), SlaState::Met);
        assert_eq!(state(r, std, Some(std + Duration::seconds(1)), std), SlaState::Missed);
    }
}
