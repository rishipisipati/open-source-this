//! Append-only audit log (UPDATE/DELETE/TRUNCATE are rejected by triggers).

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgExecutor;

use crate::domain::types::{AuditAction, Role};
use crate::error::AppResult;

/// One audit row to write (in the same transaction as the change it records).
#[derive(Debug, Clone)]
pub struct Entry {
    pub at: Option<DateTime<Utc>>,
    pub actor_id: i64,
    pub actor_role: Role,
    pub action: AuditAction,
    pub case_id: Option<i64>,
    pub member_id: Option<String>,
    pub policy_id: Option<i64>,
    pub criterion_key: Option<String>,
    pub summary: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub note: Option<String>,
}

pub async fn insert(db: impl PgExecutor<'_>, e: &Entry) -> AppResult<()> {
    insert_many(db, std::slice::from_ref(e)).await
}

/// Bulk insert (one round trip). Rows without `at` get now().
pub async fn insert_many(db: impl PgExecutor<'_>, rows: &[Entry]) -> AppResult<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let at: Vec<Option<DateTime<Utc>>> = rows.iter().map(|r| r.at).collect();
    let actor: Vec<i64> = rows.iter().map(|r| r.actor_id).collect();
    let role: Vec<Role> = rows.iter().map(|r| r.actor_role).collect();
    let action: Vec<AuditAction> = rows.iter().map(|r| r.action).collect();
    let case_id: Vec<Option<i64>> = rows.iter().map(|r| r.case_id).collect();
    let member: Vec<Option<String>> = rows.iter().map(|r| r.member_id.clone()).collect();
    let policy: Vec<Option<i64>> = rows.iter().map(|r| r.policy_id).collect();
    let key: Vec<Option<String>> = rows.iter().map(|r| r.criterion_key.clone()).collect();
    let summary: Vec<String> = rows.iter().map(|r| r.summary.clone()).collect();
    let before: Vec<Option<String>> = rows.iter().map(|r| r.before.as_ref().map(Value::to_string)).collect();
    let after: Vec<Option<String>> = rows.iter().map(|r| r.after.as_ref().map(Value::to_string)).collect();
    let note: Vec<Option<String>> = rows.iter().map(|r| r.note.clone()).collect();
    sqlx::query!(
        "INSERT INTO audit_log (at, actor_id, actor_role, action, case_id, member_id, policy_id, criterion_key,
                                summary, before, after, note)
         SELECT COALESCE(u.at, now()), u.actor, u.role, u.action, u.case_id, u.member, u.policy, u.key, u.summary,
                u.before::jsonb, u.after::jsonb, u.note
         FROM UNNEST($1::timestamptz[], $2::int8[], $3::user_role[], $4::audit_action[], $5::int8[], $6::text[],
                     $7::int8[], $8::text[], $9::text[], $10::text[], $11::text[], $12::text[])
              AS u(at, actor, role, action, case_id, member, policy, key, summary, before, after, note)",
        &at as &[Option<DateTime<Utc>>],
        &actor,
        &role as &[Role],
        &action as &[AuditAction],
        &case_id as &[Option<i64>],
        &member as &[Option<String>],
        &policy as &[Option<i64>],
        &key as &[Option<String>],
        &summary,
        &before as &[Option<String>],
        &after as &[Option<String>],
        &note as &[Option<String>]
    )
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Row {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub actor_id: i64,
    pub actor_name: String,
    pub actor_role: Role,
    pub action: AuditAction,
    pub case_id: Option<i64>,
    pub member_id: Option<String>,
    pub policy_id: Option<i64>,
    pub criterion_key: Option<String>,
    pub summary: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub action: Option<AuditAction>,
    pub actor_id: Option<i64>,
    pub member_id: Option<String>,
    pub case_id: Option<i64>,
    pub from: Option<DateTime<Utc>>,
    /// Exclusive upper bound.
    pub to: Option<DateTime<Utc>>,
    /// Keyset: entries strictly older than (at, id).
    pub before: Option<(DateTime<Utc>, i64)>,
    pub limit: i64,
}

pub async fn list(db: impl PgExecutor<'_>, f: &Filter) -> AppResult<Vec<Row>> {
    let (cur_at, cur_id) = f.before.map_or((None, None), |(a, i)| (Some(a), Some(i)));
    Ok(sqlx::query_as!(
        Row,
        r#"SELECT a.id, a.at, a.actor_id, u.name AS actor_name, a.actor_role AS "actor_role: Role",
                  a.action AS "action: AuditAction", a.case_id, a.member_id, a.policy_id, a.criterion_key,
                  a.summary, a.before, a.after, a.note
           FROM audit_log a JOIN users u ON u.id = a.actor_id
           WHERE ($1::audit_action IS NULL OR a.action = $1)
             AND ($2::int8 IS NULL OR a.actor_id = $2)
             AND ($3::text IS NULL OR a.member_id = $3)
             AND ($4::int8 IS NULL OR a.case_id = $4)
             AND ($5::timestamptz IS NULL OR a.at >= $5)
             AND ($6::timestamptz IS NULL OR a.at < $6)
             AND ($7::timestamptz IS NULL OR (a.at, a.id) < ($7, $8::int8))
           ORDER BY a.at DESC, a.id DESC
           LIMIT $9"#,
        f.action as Option<AuditAction>,
        f.actor_id,
        f.member_id,
        f.case_id,
        f.from,
        f.to,
        cur_at,
        cur_id,
        f.limit
    )
    .fetch_all(db)
    .await?)
}
