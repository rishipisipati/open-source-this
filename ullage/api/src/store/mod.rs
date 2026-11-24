//! Persistence (sqlx, compile-checked queries) and orchestration of domain rules over DB
//! state. All SQL is parameterised.

pub mod buying;
pub mod inventory;
pub mod loads;
pub mod reference;
pub mod sim;

use chrono::{DateTime, Utc};
use sqlx::PgConnection;

use crate::domain::{plan_window, PlanSettings};
use crate::error::{AppError, AppResult};
use crate::model::{ProductCode, ProductRef, SimClock, StepLog, TimeWindow};

#[derive(Debug, Clone)]
pub struct Clock {
    pub now: DateTime<Utc>,
    pub seed: i64,
    pub step_count: i32,
    pub last_step: Option<StepLog>,
}

impl Clock {
    pub fn window(&self, s: &PlanSettings) -> (DateTime<Utc>, DateTime<Utc>) {
        plan_window(self.now, s.plan_window_start_hour_utc)
    }
    pub fn dto(&self, s: &PlanSettings) -> SimClock {
        let (from, to) = self.window(s);
        SimClock {
            now: self.now,
            seed: self.seed,
            step_count: self.step_count,
            plan_window: TimeWindow { from, to },
            last_step: self.last_step.clone(),
        }
    }
}

fn parse_step(v: Option<serde_json::Value>) -> Option<StepLog> {
    v.and_then(|j| serde_json::from_value(j).ok())
}

pub async fn clock(conn: &mut PgConnection) -> AppResult<Clock> {
    let r = sqlx::query!("SELECT now_at, seed, step_count, last_step FROM sim_clock WHERE id = 1")
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::Internal("sim clock is not initialised (run with SEED_DEMO=true)".into()))?;
    Ok(Clock { now: r.now_at, seed: r.seed, step_count: r.step_count, last_step: parse_step(r.last_step) })
}

/// Lock the clock row: serialises sim step/reset against each other and against load writes.
pub async fn clock_for_update(conn: &mut PgConnection) -> AppResult<Clock> {
    let r = sqlx::query!("SELECT now_at, seed, step_count, last_step FROM sim_clock WHERE id = 1 FOR UPDATE")
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::Internal("sim clock is not initialised (run with SEED_DEMO=true)".into()))?;
    Ok(Clock { now: r.now_at, seed: r.seed, step_count: r.step_count, last_step: parse_step(r.last_step) })
}

/// Shared lock on the clock row for load writes (step/reset take FOR UPDATE).
pub async fn clock_for_share(conn: &mut PgConnection) -> AppResult<Clock> {
    let r = sqlx::query!("SELECT now_at, seed, step_count, last_step FROM sim_clock WHERE id = 1 FOR SHARE")
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::Internal("sim clock is not initialised (run with SEED_DEMO=true)".into()))?;
    Ok(Clock { now: r.now_at, seed: r.seed, step_count: r.step_count, last_step: parse_step(r.last_step) })
}

pub async fn settings(conn: &mut PgConnection) -> AppResult<PlanSettings> {
    let r = sqlx::query!("SELECT * FROM plan_settings WHERE id = 1")
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::Internal("plan_settings row missing".into()))?;
    Ok(PlanSettings {
        road_factor_milli: r.road_factor_milli,
        freight_micros_per_gal_km: r.freight_micros_per_gal_km,
        avg_speed_kmh: r.avg_speed_kmh,
        load_minutes: r.load_minutes,
        unload_minutes: r.unload_minutes,
        legal_max_duty_minutes: r.legal_max_duty_minutes,
        runout_amber_margin_minutes: r.runout_amber_margin_minutes,
        inventory_red_minutes: r.inventory_red_minutes,
        shift_amber_pct: r.shift_amber_pct,
        landed_amber_delta_micros: r.landed_amber_delta_micros,
        plan_window_start_hour_utc: r.plan_window_start_hour_utc,
    })
}

pub fn product_ref(id: i64, code: &str, name: String) -> AppResult<ProductRef> {
    let code = ProductCode::parse(code).ok_or_else(|| AppError::Internal(format!("unknown product code {code}")))?;
    Ok(ProductRef { id, code, name })
}
