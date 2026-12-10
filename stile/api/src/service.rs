//! Tutoring services shared by the HTTP handlers and the live simulator (one code path):
//! start a problem (selection + generation), submit a step, reveal a hint, build problem state.
//! Each takes a connection inside the caller's transaction and an explicit `now`.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;

use crate::domain::bkt::{self, Params, THRESHOLD};
use crate::domain::check::Verdict;
use crate::domain::generator::{compile, ParamSpec, Spec};
use crate::domain::selection::{select, Candidate, Choice};
use crate::domain::skills::{SkillCode, StepKind};
use crate::domain::tutor::{self, EngineError};
use crate::error::{AppError, AppResult};
use crate::model::{
    EquationDto, ExplainDto, Hint, HintResult, MasteryChange, ProblemState, SkillMastery, SkillRef, StepResult, StepView,
    TemplateParam,
};
use crate::store::catalog::{self, MasteryRow, SkillRow};
use crate::store::problems::{self, EventRow, NewEvent, NewProblem, ProblemRow, ProblemUpdate};
use crate::store::templates::{self, TemplateRow};

pub const HINT_LEVELS: i32 = 3;

pub fn skill_ref_id(id: i64) -> Option<SkillRef> {
    SkillCode::from_id(id).map(SkillRef::from)
}

/// P(L) per skill index for a student (P(L0) when unobserved) and the observation counts.
pub fn p_l_table(skills: &[SkillRow], rows: &[MasteryRow]) -> ([f64; 8], [i32; 8]) {
    let mut p = [0.0; 8];
    let mut n = [0; 8];
    for s in skills {
        if let Some(code) = SkillCode::from_id(s.id) {
            p[code.index()] = s.p_l0;
        }
    }
    for m in rows {
        if let Some(code) = SkillCode::from_id(m.skill_id) {
            p[code.index()] = m.p_l;
            n[code.index()] = m.n_obs;
        }
    }
    (p, n)
}

pub fn skill_masteries(skill_ids: &[i64], p: &[f64; 8], n: &[i32; 8]) -> Vec<SkillMastery> {
    skill_ids
        .iter()
        .filter_map(|id| SkillCode::from_id(*id))
        .map(|s| SkillMastery {
            skill: s.into(),
            p_l: bkt::round4(p[s.index()]),
            n_obs: n[s.index()],
            mastered: p[s.index()] >= THRESHOLD,
        })
        .collect()
}

pub fn workspace_status(skills: &[SkillMastery], started: bool) -> &'static str {
    if !skills.is_empty() && skills.iter().all(|s| s.mastered) {
        "mastered"
    } else if started {
        "in_progress"
    } else {
        "not_started"
    }
}

pub fn spec_of(t: &TemplateRow) -> AppResult<Spec> {
    let params: Vec<TemplateParam> = serde_json::from_value(t.params.clone()).map_err(AppError::internal)?;
    Ok(Spec {
        pattern: t.pattern.clone(),
        params: params.into_iter().map(|p| ParamSpec { name: p.name, min: p.min, max: p.max, nonzero: p.nonzero }).collect(),
        derived: t.derived.clone(),
        solution_min: t.solution_min.into(),
        solution_max: t.solution_max.into(),
    })
}

/// Selection for a student in a workspace (read-only): the template and the reason line.
pub async fn choose(conn: &mut PgConnection, user_id: i64, ws: i64) -> AppResult<Option<(TemplateRow, Choice)>> {
    let tpls = templates::of_workspace(&mut *conn, ws).await?;
    if tpls.is_empty() {
        return Ok(None);
    }
    let skills = catalog::skills(&mut *conn).await?;
    let rows = catalog::mastery_of(&mut *conn, user_id).await?;
    let (p, _) = p_l_table(&skills, &rows);
    let seen = problems::template_last_seen(&mut *conn, user_id, ws).await?;
    let cands: Vec<Candidate> = tpls
        .iter()
        .map(|t| Candidate {
            template_id: t.id,
            skills: t.skill_ids.iter().filter_map(|id| SkillCode::from_id(*id)).collect(),
            last_seen: seen.iter().find(|(id, _)| *id == t.id).map(|(_, s)| *s),
        })
        .collect();
    let Some(choice) = select(&cands, |s| p[s.index()]) else { return Ok(None) };
    let tpl = tpls.into_iter().find(|t| t.id == choice.template_id);
    Ok(tpl.map(|t| (t, choice)))
}

