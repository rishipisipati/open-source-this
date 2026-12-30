//! Audit log (endpoint 22): newest first, keyset pagination on (at, id).

use axum::extract::State;
use axum::Json;
use chrono::{DateTime, Duration, Utc};

use super::auth::CurrentUser;
use super::cases::valid_member_id;
use super::params::Query;
use super::AppState;
use crate::domain::types::{AuditAction, UserRef};
use crate::error::AppResult;
use crate::model::{AuditEntry, AuditPage};
use crate::store::audit::{self as store, Filter};

/// Opaque cursor: "<unix micros>.<id>" of the last entry on the page.
fn encode_cursor(at: DateTime<Utc>, id: i64) -> String {
    format!("{}.{id}", at.timestamp_micros())
}

fn decode_cursor(s: &str) -> Option<(DateTime<Utc>, i64)> {
    let (a, b) = s.split_once('.')?;
    let at = DateTime::<Utc>::from_timestamp_micros(a.parse().ok()?)?;
    let id = b.parse().ok().filter(|v| *v >= 1)?;
    Some((at, id))
}

pub async fn list(State(st): State<AppState>, _me: CurrentUser, q: Query) -> AppResult<Json<AuditPage>> {
    let action = match q.get("action") {
        None => None,
        Some(a) => Some(AuditAction::parse(a).ok_or_else(|| q.bad("action"))?),
    };
    let member_id = match q.get("member_id") {
        None => None,
        Some(m) if valid_member_id(m) => Some(m.to_string()),
        Some(_) => return Err(q.bad("member_id")),
    };
    let start_of = |d: chrono::NaiveDate| d.and_hms_opt(0, 0, 0).map(|t| t.and_utc());
    let from = q.date("from")?.and_then(start_of);
    let to = q.date("to")?.and_then(start_of).map(|t| t + Duration::days(1));
    let before = match q.get("cursor") {
        None => None,
        Some(c) if c.len() <= 100 => Some(decode_cursor(c).ok_or_else(|| q.bad("cursor"))?),
        Some(_) => return Err(q.bad("cursor")),
    };
    let limit = q.int("limit", 1, 100)?.unwrap_or(50);
    let f = Filter {
        action,
        actor_id: q.int("actor_id", 1, i64::MAX)?,
        member_id,
        case_id: q.int("case_id", 1, i64::MAX)?,
        from,
        to,
        before,
        limit: limit + 1,
    };
    let mut rows = store::list(&st.pool, &f).await?;
    let more = rows.len() as i64 > limit;
    rows.truncate(limit as usize);
    let next_cursor = if more { rows.last().map(|r| encode_cursor(r.at, r.id)) } else { None };
    let items = rows
        .into_iter()
        .map(|r| AuditEntry {
            id: r.id,
            at: r.at,
            actor: UserRef { id: r.actor_id, name: r.actor_name, role: r.actor_role },
            action: r.action,
            case_id: r.case_id,
            member_id: r.member_id,
            policy_id: r.policy_id,
            criterion_key: r.criterion_key,
            summary: r.summary,
            before: r.before,
            after: r.after,
            note: r.note,
        })
        .collect();
    Ok(Json(AuditPage { items, next_cursor }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_round_trip() {
        let at = DateTime::<Utc>::from_timestamp_micros(1_767_106_800_123_456).expect("ts");
        let c = encode_cursor(at, 8812);
        assert_eq!(decode_cursor(&c), Some((at, 8812)));
        assert_eq!(decode_cursor("garbage"), None);
        assert_eq!(decode_cursor("1.0"), None);
    }
}
