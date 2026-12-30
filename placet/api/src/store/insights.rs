//! Insights aggregation in SQL (counts, nearest-rank percentiles, weekly series). Rates are
//! computed in `domain::metrics`.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgExecutor;

use crate::domain::types::{DecisionAction, Urgency};
use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct Decided {
    pub total: i64,
    pub sla_met: i64,
    pub median_minutes: Option<i64>,
    pub p90_minutes: Option<i64>,
}

pub async fn decided(db: impl PgExecutor<'_>, from: DateTime<Utc>, to: DateTime<Utc>) -> AppResult<Decided> {
    Ok(sqlx::query_as!(
        Decided,
        r#"SELECT COUNT(*) AS "total!",
                  COUNT(*) FILTER (WHERE decided_at <= due_at) AS "sla_met!",
                  percentile_disc(0.5) WITHIN GROUP (ORDER BY m) AS median_minutes,
                  percentile_disc(0.9) WITHIN GROUP (ORDER BY m) AS p90_minutes
           FROM (SELECT decided_at, due_at,
                        floor(EXTRACT(EPOCH FROM (decided_at - received_at)) / 60)::int8 AS m
                 FROM cases WHERE decided_at >= $1 AND decided_at <= $2) d"#,
        from,
        to
    )
    .fetch_one(db)
    .await?)
}

#[derive(Debug, Clone)]
pub struct WeekRow {
    pub urgency: Urgency,
    pub week_start: NaiveDate,
    pub median_minutes: i64,
    pub count: i64,
}

pub async fn weekly(db: impl PgExecutor<'_>, from: DateTime<Utc>, to: DateTime<Utc>) -> AppResult<Vec<WeekRow>> {
    Ok(sqlx::query_as!(
        WeekRow,
        r#"SELECT urgency AS "urgency!: Urgency",
                  date_trunc('week', decided_at AT TIME ZONE 'UTC')::date AS "week_start!",
                  percentile_disc(0.5) WITHIN GROUP
                      (ORDER BY floor(EXTRACT(EPOCH FROM (decided_at - received_at)) / 60)::int8) AS "median_minutes!",
                  COUNT(*) AS "count!"
           FROM cases WHERE decided_at >= $1 AND decided_at <= $2
           GROUP BY 1, 2 ORDER BY 1, 2"#,
        from,
        to
    )
    .fetch_all(db)
    .await?)
}

pub async fn ready_on_arrival(db: impl PgExecutor<'_>, from: DateTime<Utc>, to: DateTime<Utc>) -> AppResult<(i64, i64)> {
    let r = sqlx::query!(
        r#"SELECT COUNT(*) FILTER (WHERE initial_recommendation = 'ready_to_approve') AS "ready!", COUNT(*) AS "total!"
           FROM cases WHERE received_at >= $1 AND received_at <= $2"#,
        from,
        to
    )
    .fetch_one(db)
    .await?;
    Ok((r.ready, r.total))
}

pub async fn outcomes(db: impl PgExecutor<'_>, from: DateTime<Utc>, to: DateTime<Utc>) -> AppResult<Vec<(DecisionAction, i64)>> {
    let rows = sqlx::query!(
        r#"SELECT action AS "action: DecisionAction", COUNT(*) AS "count!"
           FROM decisions WHERE created_at >= $1 AND created_at <= $2 GROUP BY action"#,
        from,
        to
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.action, r.count)).collect())
}

#[derive(Debug, Clone)]
pub struct OverrideRow {
    pub policy_id: i64,
    pub policy_name: String,
    pub criterion_key: String,
    pub criterion_text: String,
    pub evaluated: i64,
    pub overridden: i64,
}

/// Per (policy, criterion) over approve/deny decisions in the window; text from the latest decision.
pub async fn override_rates(db: impl PgExecutor<'_>, from: DateTime<Utc>, to: DateTime<Utc>) -> AppResult<Vec<OverrideRow>> {
    Ok(sqlx::query_as!(
        OverrideRow,
        r#"SELECT p.id AS policy_id, p.name AS policy_name, dc.criterion_key,
                  (array_agg(dc.criterion_text ORDER BY d.created_at DESC, d.id DESC))[1] AS "criterion_text!",
                  COUNT(*) AS "evaluated!", COUNT(*) FILTER (WHERE dc.overridden) AS "overridden!"
           FROM decision_criteria dc
           JOIN decisions d ON d.id = dc.decision_id
           JOIN policy_versions pv ON pv.id = d.policy_version_id
           JOIN policies p ON p.id = pv.policy_id
           WHERE d.created_at >= $1 AND d.created_at <= $2 AND d.action IN ('approve', 'deny')
           GROUP BY p.id, p.name, dc.criterion_key
           ORDER BY p.name, dc.criterion_key"#,
        from,
        to
    )
    .fetch_all(db)
    .await?)
}
