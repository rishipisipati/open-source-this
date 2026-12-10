//! Demo seed (SEED_DEMO=true): the demo admin becomes the teacher, a demo student account, two
//! classes with 24 simulated students each, and deterministic history produced by running the
//! simulator policy over past school days. Runs in one transaction under an advisory lock.
//!
//! The history is computed in memory with the same domain core the services use
//! (`tutor::evaluate`, `tutor::ideal`, selection, generator, BKT) and written with UNNEST bulk
//! inserts: thousands of events in a few statements instead of one transaction per action.

use chrono::{DateTime, Datelike, Duration, NaiveTime, TimeZone, Utc, Weekday};
use rand_chacha::ChaCha8Rng;
use rand_core::SeedableRng;
use sqlx::{PgConnection, PgPool};
use std::collections::HashMap;

use crate::config::Config;
use crate::domain::bkt::{self, Params};
use crate::domain::check::Verdict;
use crate::domain::generator::{compile, Compiled};
use crate::domain::rational::Rational;
use crate::domain::selection::{select, Candidate};
use crate::domain::simulator::{apply, decide, tick_rng, Action, OpenProblem, Outcome, Profile, SimState, WORKSPACES};
use crate::domain::skills::SkillCode;
use crate::domain::tutor;
use crate::error::{AppError, AppResult};
use crate::http::auth::{hash_new_password, new_token};
use crate::service;
use crate::sim::profile_to_json;
use crate::store::{catalog, templates, users};

pub const DEMO_STUDENT_EMAIL: &str = "student@stile.dev";
const DEMO_STUDENT_NAME: &str = "Sam Rivera";
const SIM_PER_CLASS: usize = 24;
/// Ticks (2 s each) of simulated class time per school day.
const TICKS_PER_DAY: i64 = 150;
/// Final segment ending just now, for a handful of students, so Class live has cards.
const FINAL_TICKS: i64 = 75;

const FIRST: [&str; 48] = [
    "Dana", "Malik", "Priya", "Lucas", "Amara", "Diego", "Hana", "Owen", "Zainab", "Mateo", "Leah", "Kofi", "Sofia",
    "Ethan", "Mei", "Jonah", "Aaliyah", "Theo", "Nadia", "Caleb", "Ines", "Marcus", "Yuki", "Gabriel", "Esme", "Tariq",
    "Chloe", "Rafael", "Imani", "Felix", "Lena", "Omar", "Ruby", "Andre", "Saanvi", "Elijah", "Freya", "Kenji", "Maya",
    "Darius", "Noor", "Isaac", "Talia", "Arjun", "Wren", "Mateus", "Keira", "Samir",
];
const LAST: [&str; 48] = [
    "Whitfield", "Okonkwo", "Raman", "Brennan", "Diallo", "Herrera", "Sato", "Gallagher", "Hussain", "Alvarez", "Kaplan",
    "Mensah", "Rossi", "Lindqvist", "Chen", "Abrams", "Johnson", "Novak", "Petrova", "Underwood", "Moreau", "Bell",
    "Tanaka", "Silva", "Hart", "Rahman", "Dubois", "Castillo", "Mwangi", "Becker", "Larsen", "Farouk", "Quinn", "Baptiste",
    "Iyer", "Coleman", "Nilsson", "Watanabe", "Ortiz", "Reyes", "Haddad", "Fischer", "Levi", "Patel", "Ellison", "Costa",
    "Doyle", "Aziz",
];

pub async fn ensure_seeded(pool: &PgPool, cfg: &Config) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SELECT pg_advisory_xact_lock(4242)").execute(&mut *tx).await?;
    let admin_id = ensure_admin(&mut tx, cfg).await?;
    seed_demo(&mut tx, cfg, admin_id).await?;
    tx.commit().await?;
    Ok(())
}

/// Create the demo admin when DEMO_ADMIN_EMAIL + DEMO_ADMIN_PASSWORD are set and the user is
/// missing. The password policy (>= 12 chars) is enforced by `hash_new_password`.
async fn ensure_admin(conn: &mut PgConnection, cfg: &Config) -> AppResult<Option<i64>> {
    let (Some(email), Some(password)) = (&cfg.demo_admin_email, &cfg.demo_admin_password) else {
        return Ok(None);
    };
    if let Some(id) = users::id_by_email(&mut *conn, email).await? {
        return Ok(Some(id));
    }
    let pw = password.clone();
    let hash = tokio::task::spawn_blocking(move || hash_new_password(&pw))
        .await
        .map_err(AppError::internal)??;
    let id = users::insert(&mut *conn, email, &cfg.demo_admin_name, &hash).await?;
    tracing::info!(email = %email, "created demo admin");
    Ok(Some(id))
}