/// The open problem in a workspace, or a new one chosen by selection. `created` is false when
/// one was already open (idempotent).
pub async fn start_problem(
    conn: &mut PgConnection,
    user_id: i64,
    ws: i64,
    seed: u64,
    now: DateTime<Utc>,
) -> AppResult<(ProblemRow, bool)> {
    if let Some(p) = problems::open_in_workspace(&mut *conn, user_id, ws).await? {
        return Ok((p, false));
    }
    let no_templates = || {
        AppError::conflict(
            "no-templates",
            "No templates",
            "This workspace has no problem templates yet. Ask your teacher to add one.",
        )
    };
    let (tpl, choice) = choose(&mut *conn, user_id, ws).await?.ok_or_else(no_templates)?;
    let compiled = compile(&spec_of(&tpl)?).map_err(|e| AppError::internal(e.message))?;
    let inst = compiled.instance(seed).ok_or_else(no_templates)?;
    let row = problems::insert(
        &mut *conn,
        &NewProblem {
            user_id,
            workspace_id: ws,
            template_id: tpl.id,
            seed: (seed & (i64::MAX as u64)) as i64,
            text: &inst.text,
            display: &inst.display,
            solution_num: inst.solution.num(),
            solution_den: inst.solution.den(),
            reason: &choice.reason,
            at: now,
        },
    )
    .await?;
    Ok((row, true))
}

/// Apply one BKT observation and return the change.
async fn observe(
    conn: &mut PgConnection,
    user_id: i64,
    skill: SkillCode,
    correct: bool,
    now: DateTime<Utc>,
) -> AppResult<MasteryChange> {
    let params: Params = catalog::params_for_share(&mut *conn, skill.id())
        .await?
        .ok_or_else(|| AppError::internal("skill row missing"))?;
    let before = catalog::mastery_one(&mut *conn, user_id, skill.id()).await?.map_or(params.p_l0, |m| m.p_l);
    let (after, _) = bkt::update(before, correct, &params);
    catalog::record_observation(&mut *conn, user_id, skill.id(), after, now).await?;
    Ok(MasteryChange {
        skill: skill.into(),
        before: bkt::round4(before),
        after: bkt::round4(after),
        mastered: after >= THRESHOLD,
    })
}

/// The stored/served shape of a rejected line's explain (contract `Explain`).
pub fn explain_value(e: &crate::domain::check::Explain) -> AppResult<serde_json::Value> {
    let dto = ExplainDto { before: e.before.into(), after: e.after.into(), text: e.text.clone() };
    serde_json::to_value(dto).map_err(AppError::internal)
}

fn engine_error(e: EngineError) -> AppError {
    match e {
        EngineError::Parse(p) => AppError::field("text", p.message),
        EngineError::Overflow => AppError::Overflow,
    }
}

fn not_found(id: i64) -> AppError {
    AppError::NotFound(format!("Problem {id} does not exist."))
}

fn already_solved() -> AppError {
    AppError::conflict("already-solved", "Already solved", "This problem is already solved. Start the next one.")
}

