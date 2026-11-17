//! Shared queries: today's date, windows, cuts, rule params, access checks, norms.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::engine::norms::{self, Cuts};
use crate::engine::rule::RuleParams;
use crate::engine::{Season, Tier};
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WindowStatus {
    Upcoming,
    Open,
    Closed,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct WindowDto {
    pub id: Uuid,
    pub season: Season,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub status: WindowStatus,
}

pub fn window_status(today: NaiveDate, start: NaiveDate, end: NaiveDate) -> WindowStatus {
    if today < start {
        WindowStatus::Upcoming
    } else if today > end {
        WindowStatus::Closed
    } else {
        WindowStatus::Open
    }
}

pub async fn today(pool: &PgPool) -> ApiResult<NaiveDate> {
    let d = sqlx::query_scalar!(
        r#"SELECT (now() AT TIME ZONE COALESCE((SELECT timezone FROM settings WHERE id = 1), 'UTC'))::date AS "d!""#
    )
    .fetch_one(pool)
    .await?;
    Ok(d)
}

/// Windows of the current (latest) school year, by start date.
pub async fn current_windows(pool: &PgPool) -> ApiResult<Vec<WindowDto>> {
    let today = today(pool).await?;
    let rows = sqlx::query!(
        r#"SELECT id, season, name, start_date, end_date FROM windows
           WHERE school_year = (SELECT max(school_year) FROM windows)
           ORDER BY start_date"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| WindowDto {
            id: r.id,
            season: Season::parse(&r.season).unwrap_or(Season::Fall),
            name: r.name,
            start_date: r.start_date,
            end_date: r.end_date,
            status: window_status(today, r.start_date, r.end_date),
        })
        .collect())
}

/// Season of every window (any year).
pub async fn window_seasons(pool: &PgPool) -> ApiResult<HashMap<Uuid, (Season, String)>> {
    let rows = sqlx::query!("SELECT id, season, name FROM windows").fetch_all(pool).await?;
    Ok(rows.into_iter().map(|r| (r.id, (Season::parse(&r.season).unwrap_or(Season::Fall), r.name))).collect())
}

pub type CutMap = HashMap<(i16, Season), Cuts>;

pub async fn load_cuts(pool: &PgPool) -> ApiResult<CutMap> {
    let rows = sqlx::query!("SELECT grade, season, on_track_min, watch_min, support_min FROM tier_cuts")
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            Season::parse(&r.season).map(|s| {
                ((r.grade, s), Cuts { on_track_min: r.on_track_min, watch_min: r.watch_min, support_min: r.support_min })
            })
        })
        .collect())
}

pub fn cuts_for(map: &CutMap, grade: i16, season: Season) -> Cuts {
    map.get(&(grade, season)).copied().unwrap_or(Cuts::DEFAULT)
}

pub async fn rule_params(pool: &PgPool) -> ApiResult<(RuleParams, i32)> {
    let r = sqlx::query!("SELECT version, consecutive_points, min_probes_for_trend, slope_tolerance FROM settings WHERE id = 1")
        .fetch_optional(pool)
        .await?;
    Ok(match r {
        Some(r) => (
            RuleParams {
                consecutive_points: r.consecutive_points,
                min_probes_for_trend: r.min_probes_for_trend,
                slope_tolerance: r.slope_tolerance,
            },
            r.version,
        ),
        None => (RuleParams::DEFAULT, 0),
    })
}

