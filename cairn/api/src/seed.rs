//! Demo data (CAIRN_SEED=1), idempotent. Students are simulated with the same engine and
//! simulator as the API (ADR §7); their sessions are written as `live` stand-ins.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::auth;
use crate::engine::cat::{self, PoolItem};
use crate::engine::items::{self, GeneratedItem, TEMPLATES};
use crate::engine::norms::{self, Cuts};
use crate::engine::sim::{self, EngineConfig};
use crate::engine::{scale, Tier};
use crate::error::{ApiError, ApiResult};

pub const DEMO_PASSWORD: &str = "cairn-demo-2026";
pub const TEACHER_EMAIL: &str = "teacher@cairn.test";
pub const ADMIN_EMAIL: &str = "admin@cairn.test";
pub const SEED: u64 = 42;

const FIRST: [&str; 72] = [
    "Maya", "Liam", "Sofia", "Noah", "Aaliyah", "Mateo", "Emma", "Elijah", "Zara", "Kai", "Amara", "Diego", "Hana", "Omar",
    "Isla", "Theo", "Priya", "Lucas", "Nia", "Ethan", "Leilani", "Jamal", "Chloe", "Arjun", "Mei", "Santiago", "Ava",
    "Malik", "Yara", "Owen", "Imani", "Felix", "Rosa", "Kenji", "Layla", "Gabriel", "Ana", "Darius", "Freya", "Tariq",
    "Lucia", "Henry", "Aisha", "Mason", "Elena", "Jonah", "Keira", "Rafael", "Ivy", "Samir", "Grace", "Andre", "Lina",
    "Caleb", "Nora", "Hugo", "Sienna", "Xavier", "Ruby", "Tomas", "Zoe", "Ibrahim", "Clara", "Miles", "Asha", "Leo",
    "Fatima", "Jasper", "Camila", "Eli", "Naomi", "Wyatt",
];
const LAST: [&str; 64] = [
    "Okafor", "Nguyen", "Garcia", "Johnson", "Patel", "Kim", "Martinez", "Brown", "Haddad", "Silva", "Williams", "Chen",
    "Rodriguez", "Davis", "Hernandez", "Ali", "Lopez", "Wilson", "Tanaka", "Anderson", "Mensah", "Thomas", "Reyes",
    "Moore", "Jackson", "Singh", "Martin", "Lee", "Perez", "Thompson", "White", "Harris", "Sanchez", "Clark", "Ramirez",
    "Lewis", "Robinson", "Walker", "Young", "Allen", "King", "Wright", "Scott", "Torres", "Hill", "Flores", "Green",
    "Adams", "Nelson", "Baker", "Hall", "Rivera", "Campbell", "Mitchell", "Carter", "Roberts", "Gomez", "Phillips",
    "Evans", "Turner", "Diaz", "Parker", "Cruz", "Edwards",
];
const INTERVENTIONS: [&str; 5] = ["Number Talks", "Math Recovery", "Fraction Foundations", "Fluency Builders", "Small-group Tier 2"];

fn normal(rng: &mut ChaCha8Rng) -> f64 {
    let u1: f64 = rng.gen_range(1e-12..1.0);
    let u2: f64 = rng.gen();
    (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
}

fn uuid(rng: &mut ChaCha8Rng) -> Uuid {
    let mut b = [0u8; 16];
    rng.fill(&mut b);
    uuid::Builder::from_random_bytes(b).into_uuid()
}

fn at(d: NaiveDate, minutes: i64) -> DateTime<Utc> {
    let base = d.and_hms_opt(15, 0, 0).unwrap_or_default();
    Utc.from_utc_datetime(&base) + Duration::minutes(minutes)
}

#[derive(Default)]
struct Rows {
    // sessions
    s_id: Vec<Uuid>,
    s_student: Vec<Uuid>,
    s_kind: Vec<String>,
    s_window: Vec<Option<Uuid>>,
    s_grade: Vec<i16>,
    s_prior_mean: Vec<f64>,
    s_prior_source: Vec<String>,
    s_start: Vec<f64>,
    s_min: Vec<i16>,
    s_max: Vec<i16>,
    s_seed: Vec<i64>,
    s_next: Vec<i16>,
    s_stop: Vec<String>,
    s_theta: Vec<f64>,
    s_se: Vec<f64>,
    s_cs: Vec<i32>,
    s_cs_se: Vec<i32>,
    s_by: Vec<Uuid>,
    s_created: Vec<DateTime<Utc>>,
    s_completed: Vec<DateTime<Utc>>,
    s_on: Vec<NaiveDate>,
    // responses
    r_session: Vec<Uuid>,
    r_seq: Vec<i16>,
    r_item: Vec<Uuid>,
    r_choice: Vec<i16>,
    r_correct: Vec<bool>,
    r_tb: Vec<f64>,
    r_sb: Vec<f64>,
    r_info: Vec<f64>,
    r_ta: Vec<f64>,
    r_sa: Vec<f64>,
    r_reason: Vec<Value>,
    r_at: Vec<DateTime<Utc>>,
}

struct Student {
    id: Uuid,
    grade: i16,
    teacher: Uuid,
    theta_fall: f64,
    growth: f64,
    seen: Vec<(Uuid, NaiveDate)>,
    last_screen_theta: Option<f64>,
    last_theta: Option<(f64, NaiveDate)>,
}

struct Ctx<'a> {
    bank: &'a [GeneratedItem],
    keys: HashMap<Uuid, i16>,
}

