//! Bulk writes for ingest and the live runner (UNNEST: one round trip per table per batch).

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use std::collections::HashMap;

use crate::error::AppResult;

/// One profile upsert (traits already split into hot columns and attributes).
#[derive(Debug, Clone, Default)]
pub struct ProfileUpsert {
    pub external_id: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub timezone: Option<String>,
    pub signed_up_at: Option<DateTime<Utc>>,
    pub attributes: Value,
    pub last_event_at: Option<DateTime<Utc>>,
}

/// Upsert by external id; returns external_id -> id and how many were created.
pub async fn upsert_profiles(conn: &mut PgConnection, rows: &[ProfileUpsert]) -> AppResult<(HashMap<String, i64>, i64)> {
    let ext: Vec<String> = rows.iter().map(|r| r.external_id.clone()).collect();
    let email: Vec<Option<String>> = rows.iter().map(|r| r.email.clone()).collect();
    let phone: Vec<Option<String>> = rows.iter().map(|r| r.phone.clone()).collect();
    let first: Vec<Option<String>> = rows.iter().map(|r| r.first_name.clone()).collect();
    let last: Vec<Option<String>> = rows.iter().map(|r| r.last_name.clone()).collect();
    let tz: Vec<Option<String>> = rows.iter().map(|r| r.timezone.clone()).collect();
    let signed: Vec<Option<DateTime<Utc>>> = rows.iter().map(|r| r.signed_up_at).collect();
    let attrs: Vec<Value> = rows.iter().map(|r| r.attributes.clone()).collect();
    let last_ev: Vec<Option<DateTime<Utc>>> = rows.iter().map(|r| r.last_event_at).collect();
    let out = sqlx::query!(
        r#"WITH u AS (
               SELECT * FROM UNNEST($1::text[], $2::text[], $3::text[], $4::text[], $5::text[], $6::text[],
                                    $7::timestamptz[], $8::jsonb[], $9::timestamptz[])
                 AS u(ext, email, phone, first_name, last_name, tz, signed_up_at, attrs, last_event_at))
           INSERT INTO profiles (external_id, email, phone, first_name, last_name, timezone, signed_up_at, attributes, last_event_at)
           SELECT ext, email, phone, first_name, last_name, coalesce(tz, 'UTC'), signed_up_at, attrs, last_event_at FROM u
           ON CONFLICT (external_id) DO UPDATE SET
               email = coalesce(EXCLUDED.email, profiles.email),
               phone = coalesce(EXCLUDED.phone, profiles.phone),
               first_name = coalesce(EXCLUDED.first_name, profiles.first_name),
               last_name = coalesce(EXCLUDED.last_name, profiles.last_name),
               timezone = coalesce((SELECT u.tz FROM u WHERE u.ext = EXCLUDED.external_id LIMIT 1), profiles.timezone),
               signed_up_at = coalesce(EXCLUDED.signed_up_at, profiles.signed_up_at),
               attributes = profiles.attributes || EXCLUDED.attributes,
               last_event_at = greatest(profiles.last_event_at, EXCLUDED.last_event_at),
               updated_at = now()
           RETURNING id, external_id, (xmax = 0) AS "inserted!""#,
        &ext,
        &email as &[Option<String>],
        &phone as &[Option<String>],
        &first as &[Option<String>],
        &last as &[Option<String>],
        &tz as &[Option<String>],
        &signed as &[Option<DateTime<Utc>>],
        &attrs,
        &last_ev as &[Option<DateTime<Utc>>]
    )
    .fetch_all(&mut *conn)
    .await?;
    let created = out.iter().filter(|r| r.inserted).count();
    Ok((out.into_iter().map(|r| (r.external_id, r.id)).collect(), i64::try_from(created).unwrap_or(0)))
}

#[derive(Debug, Clone)]
pub struct EventInsert {
    pub profile_id: i64,
    pub name: String,
    pub ts: DateTime<Utc>,
    pub props: Value,
    pub client_id: Option<String>,
}

