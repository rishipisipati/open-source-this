//! GET /overview.

use std::collections::BTreeMap;

use axum::extract::State;
use axum::Json;

use super::dto::{CreatorRef, CreatorRoiRow, FunnelStage, GmvDay, Kpi, Kpis, Overview, OverviewQuery};
use super::middleware::CurrentUser;
use super::{ApiQuery, AppState};
use crate::app::Clock;
use crate::domain::metrics::{self, DailySeries, ShipFact};
use crate::domain::stage::FUNNEL;
use crate::error::{AppError, AppResult, Problem};
use crate::store;

fn kpi(k: metrics::Kpi) -> Kpi {
    Kpi { value: k.value, previous: k.previous, delta_bps: k.delta_bps, sparkline: k.sparkline }
}

fn count(n: i64) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

#[utoipa::path(get, path = "/api/v1/overview", tag = "overview", params(OverviewQuery),
    responses(
        (status = 200, description = "Overview", body = Overview),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn get_overview(
    State(st): State<AppState>,
    _user: CurrentUser,
    ApiQuery(q): ApiQuery<OverviewQuery>,
) -> AppResult<Json<Overview>> {
    let days = q.days.unwrap_or(30);
    if days != 30 && days != 90 {
        return Err(AppError::validation("/query/days", "days must be 30 or 90."));
    }
    let mut conn = st.pool.acquire().await?;
    let sim = store::sim::state(&mut conn).await?.ok_or_else(|| AppError::Internal("simulator is not initialised".into()))?;
    let clock = Clock { epoch: sim.epoch, day: sim.current_day };
    let today = clock.day;
    let span = 66.max(days);
    let first_day = today - span + 1;
    let mut series = DailySeries::new(first_day, usize::try_from(span).unwrap_or(0));
    for d in store::overview::orders_by_day(&mut conn, clock.epoch, clock.day_start(first_day), clock.sim_now()).await? {
        if let Some(i) = series.index(d.day) {
            series.gmv[i] = d.gmv;
            series.attributed_gmv[i] = d.attributed_gmv;
            series.attributed_commission[i] = d.attributed_commission;
        }
    }
    let ships = store::overview::ships_since(&mut conn, clock.epoch, clock.day_start(first_day - 31)).await?;
    let mut facts = Vec::with_capacity(ships.len());
    for s in &ships {
        if let Some(i) = series.index(s.ship_day) {
            series.spend[i] += s.cost;
        }
        facts.push(ShipFact { ship_day: s.ship_day, first_video_day: s.first_video_day });
    }
    let k = metrics::kpis(&series, &facts, today);

    let counts: BTreeMap<String, i64> =
        store::overview::funnel_counts(&mut conn).await?.into_iter().map(|c| (c.stage, c.n)).collect();
    let stage_counts: Vec<i64> = FUNNEL.iter().map(|s| counts.get(s.as_str()).copied().unwrap_or(0)).collect();
    let conv = metrics::funnel(&stage_counts);
    let funnel = FUNNEL
        .iter()
        .zip(stage_counts.iter().zip(conv))
        .map(|(s, (c, cv))| FunnelStage { stage: *s, count: count(*c), conversion_bps: cv })
        .collect();

    let gmv_by_day = (today - days + 1..=today)
        .map(|d| {
            let i = series.index(d);
            GmvDay {
                date: clock.date_of_day(d),
                gmv_cents: i.map_or(0, |i| series.gmv[i]),
                sample_spend_cents: i.map_or(0, |i| series.spend[i]),
            }
        })
        .collect();

    let to_rows = |rows: Vec<store::overview::RoiRow>| -> Vec<CreatorRoiRow> {
        rows.into_iter()
            .map(|r| CreatorRoiRow {
                creator: CreatorRef { id: r.id, handle: r.handle, display_name: r.display_name, tier: r.tier },
                cost_cents: r.cost_cents,
                attributed_gmv_cents: r.attributed_gmv_cents,
                roi_bps: r.roi_bps,
            })
            .collect()
    };
    let top = to_rows(store::overview::roi_ranked(&mut conn, true).await?);
    let bottom = to_rows(store::overview::roi_ranked(&mut conn, false).await?);
    let pending = store::requests::pending_count(&mut conn).await?;

    Ok(Json(Overview {
        sim_day: today,
        pending_requests: count(pending),
        kpis: Kpis {
            gmv_30d_cents: kpi(k.gmv_30d_cents),
            sample_spend_30d_cents: kpi(k.sample_spend_30d_cents),
            roi_bps: kpi(k.roi_bps),
            posted_rate_bps: kpi(k.posted_rate_bps),
        },
        funnel,
        gmv_by_day,
        top_creators: top,
        bottom_creators: bottom,
    }))
}
