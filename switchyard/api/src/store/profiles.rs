//! Profiles: search/paging, detail (events, memberships, outbox), live trace rows, and the
//! population loader used by simulate, segment counts and the runner.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgExecutor;
use std::collections::HashMap;

use crate::domain::{Ev, Names, Profile};
use crate::error::AppResult;
use crate::model::{EventDto, Membership, OutboxItem, ProfileFull, ProfileSummary};

/// Escape LIKE wildcards in user input and wrap as a substring pattern.
pub fn like_pattern(q: &str) -> String {
    let mut s = String::with_capacity(q.len() + 2);
    s.push('%');
    for c in q.to_lowercase().chars() {
        if matches!(c, '%' | '_' | '\\') {
            s.push('\\');
        }
        s.push(c);
    }
    s.push('%');
    s
}

pub async fn search(db: impl PgExecutor<'_>, pattern: Option<&str>, limit: i64, offset: i64) -> AppResult<Vec<ProfileSummary>> {
    Ok(sqlx::query_as!(
        ProfileSummary,
        r#"SELECT p.id, p.external_id, p.display_name AS "name!", p.email,
                  p.attributes->>'plan' AS plan, p.attributes->>'country' AS country, p.timezone, p.signed_up_at,
                  (SELECT count(*) FROM events e WHERE e.profile_id = p.id AND e.name = 'session_start'
                     AND e.ts >= now() - interval '7 days') AS "sessions_7d!"
           FROM profiles p
           WHERE ($1::text IS NULL OR lower(p.display_name || ' ' || coalesce(p.email, '') || ' ' || p.external_id) LIKE $1)
           ORDER BY lower(p.display_name), p.id
           LIMIT $2 OFFSET $3"#,
        pattern,
        limit,
        offset
    )
    .fetch_all(db)
    .await?)
}

pub async fn count(db: impl PgExecutor<'_>, pattern: Option<&str>) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM profiles p
           WHERE ($1::text IS NULL OR lower(p.display_name || ' ' || coalesce(p.email, '') || ' ' || p.external_id) LIKE $1)"#,
        pattern
    )
    .fetch_one(db)
    .await?)
}

