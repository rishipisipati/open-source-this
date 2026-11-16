//! Monitors: in-memory cache used by ingest, rule/hysteresis copy, and the CRUD handlers.

use std::sync::{Arc, RwLock};

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::{is_unique_violation, AppError, AppResult, FieldError, Problem};
use crate::extract::{ApiJson, ApiPath};
use crate::models::{Comparator, Metric, Monitor, MonitorInput, MonitorList, Scope, Severity};
use crate::state::AppState;

#[derive(Debug, Clone)]
pub struct MonitorDef {
    pub id: Uuid,
    pub name: String,
    pub metric: Metric,
    pub comparator: Comparator,
    pub threshold: f32,
    pub breach_count: i32,
    pub clear_count: i32,
    pub severity: Severity,
    pub scope: Scope,
    pub scope_client_id: Option<Uuid>,
    pub scope_tag: Option<String>,
    pub enabled: bool,
    pub updated_at: OffsetDateTime,
}

impl MonitorDef {
    /// Whether this monitor evaluates samples of a device (enabled and in scope).
    pub fn applies(&self, client_id: Uuid, tags: &[String]) -> bool {
        self.enabled
            && match self.scope {
                Scope::All => true,
                Scope::Client => self.scope_client_id == Some(client_id),
                Scope::Tag => self.scope_tag.as_ref().is_some_and(|t| tags.iter().any(|x| x == t)),
            }
    }

    pub fn breached(&self, value: f32) -> bool {
        breached(self.comparator, self.threshold, value)
    }

    pub fn to_api(&self) -> Monitor {
        Monitor {
            id: self.id,
            name: self.name.clone(),
            metric: self.metric,
            comparator: self.comparator,
            threshold: self.threshold,
            breach_count: self.breach_count,
            clear_count: self.clear_count,
            severity: self.severity,
            scope: self.scope,
            scope_client_id: self.scope_client_id,
            scope_tag: self.scope_tag.clone(),
            enabled: self.enabled,
            rule_text: rule_text(self.metric, self.comparator, self.threshold, self.breach_count),
            updated_at: self.updated_at,
        }
    }
}

pub fn breached(comparator: Comparator, threshold: f32, value: f32) -> bool {
    match comparator {
        Comparator::Gt => value > threshold,
        Comparator::Lt => value < threshold,
    }
}

pub fn metric_label(m: Metric) -> &'static str {
    match m {
        Metric::Cpu => "CPU",
        Metric::Mem => "Memory",
        Metric::DiskFree => "Free disk",
    }
}

pub fn fmt_pct(v: f32) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r.fract() == 0.0 {
        format!("{r:.0}")
    } else {
        format!("{r:.1}")
    }
}

fn samples_word(n: i32) -> &'static str {
    if n == 1 {
        "sample"
    } else {
        "samples"
    }
}

/// "CPU above 90% for 3 consecutive samples".
pub fn rule_text(metric: Metric, comparator: Comparator, threshold: f32, breach_count: i32) -> String {
    let cmp = match comparator {
        Comparator::Gt => "above",
        Comparator::Lt => "below",
    };
    let consecutive = if breach_count == 1 { "" } else { " consecutive" };
    format!(
        "{} {cmp} {}% for {breach_count}{consecutive} {}",
        metric_label(metric),
        fmt_pct(threshold),
        samples_word(breach_count)
    )
}

/// "Opens after 3 breaches. Auto-resolves after 5 healthy samples."
pub fn hysteresis_prefix(breach_count: i32, clear_count: i32) -> String {
    let breaches = if breach_count == 1 { "breach" } else { "breaches" };
    format!(
        "Opens after {breach_count} {breaches}. Auto-resolves after {clear_count} healthy {}.",
        samples_word(clear_count)
    )
}

/// Monitors cached in memory for ingest; reloaded after every write.
#[derive(Default)]
pub struct MonitorCache {
    inner: RwLock<Arc<Vec<MonitorDef>>>,
}

