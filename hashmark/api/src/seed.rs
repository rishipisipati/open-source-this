//! Demo seed (SEED_DEMO=true): the demo admin from env, then `seed_demo` for domain data.
//! Runs in one transaction under an advisory lock, so several API tasks starting together are safe.

use sqlx::{PgConnection, PgPool};

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::http::auth::hash_new_password;
use crate::domain::codewin::football_template;
use crate::domain::sim::{self, EventKind, ShotOutcome, Variant};
use crate::domain::{clips, windowing};
use crate::http::code_windows::create_doc;
use crate::model::{ButtonDoc, CodeWindow, Shape, ShapeColor, ShapeType, Telestration};
use crate::store::{code_windows, instances, matches, playlists, users};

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

/// Domain demo data: the football code window, two simulated matches coded from the simulator's
/// true events but deliberately imperfect (misses, offsets, false positives, missing labels), a
/// drill with no instances, and two playlists with telestration. Deterministic and idempotent
/// (sentinel: any code window exists). Batch writes use UNNEST.
async fn seed_demo(conn: &mut PgConnection, _cfg: &Config, admin_id: Option<i64>) -> AppResult<()> {
    let n: i64 = sqlx::query_scalar!(r#"SELECT COUNT(*) AS "n!" FROM code_windows"#).fetch_one(&mut *conn).await?;
    if n > 0 {
        return Ok(());
    }
    let window_id = create_doc(&mut *conn, &football_template("Football")).await?;
    let w = code_windows::get(&mut *conn, window_id).await?.ok_or_else(|| AppError::internal("seed window missing"))?;
    let demo = [
        ("Spring Cup", "Harbor FC", "2026-04-12", Variant::Match, 20_260_412_u32, 10_u64),
        ("League R7", "Northside", "2026-04-19", Variant::Match, 20_260_419, 14),
        ("Finishing drill", "", "2026-04-21", Variant::Drill, 20_260_421, 0),
    ];
    let mut match_ids = Vec::new();
    for (name, opp, date, variant, seed, _) in demo {
        let played_on = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(AppError::internal)?;
        let id = matches::insert(
            &mut *conn,
            &matches::NewMatch {
                name,
                opponent: opp,
                played_on: Some(played_on),
                kind: "sim",
                sim_variant: Some(if variant == Variant::Match { "match" } else { "drill" }),
                seed: Some(i64::from(seed)),
                code_window_id: Some(window_id),
                duration_ms: Some(sim::duration_ms(seed, variant)),
                created_by: admin_id,
            },
        )
        .await?;
        match_ids.push(id);
    }
    for ((_, _, _, variant, seed, miss_pct), &mid) in demo.iter().zip(&match_ids).take(2) {
        let rows = coded_rows(&w, mid, &sim::generate(*seed, *variant), *seed, *miss_pct);
        insert_rows(&mut *conn, &rows).await?;
    }
    seed_playlists(&mut *conn, &match_ids, admin_id).await?;
    tracing::info!("seeded demo data");
    Ok(())
}

/// One instance to seed, with labels (label id, group id).
struct SeedRow {
    match_id: i64,
    button_id: i64,
    toggle: bool,
    group: Option<String>,
    t_ms: i64,
    start_ms: i64,
    end_ms: i64,
    labels: Vec<(i64, i64)>,
}

fn coded_rows(w: &CodeWindow, match_id: i64, script: &sim::Script, seed: u32, miss_pct: u64) -> Vec<SeedRow> {
    let mut rng = sim::SplitMix64::new(u64::from(seed) ^ 0xC0DE);
    let duration = script.duration_ms;
    let by_event = |ev: &str| w.buttons.iter().find(|b| b.sim_event.as_deref() == Some(ev));
    let label = |name: &str| -> Option<(i64, i64)> {
        w.label_groups.iter().find_map(|g| g.labels.iter().find(|l| l.name == name).and_then(|l| Some((l.id?, g.id?))))
    };
    let mut out = Vec::new();
    let mut push = |b: &ButtonDoc, t: i64, labels: Vec<(i64, i64)>| {
        let n = windowing::press_window(t, i64::from(b.lead_ms), i64::from(b.lag_ms), Some(duration));
        if let (Some(id), Some(end)) = (b.id, n.end_ms) {
            out.push(SeedRow { match_id, button_id: id, toggle: false, group: None, t_ms: t, start_ms: n.start_ms, end_ms: end, labels });
        }
    };
    for e in &script.events {
        if rng.below(100) < miss_pct {
            continue; // missed
        }
        let Some(b) = by_event(e.kind.as_str()) else { continue };
        // Mostly a little early or late; a few clearly late presses (outside the 1.5 s tolerance).
        let offset = if rng.below(100) < 4 { rng.range(2_000, 3_500) } else { rng.range(-1_100, 800) };
        let t = (e.t_ms + offset).clamp(0, duration - 1);
        let mut labels = Vec::new();
        let channel = if e.y_cm < sim::PITCH_H / 3 { "Left" } else if e.y_cm < 2 * sim::PITCH_H / 3 { "Centre" } else { "Right" };
        let skip_labels = rng.below(100) < 12;
        match e.kind {
            EventKind::Shot if !skip_labels => {
                labels.extend(label(channel));
                let outcome = match e.outcome {
                    Some(ShotOutcome::Goal | ShotOutcome::Saved) => "On target",
                    Some(ShotOutcome::Blocked) => "Blocked",
                    _ => "Off target",
                };
                labels.extend(label(outcome));
                if e.side == 0 && e.entity >= 0 {
                    labels.extend(label(&format!("#{}", e.entity % 11 + 1)));
                }
            }
            EventKind::Cross | EventKind::Corner if !skip_labels => {
                labels.extend(label(if e.y_cm < sim::PITCH_H / 2 { "Left" } else { "Right" }));
            }
            _ => {}
        }
        push(b, t, labels);
    }
    // False positives: presses with no true event behind them.
    for _ in 0..rng.range(8, 13) {
        let ev = ["shot", "tackle", "foul", "cross", "throw_in"][rng.below(5) as usize];
        if let Some(b) = by_event(ev) {
            let t = rng.range(30_000, duration - 30_000);
            push(b, t, Vec::new());
        }
    }
    // Possession toggles from long spells (non-overlapping by construction).
    let toggles: Vec<&ButtonDoc> = w.buttons.iter().filter(|b| b.exclusive_group.as_deref() == Some("possession")).collect();
    if let [home, away] = toggles[..] {
        for (team, a, b) in sim::possession_spells(script, 35_000) {
            let btn = if team == 0 { home } else { away };
            if let Some(id) = btn.id {
                out.push(SeedRow { match_id, button_id: id, toggle: true, group: Some("possession".into()), t_ms: a, start_ms: a, end_ms: b, labels: Vec::new() });
            }
        }
    }
    out.sort_by_key(|r| (r.start_ms, r.button_id));
    out
}

async fn insert_rows(conn: &mut PgConnection, rows: &[SeedRow]) -> AppResult<()> {
    // Allocate ids first so labels can reference them in the same bulk insert.
    let ids: Vec<i64> = sqlx::query_scalar!(
        r#"SELECT nextval(pg_get_serial_sequence('instances', 'id')) AS "id!" FROM generate_series(1, $1::int4)"#,
        rows.len() as i32
    )
    .fetch_all(&mut *conn)
    .await?;
    let col = |f: fn(&SeedRow) -> i64| -> Vec<i64> { rows.iter().map(f).collect() };
    let toggles: Vec<bool> = rows.iter().map(|r| r.toggle).collect();
    let groups: Vec<Option<String>> = rows.iter().map(|r| r.group.clone()).collect();
    sqlx::query!(
        r#"INSERT INTO instances (id, match_id, button_id, toggle, exclusive_group, t_ms, start_ms, end_ms)
           OVERRIDING SYSTEM VALUE
           SELECT * FROM UNNEST($1::int8[], $2::int8[], $3::int8[], $4::bool[], $5::text[], $6::int8[], $7::int8[], $8::int8[])"#,
        &ids,
        &col(|r| r.match_id),
        &col(|r| r.button_id),
        &toggles,
        &groups as &[Option<String>],
        &col(|r| r.t_ms),
        &col(|r| r.start_ms),
        &col(|r| r.end_ms)
    )
    .execute(&mut *conn)
    .await?;
    let (mut iid, mut lid, mut gid) = (Vec::new(), Vec::new(), Vec::new());
    for (r, id) in rows.iter().zip(&ids) {
        for (l, g) in &r.labels {
            iid.push(*id);
            lid.push(*l);
            gid.push(*g);
        }
    }
    sqlx::query!(
        "INSERT INTO instance_labels (instance_id, label_id, label_group_id) SELECT * FROM UNNEST($1::int8[], $2::int8[], $3::int8[])",
        &iid,
        &lid,
        &gid
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn shape(type_: ShapeType, color: ShapeColor, points: &[i64], text: Option<&str>) -> Shape {
    Shape { type_, color, width: 4, points: points.to_vec(), text: text.map(str::to_string) }
}

async fn seed_playlists(conn: &mut PgConnection, match_ids: &[i64], admin_id: Option<i64>) -> AppResult<()> {
    let pick = |rows: Vec<crate::model::Instance>, want: &dyn Fn(&crate::model::Instance) -> bool| -> Vec<crate::model::Instance> {
        rows.into_iter().filter(|i| want(i)).take(6).collect()
    };
    let (Some(&m1), Some(&m2)) = (match_ids.first(), match_ids.get(1)) else { return Ok(()) };
    let r1 = instances::rows(&mut *conn, m1, None, None, None).await?;
    let all1 = instances::with_labels(&mut *conn, r1).await?;
    let shots = pick(all1, &|i| i.code_name == "Shot" && i.labels.iter().any(|l| l.name == "On target"));
    let r2 = instances::rows(&mut *conn, m2, None, None, None).await?;
    let all2 = instances::with_labels(&mut *conn, r2).await?;
    let sets = pick(all2, &|i| i.code_name == "Corner" || i.code_name == "Free kick");
    let lists = [
        (
            "Shots on target",
            shots,
            vec![
                vec![shape(ShapeType::Arrow, ShapeColor::Playhead, &[420, 300, 610, 220], None), shape(ShapeType::Circle, ShapeColor::Code4, &[600, 180, 680, 260], None)],
                vec![shape(ShapeType::Line, ShapeColor::White, &[300, 120, 300, 480], None), shape(ShapeType::Text, ShapeColor::White, &[310, 110], Some("Hold the line"))],
            ],
        ),
        (
            "Set pieces",
            sets,
            vec![vec![
                shape(ShapeType::Pen, ShapeColor::Code3, &[880, 60, 820, 140, 760, 230, 720, 280], None),
                shape(ShapeType::Text, ShapeColor::Code3, &[700, 300], Some("Near post run")),
            ]],
        ),
    ];
    for (name, clips_src, drawings) in lists {
        let pid = playlists::insert(&mut *conn, name, admin_id).await?;
        let mut items = playlists::NewItems::default();
        for (i, inst) in clips_src.iter().enumerate() {
            let Some(end) = inst.end_ms else { continue };
            let names: Vec<String> = inst.labels.iter().map(|l| l.name.clone()).collect();
            let tele = match drawings.get(i) {
                Some(shapes) => {
                    let t = Telestration { at_ms: (inst.start_ms + end) / 2, show_ms: 3_000, shapes: shapes.clone() };
                    Some(serde_json::to_value(&t).map_err(AppError::internal)?)
                }
                None => None,
            };
            items.instance_id.push(inst.id);
            items.match_id.push(inst.match_id);
            items.title.push(clips::default_title(&inst.code_name, &names));
            items.start_ms.push(inst.start_ms);
            items.end_ms.push(end);
            items.telestration.push(tele);
        }
        playlists::insert_items(&mut *conn, pid, 0, &items).await?;
    }
    Ok(())
}