pub async fn full(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<ProfileFull>> {
    let r = sqlx::query!(
        r#"SELECT p.id, p.external_id, p.display_name AS "name!", p.email, p.phone, p.attributes,
                  p.attributes->>'plan' AS plan, p.attributes->>'country' AS country, p.timezone, p.signed_up_at,
                  p.created_at, p.last_event_at,
                  (SELECT count(*) FROM events e WHERE e.profile_id = p.id AND e.name = 'session_start'
                     AND e.ts >= now() - interval '7 days') AS "sessions_7d!"
           FROM profiles p WHERE p.id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?;
    Ok(r.map(|r| ProfileFull {
        summary: ProfileSummary {
            id: r.id,
            external_id: r.external_id,
            name: r.name,
            email: r.email,
            plan: r.plan,
            country: r.country,
            timezone: r.timezone,
            signed_up_at: r.signed_up_at,
            sessions_7d: r.sessions_7d,
        },
        phone: r.phone,
        attributes: r.attributes,
        created_at: r.created_at,
        last_event_at: r.last_event_at,
    }))
}

pub async fn one(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<Profile>> {
    let r = sqlx::query!(
        "SELECT id, external_id, email, phone, first_name, last_name, timezone, signed_up_at, attributes FROM profiles WHERE id = $1",
        id
    )
    .fetch_optional(db)
    .await?;
    Ok(r.map(|r| Profile {
        id: r.id,
        external_id: r.external_id,
        email: r.email,
        phone: r.phone,
        first_name: r.first_name,
        last_name: r.last_name,
        timezone: r.timezone,
        signed_up_at: r.signed_up_at,
        attributes: obj(r.attributes),
    }))
}

fn obj(v: Value) -> serde_json::Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => serde_json::Map::new(),
    }
}

pub async fn recent_events(db: impl PgExecutor<'_>, id: i64) -> AppResult<Vec<EventDto>> {
    Ok(sqlx::query_as!(
        EventDto,
        "SELECT id, name, ts, props FROM events WHERE profile_id = $1 ORDER BY ts DESC, id DESC LIMIT 20",
        id
    )
    .fetch_all(db)
    .await?)
}

pub async fn memberships(db: impl PgExecutor<'_>, id: i64) -> AppResult<Vec<Membership>> {
    Ok(sqlx::query_as!(
        Membership,
        r#"SELECT e.id AS enrollment_id, e.journey_id, j.name AS journey_name, e.version, e.status,
                  e.node_id AS current_node_id,
                  coalesce((SELECT n->>'title' FROM jsonb_array_elements(v.graph->'nodes') n
                            WHERE n->>'id' = e.node_id LIMIT 1), e.node_id) AS "current_node_title!",
                  e.holdout_arm, e.entered_at, e.completed_at, e.converted_at
           FROM enrollments e
           JOIN journeys j ON j.id = e.journey_id
           JOIN journey_versions v ON v.journey_id = e.journey_id AND v.version = e.version
           WHERE e.profile_id = $1
           ORDER BY e.entered_at DESC, e.id DESC LIMIT 50"#,
        id
    )
    .fetch_all(db)
    .await?)
}

pub async fn outbox(db: impl PgExecutor<'_>, id: i64) -> AppResult<Vec<OutboxItem>> {
    Ok(sqlx::query_as!(
        OutboxItem,
        "SELECT o.id, o.journey_id, j.name AS journey_name, o.node_id, o.template_id, o.template_name, o.channel,
                o.status, o.reason, o.reason_text, o.created_at, o.sent_at
         FROM outbox o JOIN journeys j ON j.id = o.journey_id
         WHERE o.profile_id = $1 ORDER BY o.created_at DESC, o.id DESC LIMIT 50",
        id
    )
    .fetch_all(db)
    .await?)
}

pub struct TraceHead {
    pub enrollment_id: i64,
    pub version: i32,
    pub graph: Value,
}

pub async fn latest_enrollment(db: impl PgExecutor<'_>, profile_id: i64, journey_id: i64) -> AppResult<Option<TraceHead>> {
    Ok(sqlx::query_as!(
        TraceHead,
        "SELECT e.id AS enrollment_id, e.version, v.graph
         FROM enrollments e JOIN journey_versions v ON v.journey_id = e.journey_id AND v.version = e.version
         WHERE e.profile_id = $1 AND e.journey_id = $2
         ORDER BY e.entered_at DESC, e.id DESC LIMIT 1",
        profile_id,
        journey_id
    )
    .fetch_optional(db)
    .await?)
}

pub struct StepRow {
    pub at: DateTime<Utc>,
    pub node_id: String,
    pub outcome: String,
    pub port: Option<String>,
    pub detail: Value,
}

pub async fn steps(db: impl PgExecutor<'_>, enrollment_id: i64) -> AppResult<Vec<StepRow>> {
    Ok(sqlx::query_as!(
        StepRow,
        "SELECT at, node_id, outcome, port, detail FROM enrollment_steps WHERE enrollment_id = $1 ORDER BY seq",
        enrollment_id
    )
    .fetch_all(db)
    .await?)
}

// ------------------------------------------------------------------ population (replay input)

/// Profiles with their events (sorted by ts), event names interned.
#[derive(Debug, Default)]
pub struct Population {
    pub profiles: Vec<Profile>,
    pub names: Names,
    /// Parallel to `profiles`.
    pub events: Vec<Vec<Ev>>,
    pub index: HashMap<i64, usize>,
}

impl Population {
    pub fn from_profiles(profiles: Vec<Profile>) -> Self {
        let index = profiles.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
        let events = vec![Vec::new(); profiles.len()];
        Population { profiles, names: Names::default(), events, index }
    }

    pub fn push_event(&mut self, profile_id: i64, name: &str, ts: DateTime<Utc>) {
        if let Some(i) = self.index.get(&profile_id) {
            let n = self.names.intern(name);
            self.events[*i].push(Ev { ts, name: n });
        }
    }
}

/// All profiles (ids ascending). `ids` restricts to those profiles.
pub async fn load_profiles(db: impl PgExecutor<'_>, ids: Option<&[i64]>) -> AppResult<Vec<Profile>> {
    let rows = sqlx::query!(
        "SELECT id, external_id, email, phone, first_name, last_name, timezone, signed_up_at, attributes
         FROM profiles WHERE ($1::int8[] IS NULL OR id = ANY($1)) ORDER BY id",
        ids
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Profile {
            id: r.id,
            external_id: r.external_id,
            email: r.email,
            phone: r.phone,
            first_name: r.first_name,
            last_name: r.last_name,
            timezone: r.timezone,
            signed_up_at: r.signed_up_at,
            attributes: obj(r.attributes),
        })
        .collect())
}