impl MonitorCache {
    pub fn get(&self) -> Arc<Vec<MonitorDef>> {
        self.inner.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub async fn reload(&self, db: &PgPool) -> AppResult<()> {
        let list = load_all(db).await?;
        *self.inner.write().unwrap_or_else(|p| p.into_inner()) = Arc::new(list);
        Ok(())
    }
}

async fn load_all(db: &PgPool) -> AppResult<Vec<MonitorDef>> {
    let rows = sqlx::query_as!(
        MonitorDef,
        r#"SELECT id, name, metric AS "metric: Metric", comparator AS "comparator: Comparator", threshold,
                  breach_count, clear_count, severity AS "severity: Severity", scope AS "scope: Scope",
                  scope_client_id, scope_tag, enabled, updated_at
           FROM monitors ORDER BY name"#
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

async fn validate(db: &PgPool, input: &mut MonitorInput) -> AppResult<()> {
    let mut errors = Vec::new();
    let mut err = |field: &str, message: &str| errors.push(FieldError { field: field.into(), message: message.into() });
    input.name = input.name.trim().to_string();
    if input.name.is_empty() || input.name.chars().count() > 80 {
        err("name", "Enter a name of 1 to 80 characters.");
    }
    if !input.threshold.is_finite() || !(0.0..=100.0).contains(&input.threshold) {
        err("threshold", "Enter a number between 0 and 100.");
    } else {
        input.threshold = (input.threshold * 10.0).round() / 10.0;
    }
    if !(1..=60).contains(&input.breach_count) {
        err("breach_count", "Enter a whole number between 1 and 60.");
    }
    if !(1..=60).contains(&input.clear_count) {
        err("clear_count", "Enter a whole number between 1 and 60.");
    }
    input.scope_tag = input.scope_tag.as_ref().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    match input.scope {
        Scope::All => {
            if input.scope_client_id.is_some() {
                err("scope_client_id", "Leave empty when the scope is all devices.");
            }
            if input.scope_tag.is_some() {
                err("scope_tag", "Leave empty when the scope is all devices.");
            }
        }
        Scope::Client => {
            if input.scope_tag.is_some() {
                err("scope_tag", "Leave empty when the scope is a client.");
            }
            match input.scope_client_id {
                None => err("scope_client_id", "Choose a client."),
                Some(id) => {
                    let exists =
                        sqlx::query_scalar!(r#"SELECT EXISTS(SELECT 1 FROM clients WHERE id = $1) AS "e!""#, id)
                            .fetch_one(db)
                            .await?;
                    if !exists {
                        err("scope_client_id", "That client does not exist.");
                    }
                }
            }
        }
        Scope::Tag => {
            if input.scope_client_id.is_some() {
                err("scope_client_id", "Leave empty when the scope is a tag.");
            }
            match &input.scope_tag {
                None => err("scope_tag", "Enter a tag."),
                Some(t) if t.chars().count() > 64 => err("scope_tag", "Use at most 64 characters."),
                Some(_) => {}
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(AppError::Validation(errors))
    }
}

fn name_conflict(e: sqlx::Error) -> AppError {
    if is_unique_violation(&e) {
        AppError::validation("name", "A monitor with this name already exists.")
    } else {
        e.into()
    }
}

async fn fetch_one(db: &PgPool, id: Uuid) -> AppResult<Monitor> {
    let row = sqlx::query_as!(
        MonitorDef,
        r#"SELECT id, name, metric AS "metric: Metric", comparator AS "comparator: Comparator", threshold,
                  breach_count, clear_count, severity AS "severity: Severity", scope AS "scope: Scope",
                  scope_client_id, scope_tag, enabled, updated_at
           FROM monitors WHERE id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("No monitor with id {id}.")))?;
    Ok(row.to_api())
}

#[utoipa::path(get, path = "/api/monitors", tag = "automation", operation_id = "listMonitors",
    responses((status = 200, description = "Monitors.", body = MonitorList),
              (status = 401, description = "No valid session.", body = Problem)))]
pub async fn list(State(state): State<AppState>) -> AppResult<Json<MonitorList>> {
    let items = load_all(&state.db).await?.iter().map(MonitorDef::to_api).collect();
    Ok(Json(MonitorList { items, sample_interval_seconds: state.config.checkin_seconds }))
}

#[utoipa::path(post, path = "/api/monitors", tag = "automation", operation_id = "createMonitor",
    request_body = MonitorInput,
    responses((status = 201, description = "The saved monitor.", body = Monitor),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 403, description = "Bad origin.", body = Problem),
              (status = 422, description = "Validation failed.", body = Problem)))]
