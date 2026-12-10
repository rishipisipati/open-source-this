//! Knowledge tracing: explain trace, BKT parameter save with replay, class heatmap.

use axum::extract::{Path, State};
use axum::Json;
use std::collections::HashMap;
use std::time::Instant;

use super::auth::CurrentUser;
use super::{path_id, ApiJson, AppState, Params, Teacher};
use crate::domain::bkt::{self, THRESHOLD};
use crate::domain::skills::SkillCode;
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::{
    BktParams, ClassMastery, ClassSummary, MasteryCell, MasteryRow, ParamsUpdateResult, Recompute, SkillDetail, SkillTrace,
    StudentRef, TraceObservation,
};
use crate::store::catalog::{self, SkillRow};
use crate::store::{classes, users};

const TRACE_LIMIT: usize = 100;

pub fn skill_detail(s: &SkillRow) -> Option<SkillDetail> {
    let code = SkillCode::from_id(s.id)?;
    Some(SkillDetail {
        id: s.id,
        code: code.code(),
        name: code.name(),
        params: s.params().into(),
        defaults: s.defaults().into(),
        updated_at: s.updated_at,
    })
}

fn skill_not_found(id: i64) -> AppError {
    AppError::NotFound(format!("Skill {id} does not exist."))
}

pub async fn trace(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    Params(q): Params,
) -> AppResult<Json<SkillTrace>> {
    let skill_id = path_id(&raw, "Skill")?;
    let code = SkillCode::from_id(skill_id).ok_or_else(|| skill_not_found(skill_id))?;
    let asked = match q.get("student_id") {
        None => None,
        Some(v) => Some(
            v.parse::<i64>()
                .ok()
                .filter(|v| *v >= 1)
                .ok_or_else(|| AppError::field("student_id", "Use a student id (a positive whole number)."))?,
        ),
    };
    let mut conn = st.pool.acquire().await?;
    let (student_id, name) = if me.user.role == "teacher" {
        let sid = asked.ok_or_else(|| AppError::field("student_id", "Choose a student to see their trace."))?;
        let name = classes::student_of_teacher(&mut *conn, me.user.id, sid)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Student {sid} is not in your classes.")))?;
        (sid, name)
    } else {
        if asked.is_some_and(|sid| sid != me.user.id) {
            return Err(AppError::Forbidden("Students can only see their own trace.".into()));
        }
        let name = users::name(&mut *conn, me.user.id).await?.unwrap_or_else(|| me.user.name.clone());
        (me.user.id, name)
    };
    let skills = catalog::skills(&mut *conn).await?;
    let row = skills.iter().find(|s| s.id == skill_id).ok_or_else(|| skill_not_found(skill_id))?;
    let params = row.params();
    let rows = catalog::trace(&mut *conn, student_id, skill_id).await?;
    let mut p = params.p_l0;
    let mut obs = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        let (post, arithmetic) = bkt::update(p, r.correct, &params);
        let hint = r.kind == "hint";
        obs.push(TraceObservation {
            n: i as i64 + 1,
            at: r.created_at,
            source: if hint { "hint" } else { "step" },
            step_id: (!hint).then_some(r.id),
            line: if hint {
                format!("Hint {} of 3", r.hint_level.unwrap_or(1))
            } else {
                r.display.clone().unwrap_or_default()
            },
            correct: r.correct,
            prior: bkt::round4(p),
            posterior: bkt::round4(post),
            arithmetic,
        });
        p = post;
    }
    let total = obs.len() as i64;
    let skip = obs.len().saturating_sub(TRACE_LIMIT);
    Ok(Json(SkillTrace {
        skill: code.into(),
        student: StudentRef { id: student_id, name },
        params: params.into(),
        p_l: bkt::round4(p),
        mastered: p >= THRESHOLD,
        threshold: THRESHOLD,
        total,
        observations: obs.into_iter().skip(skip).collect(),
    }))
}

