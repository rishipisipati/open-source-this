//! #4 class list, #5 class overview.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::db::{self, WindowDto, WindowStatus};
use crate::engine::Tier;
use crate::error::{parse_uuid, ApiError, ApiResult, Problem};
use crate::AppState;

#[derive(Serialize, utoipa::ToSchema)]
pub struct ClassSummary {
    pub id: Uuid,
    pub name: String,
    pub grade: i16,
    pub school_name: String,
    pub student_count: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ClassList {
    pub classes: Vec<ClassSummary>,
}

#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct ResultSummary {
    pub session_id: Uuid,
    pub cs: i32,
    pub cs_se: i32,
    pub percentile: i32,
    pub tier: Tier,
    pub tested_at: DateTime<Utc>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Progress {
    pub tested: i64,
    pub total: i64,
}

#[derive(Serialize, Default, utoipa::ToSchema)]
pub struct TierCounts {
    pub on_track: i64,
    pub watch: i64,
    pub support: i64,
    pub intensive: i64,
    pub not_tested: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RosterRow {
    pub student_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub result: Option<ResultSummary>,
    pub sparkline: Vec<i32>,
    pub last_tested_at: Option<DateTime<Utc>>,
    pub open_session_id: Option<Uuid>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ClassOverview {
    pub class: ClassSummary,
    pub window_id: Uuid,
    pub windows: Vec<WindowDto>,
    pub progress: Progress,
    pub distribution: TierCounts,
    pub rows: Vec<RosterRow>,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct OverviewQuery {
    pub window_id: Option<String>,
}

#[utoipa::path(get, path = "/api/v1/classes", operation_id = "listClasses",
    responses((status = 200, body = ClassList), (status = "4XX", body = Problem)))]
pub async fn list_classes(State(st): State<AppState>, user: CurrentUser) -> ApiResult<Json<ClassList>> {
    let rows = sqlx::query_as!(
        ClassSummary,
        r#"SELECT c.id, c.name, c.grade, s.name AS school_name,
                  (SELECT count(*) FROM students st WHERE st.class_id = c.id AND st.active) AS "student_count!"
           FROM classes c JOIN schools s ON s.id = c.school_id
           WHERE $1 OR c.teacher_id = $2
           ORDER BY s.name, c.name"#,
        user.is_admin(),
        user.id
    )
    .fetch_all(&st.pool)
    .await?;
    Ok(Json(ClassList { classes: rows }))
}

/// Default window: the open one, else the most recent past one, else the first.
pub fn default_window(windows: &[WindowDto]) -> Option<Uuid> {
    windows
        .iter()
        .find(|w| w.status == WindowStatus::Open)
        .or_else(|| windows.iter().filter(|w| w.status == WindowStatus::Closed).max_by_key(|w| w.end_date))
        .or_else(|| windows.first())
        .map(|w| w.id)
}

#[utoipa::path(get, path = "/api/v1/classes/{classId}/overview", operation_id = "getClassOverview",
    params(("classId" = Uuid, Path), OverviewQuery),
    responses((status = 200, body = ClassOverview), (status = "4XX", body = Problem)))]