/// Insert events (duplicates by client_id skipped) and bump the catalog. Returns accepted count.
/// `processed` marks them as already seen by the runner (historic seed data).
pub async fn insert_events(conn: &mut PgConnection, rows: &[EventInsert], processed: bool) -> AppResult<i64> {
    let pid: Vec<i64> = rows.iter().map(|r| r.profile_id).collect();
    let name: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
    let ts: Vec<DateTime<Utc>> = rows.iter().map(|r| r.ts).collect();
    let props: Vec<Value> = rows.iter().map(|r| r.props.clone()).collect();
    let cid: Vec<Option<String>> = rows.iter().map(|r| r.client_id.clone()).collect();
    let accepted = sqlx::query!(
        r#"INSERT INTO events (profile_id, name, ts, props, client_id, processed_at)
           SELECT p, n, t, pr, c, CASE WHEN $6 THEN now() END
           FROM UNNEST($1::int8[], $2::text[], $3::timestamptz[], $4::jsonb[], $5::text[]) AS u(p, n, t, pr, c)
           ON CONFLICT (client_id) WHERE client_id IS NOT NULL DO NOTHING
           RETURNING name, ts"#,
        &pid,
        &name,
        &ts,
        &props,
        &cid as &[Option<String>],
        processed
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut agg: HashMap<String, (i64, DateTime<Utc>)> = HashMap::new();
    for r in &accepted {
        let e = agg.entry(r.name.clone()).or_insert((0, r.ts));
        e.0 += 1;
        e.1 = e.1.max(r.ts);
    }
    let (names, rest): (Vec<String>, Vec<(i64, DateTime<Utc>)>) = agg.into_iter().unzip();
    let (totals, seen): (Vec<i64>, Vec<DateTime<Utc>>) = rest.into_iter().unzip();
    sqlx::query!(
        "INSERT INTO event_types (name, total, last_seen_at)
         SELECT * FROM UNNEST($1::text[], $2::int8[], $3::timestamptz[])
         ON CONFLICT (name) DO UPDATE SET total = event_types.total + EXCLUDED.total,
             last_seen_at = greatest(event_types.last_seen_at, EXCLUDED.last_seen_at)",
        &names,
        &totals,
        &seen
    )
    .execute(&mut *conn)
    .await?;
    Ok(i64::try_from(accepted.len()).unwrap_or(0))
}

// ------------------------------------------------------------------ runner

pub struct LiveVersion {
    pub journey_id: i64,
    pub version: i32,
    pub graph: Value,
    pub is_current: bool,
}

/// Graphs of every version of live journeys (enrollments may be pinned to older versions).
pub async fn live_versions(db: impl PgExecutor<'_>) -> AppResult<Vec<LiveVersion>> {
    Ok(sqlx::query_as!(
        LiveVersion,
        r#"SELECT v.journey_id, v.version, v.graph, (v.version = j.live_version) AS "is_current!"
           FROM journey_versions v JOIN journeys j ON j.id = v.journey_id
           WHERE j.status = 'live'"#
    )
    .fetch_all(db)
    .await?)
}

#[derive(Debug, Clone)]
pub struct UnprocessedEvent {
    pub id: i64,
    pub profile_id: i64,
    pub name: String,
    pub ts: DateTime<Utc>,
}

pub async fn claim_events(conn: &mut PgConnection, limit: i64) -> AppResult<Vec<UnprocessedEvent>> {
    Ok(sqlx::query_as!(
        UnprocessedEvent,
        "SELECT id, profile_id, name, ts FROM events WHERE processed_at IS NULL ORDER BY id LIMIT $1 FOR UPDATE SKIP LOCKED",
        limit
    )
    .fetch_all(&mut *conn)
    .await?)
}

pub async fn mark_processed(conn: &mut PgConnection, ids: &[i64]) -> AppResult<()> {
    sqlx::query!("UPDATE events SET processed_at = now() WHERE id = ANY($1)", ids).execute(&mut *conn).await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct EnrollmentRow {
    pub id: i64,
    pub journey_id: i64,
    pub version: i32,
    pub profile_id: i64,
    pub status: String,
    pub node_id: String,
    pub wake_at: Option<DateTime<Utc>>,
    pub waiting_event: Option<String>,
    pub holdout_arm: Option<String>,
    pub entered_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub converted_at: Option<DateTime<Utc>>,
    pub next_seq: i32,
}

/// All enrollments of these profiles in these journeys, locked (entry order).
pub async fn lock_enrollments(conn: &mut PgConnection, profiles: &[i64], journeys: &[i64]) -> AppResult<Vec<EnrollmentRow>> {
    Ok(sqlx::query_as!(
        EnrollmentRow,
        r#"SELECT e.id, e.journey_id, e.version, e.profile_id, e.status, e.node_id, e.wake_at, e.waiting_event,
                  e.holdout_arm, e.entered_at, e.completed_at, e.converted_at,
                  (SELECT coalesce(max(s.seq) + 1, 0) FROM enrollment_steps s WHERE s.enrollment_id = e.id) AS "next_seq!"
           FROM enrollments e WHERE e.profile_id = ANY($1) AND e.journey_id = ANY($2)
           ORDER BY e.entered_at, e.id FOR UPDATE OF e"#,
        profiles,
        journeys
    )
    .fetch_all(&mut *conn)
    .await?)
}

/// Due active enrollments of live journeys, locked; other runners skip them.
pub async fn claim_due(conn: &mut PgConnection, now: DateTime<Utc>, limit: i64) -> AppResult<Vec<EnrollmentRow>> {
    Ok(sqlx::query_as!(
        EnrollmentRow,
        r#"SELECT e.id, e.journey_id, e.version, e.profile_id, e.status, e.node_id, e.wake_at, e.waiting_event,
                  e.holdout_arm, e.entered_at, e.completed_at, e.converted_at,
                  (SELECT coalesce(max(s.seq) + 1, 0) FROM enrollment_steps s WHERE s.enrollment_id = e.id) AS "next_seq!"
           FROM enrollments e JOIN journeys j ON j.id = e.journey_id
           WHERE e.status = 'active' AND e.wake_at <= $1 AND j.status = 'live'
           ORDER BY e.wake_at LIMIT $2 FOR UPDATE OF e SKIP LOCKED"#,
        now,
        limit
    )
    .fetch_all(&mut *conn)
    .await?)
}

/// Latest enrollment status per profile in one journey (segment-only entries).
pub async fn latest_status(conn: &mut PgConnection, journey_id: i64) -> AppResult<HashMap<i64, String>> {
    let rows = sqlx::query!(
        "SELECT DISTINCT ON (profile_id) profile_id, status FROM enrollments WHERE journey_id = $1
         ORDER BY profile_id, entered_at DESC, id DESC",
        journey_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.profile_id, r.status)).collect())
}