pub async fn update_params(
    State(st): State<AppState>,
    Teacher(_me): Teacher,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<BktParams>,
) -> AppResult<Json<ParamsUpdateResult>> {
    let skill_id = path_id(&raw, "Skill")?;
    let params: bkt::Params = body.into();
    let mut fe = FieldErrors::new();
    for (field, msg) in bkt::validate(&params) {
        fe.add(field, msg);
    }
    fe.check()?;
    let started = Instant::now();
    let mut tx = st.pool.begin().await?;
    let mut row = catalog::skill_for_update(&mut *tx, skill_id).await?.ok_or_else(|| skill_not_found(skill_id))?;
    row.updated_at = catalog::update_params(&mut *tx, skill_id, &params).await?;
    row.p_l0 = params.p_l0;
    row.p_t = params.p_t;
    row.p_g = params.p_g;
    row.p_s = params.p_s;
    // Replay: fold every student's observations of this skill in log order.
    let log = catalog::observations_of_skill(&mut *tx, skill_id).await?;
    let mut users: Vec<i64> = Vec::new();
    let mut p_ls: Vec<f64> = Vec::new();
    let mut counts: Vec<i32> = Vec::new();
    for (user, correct) in &log {
        if users.last() != Some(user) {
            users.push(*user);
            p_ls.push(params.p_l0);
            counts.push(0);
        }
        if let (Some(p), Some(n)) = (p_ls.last_mut(), counts.last_mut()) {
            *p = bkt::update(*p, *correct, &params).0;
            *n += 1;
        }
    }
    let skill_ids = vec![skill_id; users.len()];
    catalog::upsert_many(&mut *tx, &users, &skill_ids, &p_ls, &counts).await?;
    tx.commit().await?;
    let detail = skill_detail(&row).ok_or_else(|| skill_not_found(skill_id))?;
    Ok(Json(ParamsUpdateResult {
        skill: detail,
        recompute: Recompute {
            students: users.len() as i64,
            observations: log.len() as i64,
            duration_ms: started.elapsed().as_millis() as i64,
        },
    }))
}

pub async fn class_mastery(
    State(st): State<AppState>,
    Teacher(me): Teacher,
    Path(raw): Path<String>,
) -> AppResult<Json<ClassMastery>> {
    let class_id = path_id(&raw, "Class")?;
    let mut conn = st.pool.acquire().await?;
    let class = classes::owned(&mut *conn, class_id, me.user.id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Class {class_id} does not exist.")))?;
    let skills = catalog::skills(&mut *conn).await?;
    let students = classes::students(&mut *conn, class_id).await?;
    let cells: HashMap<(i64, i64), f64> =
        classes::mastery(&mut *conn, class_id).await?.into_iter().map(|(u, s, p)| ((u, s), p)).collect();
    let rows: Vec<MasteryRow> = students
        .iter()
        .map(|s| MasteryRow {
            student: StudentRef { id: s.id, name: s.name.clone() },
            simulated: s.simulated,
            cells: skills
                .iter()
                .map(|k| {
                    let p = cells.get(&(s.id, k.id)).copied();
                    MasteryCell { skill_id: k.id, p_l: p.map(bkt::round4), mastered: p.is_some_and(|p| p >= THRESHOLD) }
                })
                .collect(),
        })
        .collect();
    let class_average = skills
        .iter()
        .map(|k| {
            let vals: Vec<f64> = students.iter().filter_map(|s| cells.get(&(s.id, k.id)).copied()).collect();
            let avg = (!vals.is_empty()).then(|| vals.iter().sum::<f64>() / vals.len() as f64);
            MasteryCell { skill_id: k.id, p_l: avg.map(bkt::round4), mastered: avg.is_some_and(|a| a >= THRESHOLD) }
        })
        .collect();
    Ok(Json(ClassMastery {
        class: ClassSummary { id: class.id, name: class.name, student_count: class.student_count },
        threshold: THRESHOLD,
        skills: skills.iter().filter_map(skill_detail).collect(),
        students: rows,
        class_average,
    }))
}