// ------------------------------------------------------------------ in-memory history

struct MemTemplate {
    id: i64,
    ws_id: i64,
    compiled: Compiled,
    skills: Vec<SkillCode>,
}

struct MemProblem {
    user_id: i64,
    ws_id: i64,
    template_id: i64,
    seed: i64,
    text: String,
    display: String,
    solution: Rational,
    reason: String,
    started_at: DateTime<Utc>,
    solved_at: Option<DateTime<Utc>>,
    current_line: String,
    next_line_no: i32,
    steps: i32,
    errors: i32,
    bottom_out: bool,
    last_event_at: DateTime<Utc>,
    line_has_events: bool,
}

#[derive(Default)]
struct MemEvent {
    problem: usize,
    user_id: i64,
    kind: &'static str,
    line_no: i32,
    input: Option<String>,
    display: Option<String>,
    verdict: Option<&'static str>,
    step_kind: Option<&'static str>,
    skill_id: Option<i64>,
    reason: Option<&'static str>,
    message: Option<String>,
    explain: Option<String>,
    hint_level: Option<i16>,
    hint_text: Option<String>,
    obs_skill_id: Option<i64>,
    obs_correct: Option<bool>,
    created_at: DateTime<Utc>,
}

struct Mem {
    params: [Params; 8],
    templates: Vec<MemTemplate>,
    ws_ids: [i64; WORKSPACES],
    mastery: HashMap<i64, ([f64; 8], [i32; 8])>,
    last_seen: HashMap<(i64, i64), i64>,
    problems: Vec<MemProblem>,
    events: Vec<MemEvent>,
}

impl Mem {
    fn p_table(&mut self, user: i64) -> &mut ([f64; 8], [i32; 8]) {
        let p0 = self.params.map(|p| p.p_l0);
        self.mastery.entry(user).or_insert((p0, [0; 8]))
    }

    fn observe(&mut self, user: i64, skill: SkillCode, correct: bool) {
        let params = self.params[skill.index()];
        let t = self.p_table(user);
        let i = skill.index();
        t.0[i] = bkt::update(t.0[i], correct, &params).0;
        t.1[i] += 1;
    }

    fn start(&mut self, user: i64, ws_pos: usize, seed: u64, now: DateTime<Utc>) -> Option<OpenProblem> {
        let ws_id = *self.ws_ids.get(ws_pos.clamp(1, WORKSPACES) - 1)?;
        let p = self.p_table(user).0;
        let cands: Vec<Candidate> = self
            .templates
            .iter()
            .filter(|t| t.ws_id == ws_id)
            .map(|t| Candidate {
                template_id: t.id,
                skills: t.skills.clone(),
                last_seen: self.last_seen.get(&(user, t.id)).copied(),
            })
            .collect();
        let choice = select(&cands, |s| p[s.index()])?;
        let tpl = self.templates.iter().find(|t| t.id == choice.template_id)?;
        let inst = tpl.compiled.instance(seed)?;
        self.last_seen.insert((user, tpl.id), now.timestamp());
        self.problems.push(MemProblem {
            user_id: user,
            ws_id,
            template_id: tpl.id,
            seed: (seed & (i64::MAX as u64)) as i64,
            text: inst.text.clone(),
            display: inst.display,
            solution: inst.solution,
            reason: choice.reason,
            started_at: now,
            solved_at: None,
            current_line: inst.text.clone(),
            next_line_no: 1,
            steps: 0,
            errors: 0,
            bottom_out: false,
            last_event_at: now,
            line_has_events: false,
        });
        Some(OpenProblem {
            problem_id: self.problems.len() as i64 - 1,
            workspace_pos: ws_pos,
            current: inst.text,
            solution: inst.solution,
            line_no: 1,
            errors_on_line: 0,
            hints_on_line: 0,
            events_on_line: 0,
        })
    }

