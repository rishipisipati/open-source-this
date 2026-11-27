//! Segments, templates, guardrails and the event/attribute catalog (small tables).

use chrono::{DateTime, NaiveTime, Utc};
use serde_json::Value;
use sqlx::PgExecutor;

use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct SegmentRow {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub rules: Value,
    pub updated_at: DateTime<Utc>,
}

pub async fn segments(db: impl PgExecutor<'_>) -> AppResult<Vec<SegmentRow>> {
    Ok(sqlx::query_as!(SegmentRow, "SELECT id, name, description, rules, updated_at FROM segments ORDER BY lower(name), id")
        .fetch_all(db)
        .await?)
}

pub async fn insert_segment(db: impl PgExecutor<'_>, name: &str, description: Option<&str>, rules: &Value) -> AppResult<SegmentRow> {
    Ok(sqlx::query_as!(
        SegmentRow,
        "INSERT INTO segments (name, description, rules) VALUES ($1, $2, $3) RETURNING id, name, description, rules, updated_at",
        name,
        description,
        rules
    )
    .fetch_one(db)
    .await?)
}

pub async fn update_segment(db: impl PgExecutor<'_>, id: i64, name: &str, description: Option<&str>, rules: &Value) -> AppResult<Option<SegmentRow>> {
    Ok(sqlx::query_as!(
        SegmentRow,
        "UPDATE segments SET name = $2, description = $3, rules = $4, updated_at = now() WHERE id = $1
         RETURNING id, name, description, rules, updated_at",
        id,
        name,
        description,
        rules
    )
    .fetch_optional(db)
    .await?)
}

#[derive(Debug, Clone)]
pub struct TemplateRow {
    pub id: i64,
    pub name: String,
    pub channel: String,
    pub subject: Option<String>,
    pub body: String,
    pub updated_at: DateTime<Utc>,
}

pub async fn templates(db: impl PgExecutor<'_>, channel: Option<&str>) -> AppResult<Vec<TemplateRow>> {
    Ok(sqlx::query_as!(
        TemplateRow,
        "SELECT id, name, channel, subject, body, updated_at FROM templates
         WHERE ($1::text IS NULL OR channel = $1) ORDER BY lower(name), id",
        channel
    )
    .fetch_all(db)
    .await?)
}

pub async fn template_channel(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<String>> {
    Ok(sqlx::query_scalar!("SELECT channel FROM templates WHERE id = $1", id).fetch_optional(db).await?)
}

pub async fn insert_template(db: impl PgExecutor<'_>, name: &str, channel: &str, subject: Option<&str>, body: &str) -> AppResult<TemplateRow> {
    Ok(sqlx::query_as!(
        TemplateRow,
        "INSERT INTO templates (name, channel, subject, body) VALUES ($1, $2, $3, $4)
         RETURNING id, name, channel, subject, body, updated_at",
        name,
        channel,
        subject,
        body
    )
    .fetch_one(db)
    .await?)
}

pub async fn update_template(db: impl PgExecutor<'_>, id: i64, name: &str, channel: &str, subject: Option<&str>, body: &str) -> AppResult<Option<TemplateRow>> {
    Ok(sqlx::query_as!(
        TemplateRow,
        "UPDATE templates SET name = $2, channel = $3, subject = $4, body = $5, updated_at = now() WHERE id = $1
         RETURNING id, name, channel, subject, body, updated_at",
        id,
        name,
        channel,
        subject,
        body
    )
    .fetch_optional(db)
    .await?)
}

/// Is the template used by any message node (draft or published)?
pub async fn template_in_use(db: impl PgExecutor<'_>, id: i64) -> AppResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT (EXISTS (SELECT 1 FROM journeys j, jsonb_array_elements(j.draft_graph->'nodes') n
                          WHERE n->>'type' = 'message' AND n->'config'->>'template_id' = $1::int8::text)
               OR EXISTS (SELECT 1 FROM journey_versions v, jsonb_array_elements(v.graph->'nodes') n
                          WHERE n->>'type' = 'message' AND n->'config'->>'template_id' = $1::int8::text)) AS "used!""#,
        id
    )
    .fetch_one(db)
    .await?)
}

#[derive(Debug, Clone)]
pub struct GuardrailsRow {
    pub cap_enabled: bool,
    pub cap_max_messages: i32,
    pub cap_window_hours: i32,
    pub quiet_enabled: bool,
    pub quiet_start: NaiveTime,
    pub quiet_end: NaiveTime,
    pub quiet_channels: Vec<String>,
    pub default_timezone: String,
    pub updated_at: DateTime<Utc>,
}

pub async fn guardrails(db: impl PgExecutor<'_>) -> AppResult<GuardrailsRow> {
    Ok(sqlx::query_as!(
        GuardrailsRow,
        "SELECT cap_enabled, cap_max_messages, cap_window_hours, quiet_enabled, quiet_start, quiet_end,
                quiet_channels, default_timezone, updated_at FROM guardrails WHERE id"
    )
    .fetch_one(db)
    .await?)
}

pub async fn put_guardrails(db: impl PgExecutor<'_>, g: &GuardrailsRow, user: i64) -> AppResult<GuardrailsRow> {
    Ok(sqlx::query_as!(
        GuardrailsRow,
        "UPDATE guardrails SET cap_enabled = $1, cap_max_messages = $2, cap_window_hours = $3, quiet_enabled = $4,
                quiet_start = $5, quiet_end = $6, quiet_channels = $7, default_timezone = $8, updated_at = now(), updated_by = $9
         WHERE id
         RETURNING cap_enabled, cap_max_messages, cap_window_hours, quiet_enabled, quiet_start, quiet_end,
                   quiet_channels, default_timezone, updated_at",
        g.cap_enabled,
        g.cap_max_messages,
        g.cap_window_hours,
        g.quiet_enabled,
        g.quiet_start,
        g.quiet_end,
        &g.quiet_channels,
        g.default_timezone,
        user
    )
    .fetch_one(db)
    .await?)
}

impl GuardrailsRow {
    pub fn domain(&self) -> crate::domain::guardrails::Guardrails {
        crate::domain::guardrails::Guardrails {
            cap_enabled: self.cap_enabled,
            cap_max_messages: i64::from(self.cap_max_messages),
            cap_window_hours: i64::from(self.cap_window_hours),
            quiet_enabled: self.quiet_enabled,
            quiet_start: self.quiet_start,
            quiet_end: self.quiet_end,
            quiet_channels: self.quiet_channels.iter().filter_map(|c| crate::domain::Channel::parse(c)).collect(),
            default_timezone: self.default_timezone.clone(),
        }
    }
}

pub async fn event_names(db: impl PgExecutor<'_>) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar!("SELECT name FROM event_types ORDER BY name").fetch_all(db).await?)
}

/// Attribute keys with their most common JSON type.
pub async fn attribute_types(db: impl PgExecutor<'_>) -> AppResult<Vec<(String, String)>> {
    let rows = sqlx::query!(
        r#"SELECT DISTINCT ON (key) key AS "key!", t AS "t!"
           FROM (SELECT kv.key, jsonb_typeof(kv.value) AS t, count(*) AS n
                 FROM profiles p, jsonb_each(p.attributes) kv
                 WHERE jsonb_typeof(kv.value) IN ('string', 'number', 'boolean')
                 GROUP BY 1, 2) s
           ORDER BY key, n DESC"#
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.key, r.t)).collect())
}