pub async fn try_lock(conn: &mut PgConnection, key: i64) -> AppResult<bool> {
    Ok(sqlx::query_scalar!(r#"SELECT pg_try_advisory_xact_lock($1) AS "ok!""#, key).fetch_one(&mut *conn).await?)
}

#[derive(Debug, Clone, Default)]
pub struct EnrollmentWrite {
    pub journey_id: i64,
    pub version: i32,
    pub profile_id: i64,
    pub status: String,
    pub node_id: String,
    pub wake_at: Option<DateTime<Utc>>,
    pub waiting_event: Option<String>,
    pub holdout_arm: Option<String>,
    pub entered_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub converted_at: Option<DateTime<Utc>>,
}

/// Insert new enrollments; returns (journey_id, profile_id, entered_at) -> id for those stored
/// (a concurrent active enrollment makes the row a no-op).
pub async fn insert_enrollments(conn: &mut PgConnection, rows: &[EnrollmentWrite]) -> AppResult<HashMap<(i64, i64, DateTime<Utc>), i64>> {
    if rows.is_empty() {
        return Ok(HashMap::new());
    }
    let c = cols(rows);
    let out = sqlx::query!(
        r#"INSERT INTO enrollments (journey_id, version, profile_id, status, node_id, wake_at, waiting_event, holdout_arm,
                                    entered_at, completed_at, converted_at)
           SELECT * FROM UNNEST($1::int8[], $2::int4[], $3::int8[], $4::text[], $5::text[], $6::timestamptz[], $7::text[],
                                $8::text[], $9::timestamptz[], $10::timestamptz[], $11::timestamptz[])
           ON CONFLICT (journey_id, profile_id) WHERE status = 'active' DO NOTHING
           RETURNING id, journey_id, profile_id, entered_at"#,
        &c.0,
        &c.1,
        &c.2,
        &c.3,
        &c.4,
        &c.5 as &[Option<DateTime<Utc>>],
        &c.6 as &[Option<String>],
        &c.7 as &[Option<String>],
        &c.8,
        &c.9 as &[Option<DateTime<Utc>>],
        &c.10 as &[Option<DateTime<Utc>>]
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(out.into_iter().map(|r| ((r.journey_id, r.profile_id, r.entered_at), r.id)).collect())
}

type Cols = (
    Vec<i64>,
    Vec<i32>,
    Vec<i64>,
    Vec<String>,
    Vec<String>,
    Vec<Option<DateTime<Utc>>>,
    Vec<Option<String>>,
    Vec<Option<String>>,
    Vec<DateTime<Utc>>,
    Vec<Option<DateTime<Utc>>>,
    Vec<Option<DateTime<Utc>>>,
);

fn cols(rows: &[EnrollmentWrite]) -> Cols {
    let mut c: Cols = Default::default();
    for r in rows {
        c.0.push(r.journey_id);
        c.1.push(r.version);
        c.2.push(r.profile_id);
        c.3.push(r.status.clone());
        c.4.push(r.node_id.clone());
        c.5.push(r.wake_at);
        c.6.push(r.waiting_event.clone());
        c.7.push(r.holdout_arm.clone());
        c.8.push(r.entered_at);
        c.9.push(r.completed_at);
        c.10.push(r.converted_at);
    }
    c
}

pub async fn update_enrollments(conn: &mut PgConnection, ids: &[i64], rows: &[EnrollmentWrite]) -> AppResult<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let c = cols(rows);
    sqlx::query!(
        r#"UPDATE enrollments e SET status = u.status, node_id = u.node_id, wake_at = u.wake_at, waiting_event = u.waiting_event,
                  holdout_arm = u.holdout_arm, completed_at = u.completed_at, converted_at = u.converted_at, updated_at = now()
           FROM UNNEST($1::int8[], $2::text[], $3::text[], $4::timestamptz[], $5::text[], $6::text[], $7::timestamptz[], $8::timestamptz[])
             AS u(id, status, node_id, wake_at, waiting_event, holdout_arm, completed_at, converted_at)
           WHERE e.id = u.id"#,
        ids,
        &c.3,
        &c.4,
        &c.5 as &[Option<DateTime<Utc>>],
        &c.6 as &[Option<String>],
        &c.7 as &[Option<String>],
        &c.9 as &[Option<DateTime<Utc>>],
        &c.10 as &[Option<DateTime<Utc>>]
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct StepWrite {
    pub enrollment_id: i64,
    pub seq: i32,
    pub at: DateTime<Utc>,
    pub node_id: String,
    pub outcome: String,
    pub port: Option<String>,
    pub detail: Value,
}

pub async fn insert_steps(conn: &mut PgConnection, rows: &[StepWrite]) -> AppResult<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let e: Vec<i64> = rows.iter().map(|r| r.enrollment_id).collect();
    let s: Vec<i32> = rows.iter().map(|r| r.seq).collect();
    let at: Vec<DateTime<Utc>> = rows.iter().map(|r| r.at).collect();
    let n: Vec<String> = rows.iter().map(|r| r.node_id.clone()).collect();
    let o: Vec<String> = rows.iter().map(|r| r.outcome.clone()).collect();
    let p: Vec<Option<String>> = rows.iter().map(|r| r.port.clone()).collect();
    let d: Vec<Value> = rows.iter().map(|r| r.detail.clone()).collect();
    sqlx::query!(
        "INSERT INTO enrollment_steps (enrollment_id, seq, at, node_id, outcome, port, detail)
         SELECT * FROM UNNEST($1::int8[], $2::int4[], $3::timestamptz[], $4::text[], $5::text[], $6::text[], $7::jsonb[])
         ON CONFLICT DO NOTHING",
        &e,
        &s,
        &at,
        &n,
        &o,
        &p as &[Option<String>],
        &d
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct OutboxWrite {
    pub enrollment_id: i64,
    pub journey_id: i64,
    pub node_id: String,
    pub profile_id: i64,
    pub template_id: Option<i64>,
    pub template_name: String,
    pub channel: String,
    pub status: String,
    pub reason: Option<String>,
    pub reason_text: Option<String>,
    pub subject: Option<String>,
    pub body: Option<String>,
    pub created_at: DateTime<Utc>,
    pub sent_at: Option<DateTime<Utc>>,
}

type OutboxColsA = (Vec<i64>, Vec<i64>, Vec<String>, Vec<i64>, Vec<Option<i64>>, Vec<String>, Vec<String>);
type OutboxColsB = (Vec<String>, Vec<Option<String>>, Vec<Option<String>>, Vec<Option<String>>, Vec<Option<String>>, Vec<DateTime<Utc>>, Vec<Option<DateTime<Utc>>>);

/// Idempotent: (enrollment_id, node_id) is unique, a re-run after a crash is a no-op.
pub async fn insert_outbox(conn: &mut PgConnection, rows: &[OutboxWrite]) -> AppResult<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut c: OutboxColsA = Default::default();
    let mut d: OutboxColsB = Default::default();
    for r in rows {
        c.0.push(r.enrollment_id);
        c.1.push(r.journey_id);
        c.2.push(r.node_id.clone());
        c.3.push(r.profile_id);
        c.4.push(r.template_id);
        c.5.push(r.template_name.clone());
        c.6.push(r.channel.clone());
        d.0.push(r.status.clone());
        d.1.push(r.reason.clone());
        d.2.push(r.reason_text.clone());
        d.3.push(r.subject.clone());
        d.4.push(r.body.clone());
        d.5.push(r.created_at);
        d.6.push(r.sent_at);
    }
    sqlx::query!(
        "INSERT INTO outbox (enrollment_id, journey_id, node_id, profile_id, template_id, template_name, channel, status,
                             reason, reason_text, subject, body, created_at, sent_at)
         SELECT * FROM UNNEST($1::int8[], $2::int8[], $3::text[], $4::int8[], $5::int8[], $6::text[], $7::text[], $8::text[],
                              $9::text[], $10::text[], $11::text[], $12::text[], $13::timestamptz[], $14::timestamptz[])
         ON CONFLICT (enrollment_id, node_id) DO NOTHING",
        &c.0,
        &c.1,
        &c.2,
        &c.3,
        &c.4 as &[Option<i64>],
        &c.5,
        &c.6,
        &d.0,
        &d.1 as &[Option<String>],
        &d.2 as &[Option<String>],
        &d.3 as &[Option<String>],
        &d.4 as &[Option<String>],
        &d.5,
        &d.6 as &[Option<DateTime<Utc>>]
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// No-op provider: queued -> sent (the outbox is the integration point for real providers).
pub async fn dispatch(db: impl PgExecutor<'_>, limit: i64) -> AppResult<u64> {
    Ok(sqlx::query!(
        "UPDATE outbox SET status = 'sent', sent_at = now()
         WHERE id IN (SELECT id FROM outbox WHERE status = 'queued' ORDER BY id LIMIT $1 FOR UPDATE SKIP LOCKED)",
        limit
    )
    .execute(db)
    .await?
    .rows_affected())
}