    fn step(&mut self, user: i64, idx: usize, text: &str, now: DateTime<Utc>) -> Option<Outcome> {
        let (current, line_no, first) = {
            let p = self.problems.get(idx)?;
            (p.current_line.clone(), p.next_line_no, !p.line_has_events)
        };
        let eval = tutor::evaluate(&current, text).ok()?;
        let obs = eval.observation(first);
        if let Some((s, c)) = obs {
            self.observe(user, s, c);
        }
        let mut ev = MemEvent {
            problem: idx,
            user_id: user,
            kind: "step",
            line_no,
            input: Some(text.to_string()),
            display: Some(eval.display.clone()),
            obs_skill_id: obs.map(|(s, _)| s.id()),
            obs_correct: obs.map(|(_, c)| c),
            created_at: now,
            ..MemEvent::default()
        };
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
                ev.explain = service::explain_value(explain).ok().map(|v| v.to_string());
            }
        }
        self.events.push(ev);
        let p = self.problems.get_mut(idx)?;
        p.last_event_at = now;
        if eval.accepted() {
            p.current_line = text.to_string();
            p.next_line_no += 1;
            p.steps += 1;
            p.line_has_events = false;
            if eval.solved() {
                p.solved_at = Some(now);
            }
            Some(Outcome::Accepted { text: text.to_string(), solved: eval.solved(), skill: eval.credited })
        } else {
            p.errors += i32::from(eval.is_error());
            p.line_has_events = true;
            Some(Outcome::Rejected { error: eval.is_error(), skill: eval.expected })
        }
    }

    fn hint(&mut self, user: i64, idx: usize, level: u8, now: DateTime<Utc>) -> Option<Outcome> {
        let (current, line_no, first) = {
            let p = self.problems.get(idx)?;
            (p.current_line.clone(), p.next_line_no, !p.line_has_events)
        };
        let ideal = tutor::ideal(&current).ok()??;
        if first {
            self.observe(user, ideal.skill, false);
        }
        self.events.push(MemEvent {
            problem: idx,
            user_id: user,
            kind: "hint",
            line_no,
            hint_level: Some(i16::from(level)),
            hint_text: Some(ideal.hint(level)),
            obs_skill_id: first.then_some(ideal.skill.id()),
            obs_correct: first.then_some(false),
            created_at: now,
            ..MemEvent::default()
        });
        let p = self.problems.get_mut(idx)?;
        p.last_event_at = now;
        p.line_has_events = true;
        p.bottom_out |= level >= 3;
        Some(Outcome::Hinted { level, skill: Some(ideal.skill) })
    }

    fn execute(&mut self, st: &SimState, action: Action, now: DateTime<Utc>) -> Outcome {
        let open_idx = st.open.as_ref().and_then(|o| usize::try_from(o.problem_id).ok());
        let out = match (action, open_idx) {
            (Action::Start { workspace_pos, seed }, _) => self.start(st.user_id, workspace_pos, seed, now).map(Outcome::Started),
            (Action::Step(text), Some(i)) => self.step(st.user_id, i, &text, now),
            (Action::Hint(level), Some(i)) => self.hint(st.user_id, i, level, now),
            _ => None,
        };
        out.unwrap_or(Outcome::Failed)
    }

    /// Run ticks [from, to) of a class; `clock(tick_in_segment)` gives the tick's time.
    #[allow(clippy::too_many_arguments)]
    fn run(
        &mut self,
        students: &mut [SimState],
        only: Option<&[usize]>,
        seed: i64,
        class_id: i64,
        ticks: &mut i64,
        count: i64,
        start: DateTime<Utc>,
    ) {
        for t in 0..count {
            *ticks += 1;
            let mut rng = tick_rng(seed, class_id, *ticks);
            let base = start + Duration::seconds(2 * t);
            for (i, st) in students.iter_mut().enumerate() {
                // Every student draws from the tick stream; inactive ones discard their action.
                let action = decide(&mut rng, st, *ticks);
                if only.is_some_and(|o| !o.contains(&i)) || action == Action::Nothing {
                    continue;
                }
                let now = base + Duration::milliseconds(40 * i as i64);
                let outcome = self.execute(st, action, now);
                apply(st, outcome);
            }
        }
    }
}