pub fn step_view(e: &EventRow) -> StepView {
    StepView {
        id: e.id,
        line_no: e.line_no,
        input: e.input.clone().unwrap_or_default(),
        display: e.display.clone().unwrap_or_default(),
        verdict: e.verdict.clone().unwrap_or_else(|| "rejected".into()),
        step_kind: e.step_kind.clone(),
        step_name: e.step_kind.as_deref().and_then(StepKind::from_code).map(|k| k.name().to_string()),
        skill: e.skill_id.and_then(skill_ref_id),
        reason: e.reason.clone(),
        message: e.message.clone(),
        explain: e.explain.clone(),
        created_at: e.created_at,
    }
}

/// Submit a line on my problem. 404 not mine, 409 solved / stale line, 422 parse or overflow.
pub async fn submit_step(
    conn: &mut PgConnection,
    user_id: i64,
    problem_id: i64,
    line_no: i64,
    text: &str,
    now: DateTime<Utc>,
) -> AppResult<StepResult> {
    let p = problems::lock_own(&mut *conn, problem_id, user_id).await?.ok_or_else(|| not_found(problem_id))?;
    if p.solved_at.is_some() {
        return Err(already_solved());
    }
    if line_no != i64::from(p.next_line_no) {
        return Err(AppError::conflict(
            "stale-line",
            "Stale line",
            format!("Line {line_no} is not the next line. The next line is {}.", p.next_line_no),
        ));
    }
    let text = text.trim();
    let eval = tutor::evaluate(&p.current_line, text).map_err(engine_error)?;
    let (any_on_line, _) = problems::line_state(&mut *conn, p.id, p.next_line_no).await?;
    let mut mastery = Vec::new();
    let obs = eval.observation(!any_on_line);
    if let Some((skill, correct)) = obs {
        mastery.push(observe(&mut *conn, user_id, skill, correct, now).await?);
    }
    let mut ev = NewEvent {
        problem_id: p.id,
        user_id,
        kind: "step",
        line_no: p.next_line_no,
        input: Some(text.to_string()),
        display: Some(eval.display.clone()),
        obs_skill_id: obs.map(|(s, _)| s.id()),
        obs_correct: obs.map(|(_, c)| c),
        created_at: now,
        ..NewEvent::default()
    };
    let solved = eval.solved();
    match &eval.verdict {
        Verdict::Accepted { kind, .. } => {
            ev.verdict = Some("accepted");
            ev.step_kind = Some(kind.code());
            ev.skill_id = eval.credited.map(SkillCode::id);
        }
        Verdict::Rejected { reason, message, explain } => {
            ev.verdict = Some("rejected");
            ev.reason = Some(reason.code());
            ev.message = Some(message.clone());
            ev.explain = Some(explain_value(explain)?);
        }
    }
    let id = problems::insert_event(&mut *conn, &ev).await?;
    let accepted = eval.accepted();
    let next_line_no = if accepted { p.next_line_no + 1 } else { p.next_line_no };
    problems::update_after_event(
        &mut *conn,
        &ProblemUpdate {
            id: p.id,
            current_line: if accepted { text } else { &p.current_line },
            next_line_no,
            steps_inc: i32::from(accepted),
            errors_inc: i32::from(eval.is_error()),
            bottom_out: false,
            solved_at: solved.then_some(now),
            at: now,
        },
    )
    .await?;
    let next_reason = if solved { choose(&mut *conn, user_id, p.workspace_id).await?.map(|(_, c)| c.reason) } else { None };
    let row = EventRow {
        id,
        problem_id: p.id,
        kind: "step".into(),
        line_no: p.next_line_no,
        input: ev.input,
        display: ev.display,
        verdict: ev.verdict.map(str::to_string),
        step_kind: ev.step_kind.map(str::to_string),
        skill_id: ev.skill_id,
        reason: ev.reason.map(str::to_string),
        message: ev.message,
        explain: ev.explain,
        hint_level: None,
        hint_text: None,
        created_at: now,
    };
    Ok(StepResult { step: step_view(&row), mastery, solved, next_line_no, next_reason })
}