pub async fn create(
    State(state): State<AppState>,
    ApiJson(mut input): ApiJson<MonitorInput>,
) -> AppResult<(StatusCode, Json<Monitor>)> {
    validate(&state.db, &mut input).await?;
    let id = sqlx::query_scalar!(
        r#"INSERT INTO monitors (name, metric, comparator, threshold, breach_count, clear_count, severity,
                                 scope, scope_client_id, scope_tag, enabled)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING id"#,
        input.name,
        input.metric.as_str(),
        input.comparator.as_str(),
        input.threshold,
        input.breach_count,
        input.clear_count,
        input.severity.as_str(),
        input.scope.as_str(),
        input.scope_client_id,
        input.scope_tag,
        input.enabled
    )
    .fetch_one(&state.db)
    .await
    .map_err(name_conflict)?;
    state.monitors.reload(&state.db).await?;
    Ok((StatusCode::CREATED, Json(fetch_one(&state.db, id).await?)))
}

#[utoipa::path(put, path = "/api/monitors/{monitor_id}", tag = "automation", operation_id = "updateMonitor",
    params(("monitor_id" = Uuid, Path, description = "Monitor id")),
    request_body = MonitorInput,
    responses((status = 200, description = "The saved monitor.", body = Monitor),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 403, description = "Bad origin.", body = Problem),
              (status = 404, description = "Not found.", body = Problem),
              (status = 422, description = "Validation failed.", body = Problem)))]
pub async fn update(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(mut input): ApiJson<MonitorInput>,
) -> AppResult<Json<Monitor>> {
    validate(&state.db, &mut input).await?;
    let mut tx = state.db.begin().await?;
    let old = sqlx::query!(
        "SELECT metric, comparator, threshold, scope, scope_client_id, scope_tag FROM monitors WHERE id = $1 FOR UPDATE",
        id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("No monitor with id {id}.")))?;
    sqlx::query!(
        r#"UPDATE monitors SET name = $2, metric = $3, comparator = $4, threshold = $5, breach_count = $6,
               clear_count = $7, severity = $8, scope = $9, scope_client_id = $10, scope_tag = $11,
               enabled = $12, updated_at = now()
           WHERE id = $1"#,
        id,
        input.name,
        input.metric.as_str(),
        input.comparator.as_str(),
        input.threshold,
        input.breach_count,
        input.clear_count,
        input.severity.as_str(),
        input.scope.as_str(),
        input.scope_client_id,
        input.scope_tag.as_deref(),
        input.enabled
    )
    .execute(&mut *tx)
    .await
    .map_err(name_conflict)?;
    let rule_changed = old.metric != input.metric.as_str()
        || old.comparator != input.comparator.as_str()
        || old.threshold != input.threshold
        || old.scope != input.scope.as_str()
        || old.scope_client_id != input.scope_client_id
        || old.scope_tag != input.scope_tag;
    if rule_changed {
        // Counters measured the old rule; open alerts stay open and resolve under the new one.
        sqlx::query!(
            "UPDATE monitor_state SET consecutive_breaches = 0, consecutive_healthy = 0, updated_at = now() WHERE monitor_id = $1",
            id
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    state.monitors.reload(&state.db).await?;
    Ok(Json(fetch_one(&state.db, id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_copy() {
        assert_eq!(rule_text(Metric::Cpu, Comparator::Gt, 90.0, 3), "CPU above 90% for 3 consecutive samples");
        assert_eq!(rule_text(Metric::DiskFree, Comparator::Lt, 7.5, 1), "Free disk below 7.5% for 1 sample");
        assert_eq!(hysteresis_prefix(3, 5), "Opens after 3 breaches. Auto-resolves after 5 healthy samples.");
    }

    #[test]
    fn breach_comparators() {
        assert!(breached(Comparator::Gt, 90.0, 90.1));
        assert!(!breached(Comparator::Gt, 90.0, 90.0));
        assert!(breached(Comparator::Lt, 10.0, 9.9));
    }
}
