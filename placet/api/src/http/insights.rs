//! Insights (endpoint 21): SQL aggregates + `domain::metrics` rates.

use axum::extract::State;
use axum::Json;
use chrono::{Duration, Utc};

use super::auth::CurrentUser;
use super::params::Query;
use super::AppState;
use crate::domain::metrics;
use crate::domain::types::{DecisionAction, Urgency};
use crate::error::AppResult;
use crate::model::*;
use crate::store::insights as store;

pub async fn get(State(st): State<AppState>, _me: CurrentUser, q: Query) -> AppResult<Json<Insights>> {
    let days = match q.get("days") {
        None => 30,
        Some("30") => 30,
        Some("90") => 90,
        Some(_) => return Err(q.bad("days")),
    };
    let top = q.int("top", 1, 50)?.unwrap_or(20) as usize;
    let to = Utc::now();
    let from = to - Duration::days(days);
    let mut conn = st.pool.acquire().await?;
    let d = store::decided(&mut *conn, from, to).await?;
    let weeks = store::weekly(&mut *conn, from, to).await?;
    let (ready, received) = store::ready_on_arrival(&mut *conn, from, to).await?;
    let outcome_rows = store::outcomes(&mut *conn, from, to).await?;
    let rates = store::override_rates(&mut *conn, from, to).await?;

    let series = Urgency::ALL
        .iter()
        .map(|u| Series {
            urgency: *u,
            points: weeks
                .iter()
                .filter(|w| w.urgency == *u)
                .map(|w| WeekPoint { week_start: w.week_start, median_minutes: w.median_minutes, count: w.count })
                .collect(),
        })
        .collect();
    let outcomes = DecisionAction::ALL
        .iter()
        .map(|a| Outcome {
            action: *a,
            count: outcome_rows.iter().find(|(x, _)| x == a).map_or(0, |(_, c)| *c),
        })
        .collect();
    let mut override_rates: Vec<OverrideRate> = rates
        .into_iter()
        .map(|r| OverrideRate {
            rate_bp: metrics::rate_bp(r.overridden, r.evaluated),
            policy_id: r.policy_id,
            policy_name: r.policy_name,
            criterion_key: r.criterion_key,
            criterion_text: r.criterion_text,
            evaluated: r.evaluated,
            overridden: r.overridden,
        })
        .collect();
    // Stable sort: SQL already ordered by policy name and key for ties.
    override_rates.sort_by(|a, b| metrics::override_order((a.rate_bp, a.overridden), (b.rate_bp, b.overridden)));
    override_rates.truncate(top);
    Ok(Json(Insights {
        days,
        from,
        to,
        decided_total: d.total,
        sla: Rate { met: d.sla_met, total: d.total, rate_bp: metrics::rate_bp(d.sla_met, d.total) },
        turnaround: Turnaround { median_minutes: d.median_minutes, p90_minutes: d.p90_minutes, series },
        ready_on_arrival: ReadyRate { ready, total: received, rate_bp: metrics::rate_bp(ready, received) },
        outcomes,
        override_rates,
    }))
}