/// Load events with from <= ts <= to into the population: one ordered range scan of
/// `events_ts_idx` (index-only: ts, profile_id, name). `names` restricts to those event names.
pub async fn load_events(db: impl PgExecutor<'_>, pop: &mut Population, from: DateTime<Utc>, to: DateTime<Utc>, names: Option<&[String]>) -> AppResult<i64> {
    let rows = sqlx::query!(
        "SELECT ts, profile_id, name FROM events
         WHERE ts >= $1 AND ts <= $2 AND ($3::text[] IS NULL OR name = ANY($3))
         ORDER BY ts",
        from,
        to,
        names
    )
    .fetch_all(db)
    .await?;
    let n = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    for r in rows {
        pop.push_event(r.profile_id, &r.name, r.ts);
    }
    Ok(n)
}

/// Events of some profiles since `from` (runner histories), ts ascending.
pub async fn load_events_for(db: impl PgExecutor<'_>, pop: &mut Population, ids: &[i64], from: DateTime<Utc>) -> AppResult<()> {
    let rows = sqlx::query!(
        "SELECT ts, profile_id, name FROM events WHERE profile_id = ANY($1) AND ts >= $2 ORDER BY ts, id",
        ids,
        from
    )
    .fetch_all(db)
    .await?;
    for r in rows {
        pop.push_event(r.profile_id, &r.name, r.ts);
    }
    Ok(())
}

/// Queued/sent outbox rows since `from` (cap ledger), optionally excluding one journey.
pub async fn ledger_rows(db: impl PgExecutor<'_>, from: DateTime<Utc>, exclude_journey: Option<i64>, ids: Option<&[i64]>) -> AppResult<Vec<(i64, DateTime<Utc>, String, i64)>> {
    let rows = sqlx::query!(
        "SELECT profile_id, created_at, template_name, id FROM outbox
         WHERE created_at >= $1 AND status <> 'suppressed'
           AND ($2::int8 IS NULL OR journey_id <> $2) AND ($3::int8[] IS NULL OR profile_id = ANY($3))
         ORDER BY created_at",
        from,
        exclude_journey,
        ids
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.profile_id, r.created_at, r.template_name, r.id)).collect())
}

/// sessions_7d for a set of profiles (preview samples).
pub fn sessions_7d(pop: &Population, idx: usize, now: DateTime<Utc>) -> i64 {
    crate::domain::History::new(&pop.events[idx], &pop.names).count("session_start", now - chrono::Duration::days(7), now)
}

pub fn summary(pop: &Population, idx: usize, now: DateTime<Utc>) -> ProfileSummary {
    let p = &pop.profiles[idx];
    let s = |k: &str| p.attributes.get(k).and_then(Value::as_str).map(str::to_string);
    ProfileSummary {
        id: p.id,
        external_id: p.external_id.clone(),
        name: p.display_name(),
        email: p.email.clone(),
        plan: s("plan"),
        country: s("country"),
        timezone: p.timezone.clone(),
        signed_up_at: p.signed_up_at,
        sessions_7d: sessions_7d(pop, idx, now),
    }
}