pub async fn class_overview(
    State(st): State<AppState>,
    user: CurrentUser,
    Path(class_id): Path<String>,
    Query(q): Query<OverviewQuery>,
) -> ApiResult<Json<ClassOverview>> {
    let class_id = parse_uuid(&class_id)?;
    let class = sqlx::query_as!(
        ClassSummary,
        r#"SELECT c.id, c.name, c.grade, s.name AS school_name,
                  (SELECT count(*) FROM students st WHERE st.class_id = c.id AND st.active) AS "student_count!"
           FROM classes c JOIN schools s ON s.id = c.school_id
           WHERE c.id = $1 AND ($2 OR c.teacher_id = $3)"#,
        class_id,
        user.is_admin(),
        user.id
    )
    .fetch_optional(&st.pool)
    .await?
    .ok_or_else(ApiError::not_found)?;

    let windows = db::current_windows(&st.pool).await?;
    let window_id = match q.window_id.as_deref().filter(|s| !s.is_empty()) {
        Some(w) => {
            let id = Uuid::parse_str(w).map_err(|_| ApiError::validation("window_id", "Not a valid window id."))?;
            let exists = sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM windows WHERE id = $1) AS "e!""#, id)
                .fetch_one(&st.pool)
                .await?;
            if !exists {
                return Err(ApiError::not_found());
            }
            id
        }
        None => default_window(&windows).ok_or_else(|| ApiError::validation("window_id", "No screening windows are set up."))?,
    };

    let students = sqlx::query!(
        "SELECT id, first_name, last_name FROM students WHERE class_id = $1 AND active ORDER BY last_name, first_name",
        class_id
    )
    .fetch_all(&st.pool)
    .await?;
    let ids: Vec<Uuid> = students.iter().map(|s| s.id).collect();
    let cuts = db::load_cuts(&st.pool).await?;
    let ranks: HashMap<Uuid, db::NormRow> = db::norm_ranks(&st.pool, &[window_id], Some(&ids))
        .await?
        .into_iter()
        .map(|r| (r.student_id, r))
        .collect();

    let spark_rows = sqlx::query!(
        r#"SELECT DISTINCT ON (t.student_id, t.window_id) t.student_id, t.cs AS "cs!", w.start_date
           FROM test_sessions t JOIN windows w ON w.id = t.window_id
           WHERE t.student_id = ANY($1) AND t.status = 'completed' AND t.answer_mode = 'live' AND t.kind = 'screening'
           ORDER BY t.student_id, t.window_id, t.completed_at DESC"#,
        &ids
    )
    .fetch_all(&st.pool)
    .await?;
    let mut sparks: HashMap<Uuid, Vec<(NaiveDate, i32)>> = HashMap::new();
    for r in spark_rows {
        sparks.entry(r.student_id).or_default().push((r.start_date, r.cs));
    }

    let last = sqlx::query!(
        r#"SELECT student_id, max(completed_at) AS "at!" FROM test_sessions
           WHERE student_id = ANY($1) AND status = 'completed' AND answer_mode = 'live'
           GROUP BY student_id"#,
        &ids
    )
    .fetch_all(&st.pool)
    .await?;
    let last: HashMap<Uuid, DateTime<Utc>> = last.into_iter().map(|r| (r.student_id, r.at)).collect();

    let open = sqlx::query!(
        r#"SELECT DISTINCT ON (student_id) student_id, id FROM test_sessions
           WHERE student_id = ANY($1) AND status = 'in_progress' AND last_activity_at > now() - interval '24 hours'
           ORDER BY student_id, (kind = 'screening') DESC, created_at DESC"#,
        &ids
    )
    .fetch_all(&st.pool)
    .await?;
    let open: HashMap<Uuid, Uuid> = open.into_iter().map(|r| (r.student_id, r.id)).collect();

    let mut dist = TierCounts::default();
    let mut rows = Vec::with_capacity(students.len());
    for s in students {
        let result = ranks.get(&s.id).map(|r| ResultSummary {
            session_id: r.session_id,
            cs: r.cs,
            cs_se: r.cs_se,
            percentile: r.percentile,
            tier: r.tier(&cuts),
            tested_at: r.completed_at,
        });
        match result.as_ref().map(|r| r.tier) {
            Some(Tier::OnTrack) => dist.on_track += 1,
            Some(Tier::Watch) => dist.watch += 1,
            Some(Tier::Support) => dist.support += 1,
            Some(Tier::Intensive) => dist.intensive += 1,
            None => dist.not_tested += 1,
        }
        let mut sp = sparks.remove(&s.id).unwrap_or_default();
        sp.sort_by_key(|p| p.0);
        let skip = sp.len().saturating_sub(8);
        rows.push(RosterRow {
            student_id: s.id,
            first_name: s.first_name,
            last_name: s.last_name,
            result,
            sparkline: sp.into_iter().skip(skip).map(|p| p.1).collect(),
            last_tested_at: last.get(&s.id).copied(),
            open_session_id: open.get(&s.id).copied(),
        });
    }
    let total = rows.len() as i64;
    let tested = total - dist.not_tested;
    Ok(Json(ClassOverview { class, window_id, windows, progress: Progress { tested, total }, distribution: dist, rows }))
}