/// 404 unless the student exists and is visible to the user.
pub async fn check_student(pool: &PgPool, user: &CurrentUser, student_id: Uuid) -> ApiResult<()> {
    let ok = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM students s JOIN classes c ON c.id = s.class_id
                          WHERE s.id = $1 AND ($2 OR c.teacher_id = $3)) AS "ok!""#,
        student_id,
        user.is_admin(),
        user.id
    )
    .fetch_one(pool)
    .await?;
    if ok {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

// ------------------------------------------------------------------ norms

/// A counted screening that is in its norm group, with its rank counts.
#[derive(Debug, Clone)]
pub struct NormRow {
    pub session_id: Uuid,
    pub student_id: Uuid,
    pub window_id: Uuid,
    pub grade: i16,
    pub season: Season,
    pub cs: i32,
    pub cs_se: i32,
    pub completed_at: DateTime<Utc>,
    pub percentile: i32,
}

impl NormRow {
    pub fn tier(&self, cuts: &CutMap) -> Tier {
        norms::tier(self.percentile, &cuts_for(cuts, self.grade, self.season))
    }
}

/// Latest counted screening per (window, student), ranked within (window, grade) with
/// window functions. Optionally filtered to some students (the ranking still uses everyone).
pub async fn norm_ranks(pool: &PgPool, window_ids: &[Uuid], student_ids: Option<&[Uuid]>) -> ApiResult<Vec<NormRow>> {
    let rows = sqlx::query!(
        r#"WITH latest AS (
               SELECT DISTINCT ON (window_id, student_id) id, student_id, window_id, grade, cs, cs_se, completed_at
               FROM test_sessions
               WHERE window_id = ANY($1) AND status = 'completed' AND answer_mode = 'live' AND kind = 'screening'
               ORDER BY window_id, student_id, completed_at DESC
           ), ranked AS (
               SELECT l.*,
                      rank() OVER (PARTITION BY window_id, grade ORDER BY cs) - 1 AS below,
                      count(*) OVER (PARTITION BY window_id, grade, cs) AS equal,
                      count(*) OVER (PARTITION BY window_id, grade) AS n
               FROM latest l
           )
           SELECT r.id AS "id!", r.student_id AS "student_id!", r.window_id AS "window_id!", r.grade AS "grade!",
                  w.season, r.cs AS "cs!", r.cs_se AS "cs_se!", r.completed_at AS "completed_at!",
                  r.below AS "below!", r.equal AS "equal!", r.n AS "n!"
           FROM ranked r JOIN windows w ON w.id = r.window_id
           WHERE $2::uuid[] IS NULL OR r.student_id = ANY($2)"#,
        window_ids,
        student_ids as Option<&[Uuid]>
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| NormRow {
            session_id: r.id,
            student_id: r.student_id,
            window_id: r.window_id,
            grade: r.grade,
            season: Season::parse(&r.season).unwrap_or(Season::Fall),
            cs: r.cs,
            cs_se: r.cs_se,
            completed_at: r.completed_at,
            percentile: norms::percentile(r.below, r.equal, r.n),
        })
        .collect())
}

/// Percentile of a result that is not in the live group (simulated or superseded):
/// ranked against the group, counting itself.
pub async fn percentile_outside(pool: &PgPool, window_id: Uuid, grade: i16, cs: i32) -> ApiResult<i32> {
    let r = sqlx::query!(
        r#"WITH latest AS (
               SELECT DISTINCT ON (student_id) cs
               FROM test_sessions
               WHERE window_id = $1 AND grade = $2 AND status = 'completed' AND answer_mode = 'live' AND kind = 'screening'
               ORDER BY student_id, completed_at DESC
           )
           SELECT count(*) FILTER (WHERE cs < $3) AS "below!", count(*) FILTER (WHERE cs = $3) AS "equal!", count(*) AS "n!"
           FROM latest"#,
        window_id,
        grade,
        cs
    )
    .fetch_one(pool)
    .await?;
    Ok(norms::percentile_outside(r.below, r.equal, r.n))
}

/// Percentile and tier for one completed screening session.
pub async fn session_norm(
    pool: &PgPool,
    session_id: Uuid,
    student_id: Uuid,
    window_id: Uuid,
    grade: i16,
    cs: i32,
    cuts: &CutMap,
) -> ApiResult<(i32, Tier)> {
    let ranks = norm_ranks(pool, &[window_id], Some(&[student_id])).await?;
    let season = window_seasons(pool).await?.get(&window_id).map(|s| s.0).unwrap_or(Season::Fall);
    let pr = match ranks.iter().find(|r| r.session_id == session_id) {
        Some(r) => r.percentile,
        None => percentile_outside(pool, window_id, grade, cs).await?,
    };
    Ok((pr, norms::tier(pr, &cuts_for(cuts, grade, season))))
}
