//! #6 student detail, #7 goal, #8 start intervention, #9 end intervention.

use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::db::{self, WindowDto};
use crate::engine::rule::{self, Decision, GoalLine, Trend};
use crate::engine::scale::round_dp;
use crate::engine::{norms, TestKind, Tier};
use crate::error::{is_constraint, parse_uuid, ApiError, ApiJson, ApiResult, Problem};
use crate::routes::classes::ResultSummary;
use crate::AppState;

#[derive(Serialize, utoipa::ToSchema)]
pub struct StudentInfo {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub grade: i16,
    pub class_id: Uuid,
    pub class_name: String,
    pub school_name: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct GoalDto {
    pub id: Uuid,
    pub baseline_cs: i32,
    pub baseline_date: NaiveDate,
    pub target_cs: i32,
    pub end_date: NaiveDate,
    pub aim_slope_per_week: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct DatedCs {
    pub date: NaiveDate,
    pub cs: i32,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct InterventionDto {
    pub id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TestRow {
    pub session_id: Uuid,
    pub kind: TestKind,
    pub date: NaiveDate,
    pub window_id: Option<Uuid>,
    pub cs: i32,
    pub cs_se: i32,
    pub percentile: Option<i32>,
    pub tier: Option<Tier>,
    pub items: i64,
    pub stop_reason: String,
    pub counted: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct StudentDetail {
    pub student: StudentInfo,
    pub current: Option<ResultSummary>,
    pub windows: Vec<WindowDto>,
    pub goal: Option<GoalDto>,
    pub goal_baseline: Option<DatedCs>,
    pub trend: Option<Trend>,
    pub decision: Decision,
    pub interventions: Vec<InterventionDto>,
    pub tests: Vec<TestRow>,
}

fn goal_dto(id: Uuid, baseline_cs: i32, baseline_date: NaiveDate, target_cs: i32, end_date: NaiveDate, created_at: DateTime<Utc>) -> GoalDto {
    let line = GoalLine { baseline_cs, baseline_date, target_cs, end_date };
    GoalDto { id, baseline_cs, baseline_date, target_cs, end_date, aim_slope_per_week: round_dp(line.aim_slope(), 1), created_at }
}

#[utoipa::path(get, path = "/api/v1/students/{studentId}", operation_id = "getStudent",
    params(("studentId" = Uuid, Path)),
    responses((status = 200, body = StudentDetail), (status = "4XX", body = Problem)))]
pub async fn get_student(State(st): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> ApiResult<Json<StudentDetail>> {
    let id = parse_uuid(&id)?;
    let student = sqlx::query_as!(
        StudentInfo,
        r#"SELECT s.id, s.first_name, s.last_name, s.grade, c.id AS class_id, c.name AS class_name, sc.name AS school_name
           FROM students s JOIN classes c ON c.id = s.class_id JOIN schools sc ON sc.id = c.school_id
           WHERE s.id = $1 AND ($2 OR c.teacher_id = $3)"#,
        id,
        user.is_admin(),
        user.id
    )
    .fetch_optional(&st.pool)
    .await?
    .ok_or_else(ApiError::not_found)?;

    let windows = db::current_windows(&st.pool).await?;
    let cuts = db::load_cuts(&st.pool).await?;
    let seasons = db::window_seasons(&st.pool).await?;
    let (params, _) = db::rule_params(&st.pool).await?;

    let sessions = sqlx::query!(
        r#"SELECT t.id, t.kind, t.window_id, t.grade, t.answer_mode AS "answer_mode!", t.cs AS "cs!", t.cs_se AS "cs_se!",
                  t.stop_reason AS "stop_reason!", t.completed_on AS "completed_on!", t.completed_at AS "completed_at!",
                  (SELECT count(*) FROM responses r WHERE r.session_id = t.id) AS "items!"
           FROM test_sessions t
           WHERE t.student_id = $1 AND t.status = 'completed'
           ORDER BY t.completed_at, t.created_at"#,
        id
    )
    .fetch_all(&st.pool)
    .await?;

    let screening_windows: Vec<Uuid> = sessions.iter().filter_map(|s| s.window_id).collect();
    let ranks: HashMap<Uuid, db::NormRow> = db::norm_ranks(&st.pool, &screening_windows, Some(&[id]))
        .await?
        .into_iter()
        .map(|r| (r.session_id, r))
        .collect();

    let mut tests = Vec::with_capacity(sessions.len());
    for s in &sessions {
        let kind = TestKind::parse(&s.kind).unwrap_or(TestKind::Probe);
        let counted = s.answer_mode == "live";
        let (percentile, tier) = match (kind, s.window_id) {
            (TestKind::Screening, Some(w)) => {
                let season = seasons.get(&w).map(|x| x.0).unwrap_or(crate::engine::Season::Fall);
                let pr = match ranks.get(&s.id) {
                    Some(r) => r.percentile,
                    None => db::percentile_outside(&st.pool, w, s.grade, s.cs).await?,
                };
                (Some(pr), Some(norms::tier(pr, &db::cuts_for(&cuts, s.grade, season))))
            }
            _ => (None, None),
        };
        tests.push(TestRow {
            session_id: s.id,
            kind,
            date: s.completed_on,
            window_id: s.window_id,
            cs: s.cs,
            cs_se: s.cs_se,
            percentile,
            tier,
            items: s.items,
            stop_reason: s.stop_reason.clone(),
            counted,
        });
    }

    let current = sessions
        .iter()
        .rev()
        .find(|s| s.kind == "screening" && s.answer_mode == "live")
        .and_then(|s| {
            let t = tests.iter().find(|t| t.session_id == s.id)?;
            Some(ResultSummary {
                session_id: s.id,
                cs: s.cs,
                cs_se: s.cs_se,
                percentile: t.percentile?,
                tier: t.tier?,
                tested_at: s.completed_at,
            })
        });

    let goal_baseline = sessions
        .iter()
        .rev()
        .find(|s| s.answer_mode == "live")
        .map(|s| DatedCs { date: s.completed_on, cs: s.cs });

    let goal_row = sqlx::query!(
        "SELECT id, baseline_cs, baseline_date, target_cs, end_date, created_at FROM goals WHERE student_id = $1 AND closed_at IS NULL",
        id
    )
    .fetch_optional(&st.pool)
    .await?;
    let line = goal_row.as_ref().map(|g| GoalLine {
        baseline_cs: g.baseline_cs,
        baseline_date: g.baseline_date,
        target_cs: g.target_cs,
        end_date: g.end_date,
    });
    let points: Vec<(NaiveDate, i32)> = match &line {
        Some(l) => sessions
            .iter()
            .filter(|s| s.kind == "probe" && s.answer_mode == "live" && s.completed_on >= l.baseline_date)
            .map(|s| (s.completed_on, s.cs))
            .collect(),
        None => vec![],
    };
    let mut points = points;
    points.sort_by_key(|p| p.0);
    let trend = if line.is_some() { rule::trend(&points, &params) } else { None };
    let decision = rule::decide(line.as_ref(), &points, &params);
    let goal = goal_row.map(|g| goal_dto(g.id, g.baseline_cs, g.baseline_date, g.target_cs, g.end_date, g.created_at));

    let interventions = sqlx::query_as!(
        InterventionDto,
        "SELECT id, name, start_date, end_date FROM interventions WHERE student_id = $1 ORDER BY start_date, created_at",
        id
    )
    .fetch_all(&st.pool)
    .await?;

    Ok(Json(StudentDetail { student, current, windows, goal, goal_baseline, trend, decision, interventions, tests }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct GoalUpsert {
    pub target_cs: i64,
    pub end_date: NaiveDate,
    #[serde(default)]
    pub rebaseline: bool,
}

#[utoipa::path(put, path = "/api/v1/students/{studentId}/goal", operation_id = "putGoal",
    params(("studentId" = Uuid, Path)), request_body = GoalUpsert,
    responses((status = 200, body = GoalDto), (status = 422, body = Problem), (status = "4XX", body = Problem)))]
pub async fn put_goal(
    State(st): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<GoalUpsert>,
) -> ApiResult<Json<GoalDto>> {
    let id = parse_uuid(&id)?;
    db::check_student(&st.pool, &user, id).await?;
    if !(100..=900).contains(&body.target_cs) {
        return Err(ApiError::validation("target_cs", "Target must be between 100 and 900."));
    }
    let target = body.target_cs as i32;
    let mut tx = st.pool.begin().await?;
    // Serialise goal writes per student.
    sqlx::query!("SELECT id FROM students WHERE id = $1 FOR UPDATE", id).fetch_one(&mut *tx).await?;
    let active = sqlx::query!(
        "SELECT id, baseline_cs, baseline_date, created_at FROM goals WHERE student_id = $1 AND closed_at IS NULL",
        id
    )
    .fetch_optional(&mut *tx)
    .await?;
    let check_end = |baseline: NaiveDate| -> ApiResult<()> {
        if body.end_date < baseline + Duration::days(14) {
            return Err(ApiError::validation(
                "end_date",
                format!("End date must be at least 2 weeks after the baseline ({}).", baseline + Duration::days(14)),
            ));
        }
        Ok(())
    };
    let out = match active {
        Some(g) if !body.rebaseline => {
            check_end(g.baseline_date)?;
            sqlx::query!(
                "UPDATE goals SET target_cs = $2, end_date = $3, updated_at = now() WHERE id = $1",
                g.id,
                target,
                body.end_date
            )
            .execute(&mut *tx)
            .await?;
            goal_dto(g.id, g.baseline_cs, g.baseline_date, target, body.end_date, g.created_at)
        }
        active => {
            let base = sqlx::query!(
                r#"SELECT id, cs AS "cs!", completed_on AS "completed_on!" FROM test_sessions
                   WHERE student_id = $1 AND status = 'completed' AND answer_mode = 'live'
                   ORDER BY completed_at DESC LIMIT 1"#,
                id
            )
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(ApiError::no_baseline)?;
            check_end(base.completed_on)?;
            if let Some(g) = active {
                sqlx::query!("UPDATE goals SET closed_at = now(), updated_at = now() WHERE id = $1", g.id)
                    .execute(&mut *tx)
                    .await?;
            }
            let row = sqlx::query!(
                r#"INSERT INTO goals (student_id, baseline_session_id, baseline_cs, baseline_date, target_cs, end_date, created_by)
                   VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id, created_at"#,
                id,
                base.id,
                base.cs,
                base.completed_on,
                target,
                body.end_date,
                user.id
            )
            .fetch_one(&mut *tx)
            .await?;
            goal_dto(row.id, base.cs, base.completed_on, target, body.end_date, row.created_at)
        }
    };
    tx.commit().await?;
    Ok(Json(out))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct InterventionStart {
    pub name: String,
    pub start_date: NaiveDate,
}

#[utoipa::path(post, path = "/api/v1/students/{studentId}/interventions", operation_id = "startIntervention",
    params(("studentId" = Uuid, Path)), request_body = InterventionStart,
    responses((status = 201, body = InterventionDto), (status = 409, body = Problem), (status = 422, body = Problem), (status = "4XX", body = Problem)))]
pub async fn start_intervention(
    State(st): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<InterventionStart>,
) -> ApiResult<(StatusCode, Json<InterventionDto>)> {
    let id = parse_uuid(&id)?;
    db::check_student(&st.pool, &user, id).await?;
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(ApiError::validation("name", "Name must be 1 to 80 characters."));
    }
    let res = sqlx::query_as!(
        InterventionDto,
        r#"INSERT INTO interventions (student_id, name, start_date, created_by) VALUES ($1, $2, $3, $4)
           RETURNING id, name, start_date, end_date"#,
        id,
        name,
        body.start_date,
        user.id
    )
    .fetch_one(&st.pool)
    .await;
    match res {
        Ok(r) => Ok((StatusCode::CREATED, Json(r))),
        Err(e) if is_constraint(&e, "23505", Some("interventions_one_active_idx")) => Err(ApiError::conflict(
            "intervention-active",
            "An intervention is already running",
            "Stop the current intervention before starting another.",
        )),
        Err(e) => Err(e.into()),
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct InterventionEnd {
    pub end_date: NaiveDate,
}

#[utoipa::path(post, path = "/api/v1/interventions/{interventionId}/end", operation_id = "endIntervention",
    params(("interventionId" = Uuid, Path)), request_body = InterventionEnd,
    responses((status = 200, body = InterventionDto), (status = 409, body = Problem), (status = 422, body = Problem), (status = "4XX", body = Problem)))]
pub async fn end_intervention(
    State(st): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<InterventionEnd>,
) -> ApiResult<Json<InterventionDto>> {
    let id = parse_uuid(&id)?;
    let mut tx = st.pool.begin().await?;
    let iv = sqlx::query!(
        r#"SELECT i.id, i.start_date, i.end_date FROM interventions i
           JOIN students s ON s.id = i.student_id JOIN classes c ON c.id = s.class_id
           WHERE i.id = $1 AND ($2 OR c.teacher_id = $3)
           FOR UPDATE OF i"#,
        id,
        user.is_admin(),
        user.id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(ApiError::not_found)?;
    if iv.end_date.is_some() {
        return Err(ApiError::conflict("intervention-ended", "Intervention already ended", "This intervention has already been stopped."));
    }
    if body.end_date < iv.start_date {
        return Err(ApiError::validation("end_date", format!("End date must be on or after the start date ({}).", iv.start_date)));
    }
    let today = db::today(&st.pool).await?;
    if body.end_date > today {
        return Err(ApiError::validation("end_date", "End date cannot be in the future."));
    }
    let out = sqlx::query_as!(
        InterventionDto,
        "UPDATE interventions SET end_date = $2 WHERE id = $1 RETURNING id, name, start_date, end_date",
        id,
        body.end_date
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(out))
}