/// Reveal hint `level` for the current line of my unsolved problem.
pub async fn request_hint(
    conn: &mut PgConnection,
    user_id: i64,
    problem_id: i64,
    level: i32,
    now: DateTime<Utc>,
) -> AppResult<HintResult> {
    let p = problems::lock_own(&mut *conn, problem_id, user_id).await?.ok_or_else(|| not_found(problem_id))?;
    if p.solved_at.is_some() {
        return Err(already_solved());
    }
    let (any_on_line, shown) = problems::line_state(&mut *conn, p.id, p.next_line_no).await?;
    let max_shown = shown.iter().map(|(l, _)| i32::from(*l)).max().unwrap_or(0);
    if level > max_shown + 1 {
        return Err(AppError::conflict(
            "hint-order",
            "Hint order",
            format!("Show hint {} first. Hints open one level at a time.", max_shown + 1),
        ));
    }
    let ideal = tutor::ideal(&p.current_line)
        .map_err(engine_error)?
        .ok_or_else(|| AppError::internal("no ideal step on an unsolved problem"))?;
    let line = (level == HINT_LEVELS).then(|| EquationDto { text: ideal.text.clone(), display: ideal.display.clone() });
    if level <= max_shown {
        let text = shown.iter().find(|(l, _)| i32::from(*l) == level).map(|(_, t)| t.clone()).unwrap_or_default();
        return Ok(HintResult { level, of: HINT_LEVELS, text, line, counted: false, mastery: Vec::new() });
    }
    let level_u8 = u8::try_from(level).unwrap_or(1);
    let text = ideal.hint(level_u8);
    let counted = !any_on_line;
    let mut mastery = Vec::new();
    if counted {
        mastery.push(observe(&mut *conn, user_id, ideal.skill, false, now).await?);
    }
    problems::insert_event(
        &mut *conn,
        &NewEvent {
            problem_id: p.id,
            user_id,
            kind: "hint",
            line_no: p.next_line_no,
            hint_level: Some(i16::from(level_u8)),
            hint_text: Some(text.clone()),
            obs_skill_id: counted.then_some(ideal.skill.id()),
            obs_correct: counted.then_some(false),
            created_at: now,
            ..NewEvent::default()
        },
    )
    .await?;
    problems::update_after_event(
        &mut *conn,
        &ProblemUpdate {
            id: p.id,
            current_line: &p.current_line,
            next_line_no: p.next_line_no,
            steps_inc: 0,
            errors_inc: 0,
            bottom_out: level == HINT_LEVELS,
            solved_at: None,
            at: now,
        },
    )
    .await?;
    Ok(HintResult { level, of: HINT_LEVELS, text, line, counted, mastery })
}

/// Transcript, hints of the current line, and (when solved) the next selection reason.
pub async fn problem_state(conn: &mut PgConnection, p: &ProblemRow) -> AppResult<ProblemState> {
    let events = problems::events(&mut *conn, p.id).await?;
    let solved = p.solved_at.is_some();
    let lines = events.iter().filter(|e| e.kind == "step").map(step_view).collect();
    let hints = if solved {
        Vec::new()
    } else {
        events
            .iter()
            .filter(|e| e.kind == "hint" && e.line_no == p.next_line_no)
            .filter_map(|e| Some(Hint { level: i32::from(e.hint_level?), text: e.hint_text.clone()? }))
            .collect()
    };
    let next_reason = if solved { choose(&mut *conn, p.user_id, p.workspace_id).await?.map(|(_, c)| c.reason) } else { None };
    Ok(ProblemState {
        id: p.id,
        workspace_id: p.workspace_id,
        equation: EquationDto { text: p.equation_text.clone(), display: p.equation_display.clone() },
        lines,
        hints,
        next_line_no: p.next_line_no,
        solved,
        selection_reason: p.selection_reason.clone(),
        next_reason,
        started_at: p.started_at,
        solved_at: p.solved_at,
    })
}