/// The last `n` weekdays before today (UTC), oldest first.
fn school_days(n: u32) -> Vec<chrono::NaiveDate> {
    let mut out = Vec::new();
    let mut d = Utc::now().date_naive();
    while out.len() < n as usize {
        d = d.pred_opt().unwrap_or(d);
        if !matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
            out.push(d);
        }
    }
    out.reverse();
    out
}

fn at(date: chrono::NaiveDate, h: u32, m: u32) -> DateTime<Utc> {
    let t = NaiveTime::from_hms_opt(h, m, 0).unwrap_or_default();
    Utc.from_utc_datetime(&date.and_time(t))
}

/// Domain demo data. Idempotent: returns when the teacher already has classes.
async fn seed_demo(conn: &mut PgConnection, cfg: &Config, admin_id: Option<i64>) -> AppResult<()> {
    let Some(teacher_id) = admin_id else { return Ok(()) };
    let existing: i64 = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM classes WHERE teacher_id = $1"#, teacher_id)
        .fetch_one(&mut *conn)
        .await?;
    if existing > 0 {
        return Ok(());
    }
    sqlx::query!("UPDATE users SET role = 'teacher', name = $2 WHERE id = $1", teacher_id, cfg.demo_admin_name)
        .execute(&mut *conn)
        .await?;

    // Accounts: the demo student (same demo password, policy enforced) and 48 simulated students
    // sharing one random password hash (they cannot sign in).
    let student_pw = cfg.demo_admin_password.clone();
    let (student_hash, sim_hash) = tokio::task::spawn_blocking(move || -> AppResult<(Option<String>, String)> {
        let s = student_pw.as_deref().map(hash_new_password).transpose()?;
        Ok((s, hash_new_password(&new_token()?)?))
    })
    .await
    .map_err(AppError::internal)??;
    let demo_student = match (users::id_by_email(&mut *conn, DEMO_STUDENT_EMAIL).await?, student_hash) {
        (Some(id), _) => Some(id),
        (None, Some(h)) => Some(users::insert(&mut *conn, DEMO_STUDENT_EMAIL, DEMO_STUDENT_NAME, &h).await?),
        (None, None) => None,
    };
    let names: Vec<String> = (0..2 * SIM_PER_CLASS).map(|i| format!("{} {}", FIRST[i], LAST[(i * 7 + 3) % LAST.len()])).collect();
    let emails: Vec<String> = (0..2 * SIM_PER_CLASS).map(|i| format!("sim{:02}@students.stile.dev", i + 1)).collect();
    let sim_ids: Vec<i64> = sqlx::query_scalar!(
        "INSERT INTO users (email, name, password_hash, role, is_simulated)
         SELECT e, n, $3, 'student', true FROM UNNEST($1::text[], $2::text[]) AS t (e, n) RETURNING id",
        &emails,
        &names,
        sim_hash
    )
    .fetch_all(&mut *conn)
    .await?;
    let class_ids: Vec<i64> = sqlx::query_scalar!(
        "INSERT INTO classes (name, teacher_id) SELECT n, $2 FROM UNNEST($1::text[]) AS t (n) RETURNING id",
        &["Period 2".to_string(), "Period 5".to_string()],
        teacher_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let [p2, p5] = class_ids[..] else { return Err(AppError::internal("expected two classes")) };
    let mut enroll_class: Vec<i64> = Vec::new();
    let mut enroll_student: Vec<i64> = Vec::new();
    for (i, id) in sim_ids.iter().enumerate() {
        enroll_class.push(if i < SIM_PER_CLASS { p2 } else { p5 });
        enroll_student.push(*id);
    }
    if let Some(s) = demo_student {
        enroll_class.push(p2);
        enroll_student.push(s);
    }
    sqlx::query!(
        "INSERT INTO enrollments (class_id, student_id) SELECT * FROM UNNEST($1::int8[], $2::int8[])",
        &enroll_class,
        &enroll_student
    )
    .execute(&mut *conn)
    .await?;

    // Domain inputs for the in-memory run.
    let skills = catalog::skills(&mut *conn).await?;
    let mut params = [Params { p_l0: 0.2, p_t: 0.15, p_g: 0.2, p_s: 0.1 }; 8];
    for s in &skills {
        if let Some(c) = SkillCode::from_id(s.id) {
            params[c.index()] = s.params();
        }
    }
    let mut ws_ids = [0i64; WORKSPACES];
    for w in catalog::workspaces(&mut *conn).await? {
        if let Some(slot) = usize::try_from(w.position - 1).ok().and_then(|i| ws_ids.get_mut(i)) {
            *slot = w.id;
        }
    }
    let mut tpls = Vec::new();
    for t in templates::all(&mut *conn).await? {
        let compiled = compile(&service::spec_of(&t)?).map_err(|e| AppError::internal(e.message))?;
        tpls.push(MemTemplate {
            id: t.id,
            ws_id: t.workspace_id,
            compiled,
            skills: t.skill_ids.iter().filter_map(|id| SkillCode::from_id(*id)).collect(),
        });
    }
    let mut mem = Mem {
        params,
        templates: tpls,
        ws_ids,
        mastery: HashMap::new(),
        last_seen: HashMap::new(),
        problems: Vec::new(),
        events: Vec::new(),
    };

    // Two classes: profiles from a fixed stream, then the history days, then a short final
    // segment ending now for a handful of students.
    let days = school_days(cfg.seed_history_days);
    let now = Utc::now();
    let mut sim_rows: Vec<(i64, i64, String, f32)> = Vec::new();
    let mut sim_ticks: Vec<(i64, i64, i64)> = Vec::new();
    for (ci, class_id) in [p2, p5].into_iter().enumerate() {
        let seed = 20_261_210 + ci as i64;
        let mut prng = ChaCha8Rng::seed_from_u64(seed as u64);
        let mut students: Vec<SimState> = sim_ids[ci * SIM_PER_CLASS..(ci + 1) * SIM_PER_CLASS]
            .iter()
            .map(|id| SimState {
                user_id: *id,
                profile: Profile::random(&mut prng),
                ws_pos: 1,
                solved_in_ws: [0; WORKSPACES],
                open: None,
                idle_until: 0,
            })
            .collect();
        let initial: Vec<f32> = students.iter().map(|s| s.profile.pace as f32).collect();
        let mut ticks = 0i64;
        let (h, m) = if ci == 0 { (9, 5) } else { (13, 10) };
        for d in &days {
            mem.run(&mut students, None, seed, class_id, &mut ticks, TICKS_PER_DAY, at(*d, h, m));
        }
        let handful: Vec<usize> = (0..SIM_PER_CLASS).filter(|i| i % 4 == ci).collect();
        let final_start = now - Duration::seconds(2 * FINAL_TICKS + 5);
        mem.run(&mut students, Some(&handful), seed, class_id, &mut ticks, FINAL_TICKS, final_start);
        for (s, pace) in students.iter().zip(initial) {
            sim_rows.push((s.user_id, class_id, profile_to_json(&s.profile).to_string(), pace));
        }
        sim_ticks.push((class_id, seed, ticks));
    }

    // The demo student: a few past sessions, two workspaces done, one Distributive problem open.
    if let Some(sid) = demo_student {
        let mut prng = ChaCha8Rng::seed_from_u64(777);
        let mut profile = Profile::random(&mut prng);
        profile.known = [0.95, 0.9, 0.75, 0.6, 0.8, 0.55, 0.8, 0.85];
        profile.pace = 1.0;
        profile.target = 8;
        let mut st = SimState { user_id: sid, profile, ws_pos: 1, solved_in_ws: [0; WORKSPACES], open: None, idle_until: 0 };
        let start = at(days.last().copied().unwrap_or_else(|| now.date_naive()), 15, 30);
        for t in 0..600i64 {
            let in_distributive = st.open.as_ref().is_some_and(|o| o.workspace_pos == 3 && o.line_no >= 2);
            if in_distributive {
                break;
            }
            let mut rng = tick_rng(777, 0, t + 1);
            let action = decide(&mut rng, &mut st, t + 1);
            if action == Action::Nothing {
                continue;
            }
            let outcome = mem.execute(&st, action, start + Duration::seconds(6 * t));
            apply(&mut st, outcome);
        }
    }

    write_history(&mut *conn, &mem).await?;

    let (su, sc, sh, sp): (Vec<i64>, Vec<i64>, Vec<String>, Vec<f32>) =
        sim_rows.into_iter().fold((vec![], vec![], vec![], vec![]), |mut acc, r| {
            acc.0.push(r.0);
            acc.1.push(r.1);
            acc.2.push(r.2);
            acc.3.push(r.3);
            acc
        });
    sqlx::query!(
        "INSERT INTO sim_students (user_id, class_id, hidden, pace)
         SELECT u, c, h::jsonb, p FROM UNNEST($1::int8[], $2::int8[], $3::text[], $4::float4[]) AS t (u, c, h, p)",
        &su,
        &sc,
        &sh,
        &sp
    )
    .execute(&mut *conn)
    .await?;
    let (tc, ts, tt): (Vec<i64>, Vec<i64>, Vec<i64>) = sim_ticks.into_iter().fold((vec![], vec![], vec![]), |mut acc, r| {
        acc.0.push(r.0);
        acc.1.push(r.1);
        acc.2.push(r.2);
        acc
    });
    sqlx::query!(
        "INSERT INTO class_simulators (class_id, seed, ticks) SELECT * FROM UNNEST($1::int8[], $2::int8[], $3::int8[])",
        &tc,
        &ts,
        &tt
    )
    .execute(&mut *conn)
    .await?;
    tracing::info!(problems = mem.problems.len(), events = mem.events.len(), "seeded demo classes and history");
    Ok(())
}

async fn write_history(conn: &mut PgConnection, mem: &Mem) -> AppResult<()> {
    // Problems with pre-allocated ids (events reference them; log order = id order).
    let n = i32::try_from(mem.problems.len()).map_err(AppError::internal)?;
    let pids: Vec<i64> = sqlx::query_scalar!(
        r#"SELECT nextval(pg_get_serial_sequence('problems', 'id')) AS "id!" FROM generate_series(1, $1::int4)"#,
        n
    )
    .fetch_all(&mut *conn)
    .await?;
    let ps = &mem.problems;
    let col = |f: &dyn Fn(&MemProblem) -> i64| ps.iter().map(f).collect::<Vec<i64>>();
    sqlx::query!(
        "INSERT INTO problems (id, user_id, workspace_id, template_id, seed, equation_text, equation_display,
             solution_num, solution_den, selection_reason, started_at, solved_at, current_line, next_line_no,
             steps_count, errors_count, bottom_out, last_event_at)
         OVERRIDING SYSTEM VALUE
         SELECT id, u, w, tp, sd, et, ed, sn, sdn, r, st, NULLIF(so, 'epoch'::timestamptz), cl, nl, sc, ec, bo, le
         FROM UNNEST($1::int8[], $2::int8[], $3::int8[], $4::int8[], $5::int8[], $6::text[], $7::text[],
             $8::int8[], $9::int8[], $10::text[], $11::timestamptz[], $12::timestamptz[], $13::text[], $14::int4[],
             $15::int4[], $16::int4[], $17::bool[], $18::timestamptz[])
             AS t (id, u, w, tp, sd, et, ed, sn, sdn, r, st, so, cl, nl, sc, ec, bo, le)",
        &pids,
        &col(&|p| p.user_id),
        &col(&|p| p.ws_id),
        &col(&|p| p.template_id),
        &col(&|p| p.seed),
        &ps.iter().map(|p| p.text.clone()).collect::<Vec<_>>(),
        &ps.iter().map(|p| p.display.clone()).collect::<Vec<_>>(),
        &col(&|p| p.solution.num()),
        &col(&|p| p.solution.den()),
        &ps.iter().map(|p| p.reason.clone()).collect::<Vec<_>>(),
        &ps.iter().map(|p| p.started_at).collect::<Vec<_>>(),
        &ps.iter().map(|p| p.solved_at.unwrap_or(DateTime::UNIX_EPOCH)).collect::<Vec<DateTime<Utc>>>(),
        &ps.iter().map(|p| p.current_line.clone()).collect::<Vec<_>>(),
        &ps.iter().map(|p| p.next_line_no).collect::<Vec<_>>(),
        &ps.iter().map(|p| p.steps).collect::<Vec<_>>(),
        &ps.iter().map(|p| p.errors).collect::<Vec<_>>(),
        &ps.iter().map(|p| p.bottom_out).collect::<Vec<_>>(),
        &ps.iter().map(|p| p.last_event_at).collect::<Vec<_>>(),
    )
    .execute(&mut *conn)
    .await?;

    // Events in chunks, ids pre-allocated in log order.
    for chunk in mem.events.chunks(5000) {
        let n = i32::try_from(chunk.len()).map_err(AppError::internal)?;
        let ids: Vec<i64> = sqlx::query_scalar!(
            r#"SELECT nextval(pg_get_serial_sequence('step_events', 'id')) AS "id!" FROM generate_series(1, $1::int4)"#,
            n
        )
        .fetch_all(&mut *conn)
        .await?;
        // Nullable columns travel as sentinels ('' / 0 / -1) and become NULL in SQL (NULLIF).
        let s = |f: &dyn Fn(&MemEvent) -> Option<String>| chunk.iter().map(|e| f(e).unwrap_or_default()).collect::<Vec<String>>();
        let i = |f: &dyn Fn(&MemEvent) -> Option<i64>| chunk.iter().map(|e| f(e).unwrap_or(0)).collect::<Vec<i64>>();
        sqlx::query!(
            "INSERT INTO step_events (id, problem_id, user_id, kind, line_no, input, display, verdict, step_kind, skill_id,
                 reason, message, explain, hint_level, hint_text, obs_skill_id, obs_correct, created_at)
             OVERRIDING SYSTEM VALUE
             SELECT id, pid, uid, kind, line_no, NULLIF(input, ''), NULLIF(display, ''), NULLIF(verdict, ''),
                    NULLIF(step_kind, ''), NULLIF(skill_id, 0), NULLIF(reason, ''), NULLIF(message, ''),
                    NULLIF(explain, '')::jsonb, NULLIF(hint_level, 0), NULLIF(hint_text, ''), NULLIF(obs_skill_id, 0),
                    CASE obs_correct WHEN 1 THEN true WHEN 0 THEN false END, created_at
             FROM UNNEST($1::int8[], $2::int8[], $3::int8[], $4::text[], $5::int4[], $6::text[], $7::text[], $8::text[],
                         $9::text[], $10::int8[], $11::text[], $12::text[], $13::text[], $14::int2[], $15::text[],
                         $16::int8[], $17::int2[], $18::timestamptz[])
                  AS t (id, pid, uid, kind, line_no, input, display, verdict, step_kind, skill_id, reason, message,
                        explain, hint_level, hint_text, obs_skill_id, obs_correct, created_at)",
            &ids,
            &chunk.iter().map(|e| pids.get(e.problem).copied().unwrap_or(0)).collect::<Vec<i64>>(),
            &chunk.iter().map(|e| e.user_id).collect::<Vec<i64>>(),
            &chunk.iter().map(|e| e.kind.to_string()).collect::<Vec<String>>(),
            &chunk.iter().map(|e| e.line_no).collect::<Vec<i32>>(),
            &s(&|e| e.input.clone()),
            &s(&|e| e.display.clone()),
            &s(&|e| e.verdict.map(str::to_string)),
            &s(&|e| e.step_kind.map(str::to_string)),
            &i(&|e| e.skill_id),
            &s(&|e| e.reason.map(str::to_string)),
            &s(&|e| e.message.clone()),
            &s(&|e| e.explain.clone()),
            &chunk.iter().map(|e| e.hint_level.unwrap_or(0)).collect::<Vec<i16>>(),
            &s(&|e| e.hint_text.clone()),
            &i(&|e| e.obs_skill_id),
            &chunk.iter().map(|e| e.obs_correct.map_or(-1, i16::from)).collect::<Vec<i16>>(),
            &chunk.iter().map(|e| e.created_at).collect::<Vec<DateTime<Utc>>>(),
        )
        .execute(&mut *conn)
        .await?;
    }

    // Mastery cache = fold of the same observations (sorted for determinism).
    let mut users: Vec<&i64> = mem.mastery.keys().collect();
    users.sort();
    let (mut mu, mut ms, mut mp, mut mn) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for u in users {
        if let Some((p, n)) = mem.mastery.get(u) {
            for s in SkillCode::ALL {
                if n[s.index()] > 0 {
                    mu.push(*u);
                    ms.push(s.id());
                    mp.push(p[s.index()]);
                    mn.push(n[s.index()]);
                }
            }
        }
    }
    catalog::upsert_many(&mut *conn, &mu, &ms, &mp, &mn).await
}