struct Done {
    id: Uuid,
    cs: i32,
    date: NaiveDate,
}

#[allow(clippy::too_many_arguments)]
fn run_test(
    rng: &mut ChaCha8Rng,
    ctx: &Ctx,
    rows: &mut Rows,
    st: &mut Student,
    kind: crate::engine::TestKind,
    window: Option<Uuid>,
    date: NaiveDate,
    true_theta: f64,
) -> Option<Done> {
    let gm = cat::grade_mean(st.grade);
    let (prior_mean, source) = match kind {
        crate::engine::TestKind::Screening => (gm, "grade_mean"),
        crate::engine::TestKind::Probe => match st.last_screen_theta {
            Some(t) => (t, "last_screening"),
            None => (gm, "grade_mean"),
        },
    };
    let start = match st.last_theta {
        Some((t, d)) if (date - d).num_days() <= 365 => t,
        _ => prior_mean,
    };
    let recent: HashSet<Uuid> = st.seen.iter().filter(|(_, d)| (date - *d).num_days() < 90).map(|x| x.0).collect();
    let pool: Vec<PoolItem> = ctx
        .bank
        .iter()
        .filter(|i| i.grade_min <= st.grade + 1 && i.grade_max >= st.grade - 2)
        .map(|i| PoolItem { id: i.id, code: i.code_hint.clone(), domain: i.domain, b: i.b, seen_recently: recent.contains(&i.id) })
        .collect();
    let (min_items, max_items) = cat::limits(kind);
    let cfg = EngineConfig {
        prior_mean,
        prior_sd: 1.0,
        start_theta: start,
        se_target: cat::se_target(kind),
        min_items,
        max_items,
        selection_seed: (rng.gen::<u64>() >> 1) as i64,
    };
    let sim_seed = (rng.gen::<u64>() >> 1) as i64;
    let key = |id: &Uuid| ctx.keys.get(id).copied().unwrap_or(0);
    let res = sim::run(&cfg, &pool, &key, true_theta, sim_seed)?;
    let id = uuid(rng);
    let created = at(date, rng.gen_range(0..300));
    let n = res.steps.len() as i64;
    let completed = created + Duration::seconds(40 * n + 20);
    rows.s_id.push(id);
    rows.s_student.push(st.id);
    rows.s_kind.push(kind.as_str().into());
    rows.s_window.push(window);
    rows.s_grade.push(st.grade);
    rows.s_prior_mean.push(prior_mean);
    rows.s_prior_source.push(source.into());
    rows.s_start.push(start);
    rows.s_min.push(min_items);
    rows.s_max.push(max_items);
    rows.s_seed.push(cfg.selection_seed);
    rows.s_next.push(n as i16 + 1);
    rows.s_stop.push(res.stop.as_str().into());
    rows.s_theta.push(res.theta);
    rows.s_se.push(res.se);
    rows.s_cs.push(scale::cs(res.theta));
    rows.s_cs_se.push(scale::cs_se(res.se));
    rows.s_by.push(st.teacher);
    rows.s_created.push(created);
    rows.s_completed.push(completed);
    rows.s_on.push(date);
    for step in &res.steps {
        rows.r_session.push(id);
        rows.r_seq.push(step.seq);
        rows.r_item.push(step.selection.item_id);
        rows.r_choice.push(step.choice_index);
        rows.r_correct.push(step.correct);
        rows.r_tb.push(step.selection.theta_before);
        rows.r_sb.push(step.selection.se_before);
        rows.r_info.push(step.selection.info);
        rows.r_ta.push(step.theta_after);
        rows.r_sa.push(step.se_after);
        rows.r_reason.push(serde_json::to_value(&step.selection).unwrap_or(Value::Null));
        rows.r_at.push(created + Duration::seconds(40 * step.seq as i64));
        st.seen.push((step.selection.item_id, date));
    }
    if kind == crate::engine::TestKind::Screening {
        st.last_screen_theta = Some(res.theta);
    }
    st.last_theta = Some((res.theta, date));
    Some(Done { id, cs: scale::cs(res.theta), date })
}

/// Seed the demo district. Returns false if it was already seeded.
pub async fn run(pool: &PgPool) -> ApiResult<bool> {
    let started = std::time::Instant::now();
    let exists = sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM users WHERE email = ($1::text)::citext) AS "e!""#, ADMIN_EMAIL)
        .fetch_one(pool)
        .await?;
    if exists {
        tracing::info!("seed: already present, skipping");
        return Ok(false);
    }
    let h1 = tokio::task::spawn_blocking(|| auth::hash_password(DEMO_PASSWORD));
    let h2 = tokio::task::spawn_blocking(|| auth::hash_password(DEMO_PASSWORD));
    let teacher_hash = h1.await.map_err(|e| ApiError::Internal(e.to_string()))??;
    let admin_hash = h2.await.map_err(|e| ApiError::Internal(e.to_string()))??;

    let today = crate::db::today(pool).await?;
    let mut rng = ChaCha8Rng::seed_from_u64(SEED);
    let mut tx = pool.begin().await?;

    sqlx::query!("UPDATE settings SET district_name = 'Cedar Valley Unified' WHERE id = 1").execute(&mut *tx).await?;
    let teacher = sqlx::query_scalar!(
        "INSERT INTO users (email, name, role, password_hash) VALUES (($1::text)::citext, 'Dana Reyes', 'teacher', $2) RETURNING id",
        TEACHER_EMAIL,
        teacher_hash
    )
    .fetch_one(&mut *tx)
    .await?;
    let admin = sqlx::query_scalar!(
        "INSERT INTO users (email, name, role, password_hash) VALUES (($1::text)::citext, 'Sam Whitfield', 'admin', $2) RETURNING id",
        ADMIN_EMAIL,
        admin_hash
    )
    .fetch_one(&mut *tx)
    .await?;

    // Windows relative to today: fall and winter done, spring open now.
    sqlx::query!("DELETE FROM windows WHERE NOT EXISTS (SELECT 1 FROM test_sessions t WHERE t.window_id = windows.id)")
        .execute(&mut *tx)
        .await?;
    let d = |n: i64| today + Duration::days(n);
    let (fall0, fall1, win0, win1, spr0, spr1) = (d(-210), d(-192), d(-112), d(-94), d(-6), d(12));
    let fy = chrono::Datelike::year(&fall0);
    let year = format!("{}-{:02}", fy, (fy + 1) % 100);
    let wins = sqlx::query!(
        r#"INSERT INTO windows (school_year, season, name, start_date, end_date) VALUES
           ($1, 'fall', 'Fall', $2, $3), ($1, 'winter', 'Winter', $4, $5), ($1, 'spring', 'Spring', $6, $7)
           RETURNING id, season"#,
        year,
        fall0,
        fall1,
        win0,
        win1,
        spr0,
        spr1
    )
    .fetch_all(&mut *tx)
    .await?;
    let wid = |s: &str| wins.iter().find(|w| w.season == s).map(|w| w.id).ok_or_else(|| ApiError::Internal("window".into()));
    let (w_fall, w_winter, w_spring) = (wid("fall")?, wid("winter")?, wid("spring")?);

    // Schools and classes.
    let juniper = sqlx::query_scalar!("INSERT INTO schools (name) VALUES ('Juniper Elementary') RETURNING id").fetch_one(&mut *tx).await?;
    let alder = sqlx::query_scalar!("INSERT INTO schools (name) VALUES ('Alder Creek Elementary') RETURNING id").fetch_one(&mut *tx).await?;
    let class_specs: [(Uuid, &str, i16, Option<Uuid>, usize); 6] = [
        (juniper, "Room 102", 2, Some(teacher), 24),
        (juniper, "Room 204", 3, Some(teacher), 23),
        (juniper, "Room 306", 4, Some(teacher), 23),
        (alder, "Room 7", 3, None, 23),
        (alder, "Room 12", 4, None, 23),
        (alder, "Room 15", 5, None, 24),
    ];
    let c_school: Vec<Uuid> = class_specs.iter().map(|c| c.0).collect();
    let c_name: Vec<String> = class_specs.iter().map(|c| c.1.to_string()).collect();
    let c_grade: Vec<i16> = class_specs.iter().map(|c| c.2).collect();
    let c_teacher: Vec<Option<Uuid>> = class_specs.iter().map(|c| c.3).collect();
    let class_ids = sqlx::query_scalar!(
        r#"INSERT INTO classes (school_id, name, grade, teacher_id)
           SELECT * FROM UNNEST($1::uuid[], $2::text[], $3::int2[], $4::uuid[]) RETURNING id"#,
        &c_school,
        &c_name,
        &c_grade,
        &c_teacher as &[Option<Uuid>]
    )
    .fetch_all(&mut *tx)
    .await?;

    // Item bank.
    let bank = items::generate_bank(&mut rng, 800);
    for t in TEMPLATES.iter() {
        let mine: Vec<&GeneratedItem> = bank.iter().filter(|i| i.template_id == t.id).collect();
        if mine.is_empty() {
            continue;
        }
        let drafts: Vec<items::Draft> = mine.iter().map(|i| i.draft.clone()).collect();
        let ids: Vec<Uuid> = mine.iter().map(|i| i.id).collect();
        let codes: Vec<String> = mine.iter().map(|i| i.code_hint.clone()).collect();
        crate::routes::items::insert_drafts(&mut tx, t, &drafts, Some(&ids), Some(&codes)).await?;
    }
    sqlx::query!("SELECT setval('item_code_seq', $1)", bank.len() as i64).fetch_one(&mut *tx).await?;
    let ctx = Ctx { bank: &bank, keys: bank.iter().map(|i| (i.id, i.answer_index)).collect() };

    // Students.
    let mut used = HashSet::new();
    let mut students: Vec<Student> = Vec::new();
    let (mut st_id, mut st_class, mut st_first, mut st_last, mut st_grade, mut st_local) =
        (vec![], vec![], vec![], vec![], vec![], vec![]);
    for (ci, spec) in class_specs.iter().enumerate() {
        for _ in 0..spec.4 {
            let (f, l) = loop {
                let f = FIRST[rng.gen_range(0..FIRST.len())];
                let l = LAST[rng.gen_range(0..LAST.len())];
                if used.insert((f, l)) {
                    break (f, l);
                }
            };
            let id = uuid(&mut rng);
            let g = spec.2;
            let theta_fall = cat::grade_mean(g) - 0.3 + 0.95 * normal(&mut rng);
            let growth = 0.22 + 0.1 * normal(&mut rng);
            students.push(Student {
                id,
                grade: g,
                teacher: spec.3.unwrap_or(admin),
                theta_fall,
                growth,
                seen: vec![],
                last_screen_theta: None,
                last_theta: None,
            });
            st_id.push(id);
            st_class.push(class_ids[ci]);
            st_first.push(f.to_string());
            st_last.push(l.to_string());
            st_grade.push(g);
            st_local.push(format!("CV{:06}", 100_000 + st_id.len()));
        }
    }
    sqlx::query!(
        r#"INSERT INTO students (id, class_id, first_name, last_name, grade, local_id)
           SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::text[], $4::text[], $5::int2[], $6::text[])"#,
        &st_id,
        &st_class,
        &st_first,
        &st_last,
        &st_grade,
        &st_local
    )
    .execute(&mut *tx)
    .await?;

    // Fall and winter screenings.
    let mut rows = Rows::default();
    let mut winter: HashMap<Uuid, Done> = HashMap::new();
    for st in students.iter_mut() {
        let fd = fall0 + Duration::days(rng.gen_range(0..14));
        let tf = st.theta_fall;
        run_test(&mut rng, &ctx, &mut rows, st, crate::engine::TestKind::Screening, Some(w_fall), fd, tf);
        let wd = win0 + Duration::days(rng.gen_range(0..14));
        let tw = st.theta_fall + st.growth;
        if let Some(done) = run_test(&mut rng, &ctx, &mut rows, st, crate::engine::TestKind::Screening, Some(w_winter), wd, tw) {
            winter.insert(st.id, done);
        }
    }

    // Winter tiers (default cuts) pick the progress-monitoring group.
    let mut pm: Vec<usize> = Vec::new();
    for g in 2..=5i16 {
        let idx: Vec<usize> = (0..students.len()).filter(|&i| students[i].grade == g && winter.contains_key(&students[i].id)).collect();
        let scores: Vec<i32> = idx.iter().filter_map(|&i| winter.get(&students[i].id).map(|d| d.cs)).collect();
        for (k, (b, e, n)) in norms::rank_group(&scores).into_iter().enumerate() {
            let pr = norms::percentile(b, e, n);
            if matches!(norms::tier(pr, &Cuts::DEFAULT), Tier::Support | Tier::Intensive) {
                pm.push(idx[k]);
            }
        }
    }

    // Goals, interventions, weekly probes; then spring screenings for ~45% of students.
    let (mut g_student, mut g_base, mut g_cs, mut g_date, mut g_target, mut g_end, mut g_by) =
        (vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
    let (mut i_student, mut i_name, mut i_start, mut i_end, mut i_by) = (vec![], vec![], vec![], vec![], vec![]);
    let pm_set: HashSet<usize> = pm.iter().copied().collect();
    for (n, &si) in pm.iter().enumerate() {
        let Some(base) = winter.get(&students[si].id) else { continue };
        let (base_id, base_cs, base_date) = (base.id, base.cs, base.date);
        // Response profile, θ per week: strong, on aim, flat, slow.
        let slope = [0.09, 0.04, 0.0, 0.02][n % 4];
        let st = &mut students[si];
        let has_goal = n % 7 != 6;
        let late_start = n % 7 == 5;
        let teacher_of = st.teacher;
        if has_goal {
            let weeks = 18;
            g_student.push(st.id);
            g_base.push(base_id);
            g_cs.push(base_cs);
            g_date.push(base_date);
            g_target.push((base_cs + 45).min(900));
            g_end.push(base_date + Duration::weeks(weeks));
            g_by.push(teacher_of);
        }
        let iv_start = base_date + Duration::days(3);
        i_student.push(st.id);
        i_name.push(INTERVENTIONS[n % INTERVENTIONS.len()].to_string());
        i_start.push(iv_start);
        // A few earlier phases ended, then a second one started.
        if n % 5 == 4 {
            let switch = base_date + Duration::weeks(7);
            i_end.push(Some(switch));
            i_by.push(teacher_of);
            i_student.push(st.id);
            i_name.push(INTERVENTIONS[(n + 1) % INTERVENTIONS.len()].to_string());
            i_start.push(switch + Duration::days(1));
        }
        i_end.push(None);
        i_by.push(teacher_of);
        let first_probe = if late_start { today - Duration::days(16) } else { base_date + Duration::days(7) };
        let mut pd = first_probe;
        let true_base = st.theta_fall + st.growth;
        let mut spring_done = false;
        while pd < today {
            if !spring_done && pd >= spr0 && n % 2 == 0 {
                let t = true_base + slope * ((pd - base_date).num_days() as f64 / 7.0);
                run_test(&mut rng, &ctx, &mut rows, st, crate::engine::TestKind::Screening, Some(w_spring), pd, t);
                spring_done = true;
            }
            let weeks = (pd - base_date).num_days() as f64 / 7.0;
            let t = true_base + slope * weeks;
            run_test(&mut rng, &ctx, &mut rows, st, crate::engine::TestKind::Probe, None, pd, t);
            pd += Duration::days(7);
        }
    }
    let mut order: Vec<usize> = (0..students.len()).filter(|i| !pm_set.contains(i)).collect();
    order.shuffle(&mut rng);
    let spring_n = order.len() * 45 / 100;
    for &si in order.iter().take(spring_n) {
        let st = &mut students[si];
        let sd = spr0 + Duration::days(rng.gen_range(0..((today - spr0).num_days().max(1))));
        let t = st.theta_fall + st.growth * 1.9 + 0.08 * normal(&mut rng);
        run_test(&mut rng, &ctx, &mut rows, st, crate::engine::TestKind::Screening, Some(w_spring), sd, t);
    }

    // Bulk writes.
    sqlx::query!(
        r#"INSERT INTO test_sessions (id, student_id, kind, window_id, grade, status, answer_mode, prior_mean, prior_sd,
               prior_source, start_theta, se_target, min_items, max_items, selection_seed, next_seq, stop_reason, theta, se,
               cs, cs_se, created_by, created_at, last_activity_at, completed_at, completed_on)
           SELECT u.id, u.student_id, u.kind, u.window_id, u.grade, 'completed', 'live', u.prior_mean, 1.0, u.prior_source,
                  u.start_theta, 0.30, u.min_items, u.max_items, u.seed, u.next_seq, u.stop, u.theta, u.se, u.cs, u.cs_se,
                  u.created_by, u.created_at, u.completed_at, u.completed_at, u.completed_on
           FROM UNNEST($1::uuid[], $2::uuid[], $3::text[], $4::uuid[], $5::int2[], $6::float8[], $7::text[], $8::float8[],
                       $9::int2[], $10::int2[], $11::int8[], $12::int2[], $13::text[], $14::float8[], $15::float8[],
                       $16::int4[], $17::int4[], $18::uuid[], $19::timestamptz[], $20::timestamptz[], $21::date[])
                AS u(id, student_id, kind, window_id, grade, prior_mean, prior_source, start_theta, min_items, max_items,
                     seed, next_seq, stop, theta, se, cs, cs_se, created_by, created_at, completed_at, completed_on)"#,
        &rows.s_id,
        &rows.s_student,
        &rows.s_kind,
        &rows.s_window as &[Option<Uuid>],
        &rows.s_grade,
        &rows.s_prior_mean,
        &rows.s_prior_source,
        &rows.s_start,
        &rows.s_min,
        &rows.s_max,
        &rows.s_seed,
        &rows.s_next,
        &rows.s_stop,
        &rows.s_theta,
        &rows.s_se,
        &rows.s_cs,
        &rows.s_cs_se,
        &rows.s_by,
        &rows.s_created,
        &rows.s_completed,
        &rows.s_on
    )
    .execute(&mut *tx)
    .await?;
    const CHUNK: usize = 5000;
    let total = rows.r_session.len();
    let mut start = 0;
    while start < total {
        let end = (start + CHUNK).min(total);
        let r = start..end;
        sqlx::query!(
            r#"INSERT INTO responses (session_id, seq, item_id, choice_index, correct, theta_before, se_before, info,
                   theta_after, se_after, reason, answered_at)
               SELECT * FROM UNNEST($1::uuid[], $2::int2[], $3::uuid[], $4::int2[], $5::bool[], $6::float8[], $7::float8[],
                                    $8::float8[], $9::float8[], $10::float8[], $11::jsonb[], $12::timestamptz[])"#,
            &rows.r_session[r.clone()],
            &rows.r_seq[r.clone()],
            &rows.r_item[r.clone()],
            &rows.r_choice[r.clone()],
            &rows.r_correct[r.clone()],
            &rows.r_tb[r.clone()],
            &rows.r_sb[r.clone()],
            &rows.r_info[r.clone()],
            &rows.r_ta[r.clone()],
            &rows.r_sa[r.clone()],
            &rows.r_reason[r.clone()],
            &rows.r_at[r]
        )
        .execute(&mut *tx)
        .await?;
        start = end;
    }
    sqlx::query!(
        r#"INSERT INTO goals (student_id, baseline_session_id, baseline_cs, baseline_date, target_cs, end_date, created_by, created_at)
           SELECT u.s, u.b, u.cs, u.d, u.t, u.e, u.by, u.d + time '16:00'
           FROM UNNEST($1::uuid[], $2::uuid[], $3::int4[], $4::date[], $5::int4[], $6::date[], $7::uuid[]) AS u(s, b, cs, d, t, e, by)"#,
        &g_student,
        &g_base,
        &g_cs,
        &g_date,
        &g_target,
        &g_end,
        &g_by
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"INSERT INTO interventions (student_id, name, start_date, end_date, created_by)
           SELECT * FROM UNNEST($1::uuid[], $2::text[], $3::date[], $4::date[], $5::uuid[])"#,
        &i_student,
        &i_name,
        &i_start,
        &i_end as &[Option<NaiveDate>],
        &i_by
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!(
        students = students.len(),
        items = bank.len(),
        sessions = rows.s_id.len(),
        responses = total,
        progress_monitored = pm.len(),
        ms = started.elapsed().as_millis() as u64,
        "seed: done"
    );
    Ok(true)
}
