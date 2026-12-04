//! Startup bootstrap and the idempotent demo seed (SEED_DEMO=true).

use std::collections::{HashMap, HashSet};

use chrono::{Duration, Utc};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::engine::simulate::{item_targets, seeded_weights, simulate, SimItem};
use crate::engine::OptionLabel;
use crate::error::{AppError, ApiResult};
use crate::http::sittings::store_simulation;
use crate::http::AppState;
use crate::security::{access_code, hash_password};
use crate::seed_content::{fill, CANDIDATES, DOMAINS, REVIEW_COMMENTS, TEMPLATES};
use crate::store;

/// Fixed demo access codes (documented in .env.example).
pub const DEMO_CODE: &str = "PLX-DEMO-0001";
pub const DEMO_CODE_EXTENDED: &str = "PLX-DEMO-0002";

/// Run at start-up after migrations.
pub async fn bootstrap(st: &AppState) -> ApiResult<()> {
    if st.cfg.seed_demo {
        seed_demo(st).await?;
    } else {
        sqlx::query!("INSERT INTO program (id, name) VALUES (1, $1) ON CONFLICT (id) DO NOTHING", st.cfg.program_name)
            .execute(&st.pool)
            .await?;
    }
    ensure_admin(st).await
}

/// Create the admin user from PLUMBLINE_ADMIN_EMAIL / PLUMBLINE_ADMIN_PASSWORD if it does not exist.
async fn ensure_admin(st: &AppState) -> ApiResult<()> {
    let Some(pw) = st.cfg.admin_password.clone() else { return Ok(()) };
    let exists = sqlx::query_scalar!(r#"SELECT EXISTS(SELECT 1 FROM users WHERE lower(email) = lower($1)) AS "e!""#, st.cfg.admin_email)
        .fetch_one(&st.pool)
        .await?;
    if exists {
        return Ok(());
    }
    let hash = tokio::task::spawn_blocking(move || hash_password(&pw)).await.map_err(AppError::internal)?.map_err(AppError::internal)?;
    sqlx::query!("INSERT INTO users (email, name, password_hash) VALUES ($1, 'Avery Admin', $2)", st.cfg.admin_email, hash)
        .execute(&st.pool)
        .await?;
    tracing::info!(email = %st.cfg.admin_email, "created admin user");
    Ok(())
}

struct SeedItem {
    template: usize,
    domain: usize,
    level: &'static str,
    status: &'static str,
    stem: String,
    options: [String; 4],
    key: OptionLabel,
    rationale: String,
}

fn build_items() -> Vec<SeedItem> {
    let mut out = Vec::new();
    for (t_idx, t) in TEMPLATES.iter().enumerate() {
        for vars in t.vars {
            let i = out.len();
            let status = if i % 30 == 29 {
                "retired"
            } else if i % 20 == 6 {
                "in_review"
            } else if i % 20 == 13 {
                "draft"
            } else {
                "approved"
            };
            let key_pos = (i * 7 + 3) % 4;
            let mut wrong = t.wrong.iter().map(|w| fill(w, vars));
            let options: [String; 4] = std::array::from_fn(|p| if p == key_pos { fill(t.key, vars) } else { wrong.next().unwrap_or_default() });
            out.push(SeedItem {
                template: t_idx,
                domain: t.domain,
                level: t.level,
                status,
                stem: fill(t.stem, vars),
                options,
                key: OptionLabel::from_index(key_pos as u8).unwrap_or(OptionLabel::A),
                rationale: fill(t.why, vars),
            });
        }
    }
    out
}

#[derive(Clone, Copy)]
enum Quirk {
    Hard,
    Easy,
    Weak,
    Miskey,
    Dead,
}

/// Generating parameters for one seeded item: realistic p / r_pb by level, plus planted problems.
fn sim_item(item_id: i64, level: &str, key: OptionLabel, quirk: Option<Quirk>, weight_seed: u64) -> SimItem {
    let (mut p, mut r) = item_targets(item_id, level);
    let mut correct = key;
    let mut weights = seeded_weights(weight_seed, item_id as u64);
    match quirk {
        Some(Quirk::Hard) => p = 0.22,
        Some(Quirk::Easy) => p = 0.975,
        Some(Quirk::Weak) => r = 0.02,
        Some(Quirk::Miskey) => {
            correct = OptionLabel::from_index((key.index() + 1) % 4).unwrap_or(key);
            p = 0.62;
            r = 0.38;
        }
        Some(Quirk::Dead) => {
            let dead = (key.index() + 2) % 4;
            weights[usize::from(dead)] = 0.0005;
        }
        None => {}
    }
    SimItem::from_targets(p.clamp(0.05, 0.99), r, correct, weights)
}

/// Seed the demo program once (skipped when the program row already exists).
pub async fn seed_demo(st: &AppState) -> ApiResult<()> {
    let exists = sqlx::query_scalar!(r#"SELECT EXISTS(SELECT 1 FROM program) AS "e!""#).fetch_one(&st.pool).await?;
    if exists {
        tracing::info!("demo seed: program exists, skipping");
        return Ok(());
    }
    let admin_pw = st.cfg.admin_password.clone().ok_or_else(|| AppError::internal("SEED_DEMO requires PLUMBLINE_ADMIN_PASSWORD"))?;
    let reviewer_pw: String = {
        let mut rng = rand::thread_rng();
        (0..40).map(|_| char::from(b'a' + rng.gen_range(0..26u8))).collect()
    };
    let (admin_hash, reviewer_hash) = tokio::task::spawn_blocking(move || -> Result<(String, String), String> {
        Ok((hash_password(&admin_pw)?, hash_password(&reviewer_pw)?))
    })
    .await
    .map_err(AppError::internal)?
    .map_err(AppError::internal)?;

    let now = Utc::now();
    let mut tx = st.pool.begin().await?;
    sqlx::query!("INSERT INTO program (id, name) VALUES (1, $1)", st.cfg.program_name).execute(&mut *tx).await?;

    // domains
    let codes: Vec<String> = DOMAINS.iter().map(|d| d.0.to_string()).collect();
    let names: Vec<String> = DOMAINS.iter().map(|d| d.1.to_string()).collect();
    let weights: Vec<i32> = DOMAINS.iter().map(|d| d.2).collect();
    let positions: Vec<i16> = (1..=DOMAINS.len() as i16).collect();
    let pp: Vec<f64> = DOMAINS.iter().map(|d| d.3).collect();
    let pr: Vec<f64> = DOMAINS.iter().map(|d| d.4).collect();
    let drows = sqlx::query!(
        "INSERT INTO domains (code, name, weight_bp, position, prior_p, prior_r_pb)
         SELECT * FROM UNNEST($1::text[], $2::text[], $3::int[], $4::smallint[], $5::float8[], $6::float8[]) RETURNING id, code",
        &codes,
        &names,
        &weights,
        &positions,
        &pp,
        &pr
    )
    .fetch_all(&mut *tx)
    .await?;
    let dmap: HashMap<String, i64> = drows.into_iter().map(|r| (r.code, r.id)).collect();
    let domain_ids: Vec<i64> = codes.iter().map(|c| dmap.get(c).copied().unwrap_or_default()).collect();

    // users
    let emails = vec![st.cfg.admin_email.clone(), "ravi.okafor@plumbline.dev".to_string(), "mei.lindqvist@plumbline.dev".to_string()];
    let unames = vec!["Avery Admin".to_string(), "Ravi Okafor".to_string(), "Mei Lindqvist".to_string()];
    let hashes = vec![admin_hash, reviewer_hash.clone(), reviewer_hash];
    let urows = sqlx::query!(
        "INSERT INTO users (email, name, password_hash) SELECT * FROM UNNEST($1::text[], $2::text[], $3::text[]) RETURNING id, email",
        &emails,
        &unames,
        &hashes
    )
    .fetch_all(&mut *tx)
    .await?;
    let umap: HashMap<String, i64> = urows.into_iter().map(|r| (r.email, r.id)).collect();
    let admin = umap.get(&emails[0]).copied().unwrap_or_default();
    let reviewers = [umap.get(&emails[1]).copied().unwrap_or(admin), umap.get(&emails[2]).copied().unwrap_or(admin)];

    // items
    let items = build_items();
    let n = items.len();
    let created: Vec<chrono::DateTime<Utc>> = (0..n).map(|i| now - Duration::days(260 - (i as i64) / 2) - Duration::minutes((i as i64 * 37) % 600)).collect();
    let updated: Vec<chrono::DateTime<Utc>> = items
        .iter()
        .zip(&created)
        .map(|(it, c)| match it.status {
            "draft" => *c,
            "in_review" => *c + Duration::days(3),
            "approved" => *c + Duration::days(9),
            _ => *c + Duration::days(120),
        })
        .collect();
    let irows = sqlx::query!(
        "INSERT INTO items (domain_id, level, status, stem, option_a, option_b, option_c, option_d, answer_key, rationale, version, created_by, created_at, updated_at)
         SELECT u.d, u.l, u.s, u.stem, u.a, u.b, u.c, u.dd, u.k, u.r, u.v, $13, u.ca, u.ua
         FROM UNNEST($1::bigint[], $2::text[], $3::text[], $4::text[], $5::text[], $6::text[], $7::text[], $8::text[], $9::text[], $10::text[],
                     $11::int[], $12::timestamptz[], $14::timestamptz[])
              AS u(d, l, s, stem, a, b, c, dd, k, r, v, ca, ua)
         RETURNING id, stem",
        &items.iter().map(|i| domain_ids[i.domain]).collect::<Vec<_>>(),
        &items.iter().map(|i| i.level.to_string()).collect::<Vec<_>>(),
        &items.iter().map(|i| i.status.to_string()).collect::<Vec<_>>(),
        &items.iter().map(|i| i.stem.clone()).collect::<Vec<_>>(),
        &items.iter().map(|i| i.options[0].clone()).collect::<Vec<_>>(),
        &items.iter().map(|i| i.options[1].clone()).collect::<Vec<_>>(),
        &items.iter().map(|i| i.options[2].clone()).collect::<Vec<_>>(),
        &items.iter().map(|i| i.options[3].clone()).collect::<Vec<_>>(),
        &items.iter().map(|i| i.key.as_str().to_string()).collect::<Vec<_>>(),
        &items.iter().map(|i| i.rationale.clone()).collect::<Vec<_>>(),
        &items
            .iter()
            .map(|i| match i.status {
                "draft" => 1,
                "in_review" => 2,
                "approved" => 3,
                _ => 4,
            })
            .collect::<Vec<i32>>(),
        &created,
        admin,
        &updated
    )
    .fetch_all(&mut *tx)
    .await?;
    let by_stem: HashMap<String, i64> = irows.into_iter().map(|r| (r.stem, r.id)).collect();
    let ids: Vec<i64> = items.iter().map(|i| by_stem.get(&i.stem).copied().unwrap_or_default()).collect();

    // workflow history
    let (mut e_item, mut e_from, mut e_to, mut e_comment, mut e_actor, mut e_at) = (vec![], vec![], vec![], vec![], vec![], vec![]);
    let mut push = |item: i64, from: &str, to: &str, comment: &str, actor: i64, at: chrono::DateTime<Utc>| {
        e_item.push(item);
        e_from.push(from.to_string());
        e_to.push(to.to_string());
        e_comment.push(comment.to_string());
        e_actor.push(actor);
        e_at.push(at);
    };
    for (i, it) in items.iter().enumerate() {
        let c = created[i];
        let reviewer = reviewers[i % 2];
        if it.status != "draft" {
            push(ids[i], "draft", "in_review", "Ready for review.", admin, c + Duration::days(3));
        }
        if it.status == "approved" || it.status == "retired" {
            push(ids[i], "in_review", "approved", REVIEW_COMMENTS[i % REVIEW_COMMENTS.len()], reviewer, c + Duration::days(9));
        }
        if it.status == "retired" {
            push(ids[i], "approved", "retired", "Superseded by a newer item on the same objective.", admin, c + Duration::days(120));
        }
    }
    sqlx::query!(
        "INSERT INTO item_events (item_id, from_status, to_status, comment, actor_id, created_at)
         SELECT * FROM UNNEST($1::bigint[], $2::text[], $3::text[], $4::text[], $5::bigint[], $6::timestamptz[])",
        &e_item,
        &e_from,
        &e_to,
        &e_comment,
        &e_actor,
        &e_at
    )
    .execute(&mut *tx)
    .await?;

    // forms: A (even), B (odd + 2 anchors per domain from A), C draft
    let quotas = [12usize, 12, 15, 12, 9];
    let c_counts = [7usize, 7, 9, 7, 6];
    let mut form_a: Vec<usize> = Vec::new();
    let mut form_b: Vec<usize> = Vec::new();
    let mut form_c: Vec<usize> = Vec::new();
    for d in 0..5 {
        let approved: Vec<usize> = (0..n).filter(|&i| items[i].domain == d && items[i].status == "approved").collect();
        let a: Vec<usize> = approved.iter().step_by(2).take(quotas[d]).copied().collect();
        let mut b: Vec<usize> = a.iter().take(2).copied().collect();
        b.extend(approved.iter().skip(1).step_by(2).take(quotas[d] - 2));
        let used: HashSet<usize> = a.iter().chain(&b).copied().collect();
        let mut c: Vec<usize> = vec![a[2]];
        c.extend(approved.iter().rev().filter(|i| !used.contains(i)).take(c_counts[d] - 1));
        form_a.extend(a);
        form_b.extend(b);
        form_c.extend(c);
    }
    // one in-review item on the draft (shows a "not approved" violation)
    if let Some(ir) = (0..n).find(|&i| items[i].status == "in_review" && items[i].domain == 2) {
        form_c.push(ir);
    }

    // enemy pairs: same-template items never placed together on a published form, plus one inside the draft
    let in_form = |f: &Vec<usize>, a: usize, b: usize| f.contains(&a) && f.contains(&b);
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for t in 0..TEMPLATES.len() {
        if pairs.len() >= 9 {
            break;
        }
        if t % 5 != 1 {
            continue;
        }
        let members: Vec<usize> = (0..n).filter(|&i| items[i].template == t).collect();
        if let Some(&(a, b)) = members
            .iter()
            .flat_map(|&a| members.iter().map(move |&b| (a, b)))
            .filter(|(a, b)| a < b)
            .find(|&(a, b)| !in_form(&form_a, a, b) && !in_form(&form_b, a, b) && !in_form(&form_c, a, b))
            .as_ref()
        {
            pairs.push((a, b));
        }
    }
    let c_pair = form_c
        .iter()
        .flat_map(|&a| form_c.iter().map(move |&b| (a, b)))
        .find(|&(a, b)| a < b && items[a].template == items[b].template)
        .or_else(|| form_c.iter().flat_map(|&a| form_c.iter().map(move |&b| (a, b))).find(|&(a, b)| a < b && items[a].domain == items[b].domain));
    if let Some(p) = c_pair {
        pairs.push(p);
    }
    let lo: Vec<i64> = pairs.iter().map(|(a, b)| ids[*a].min(ids[*b])).collect();
    let hi: Vec<i64> = pairs.iter().map(|(a, b)| ids[*a].max(ids[*b])).collect();
    sqlx::query!("INSERT INTO enemy_pairs (item_lo, item_hi) SELECT * FROM UNNEST($1::bigint[], $2::bigint[])", &lo, &hi)
        .execute(&mut *tx)
        .await?;

    let mut form_ids = Vec::new();
    for (name, list, published_days_ago) in [("Form A", &form_a, Some(95)), ("Form B", &form_b, Some(60)), ("Form C (draft)", &form_c, None)] {
        let fid = sqlx::query_scalar!(
            "INSERT INTO forms (name, length, cut_score, version, created_at, updated_at) VALUES ($1, 60, 42, 3, $2, $2) RETURNING id",
            name,
            now - Duration::days(published_days_ago.unwrap_or(2) + 10)
        )
        .fetch_one(&mut *tx)
        .await?;
        let item_ids: Vec<i64> = list.iter().map(|i| ids[*i]).collect();
        sqlx::query!(
            "INSERT INTO form_items (form_id, position, item_id)
             SELECT $1, u.ord::int, u.item_id FROM UNNEST($2::bigint[]) WITH ORDINALITY AS u(item_id, ord)",
            fid,
            &item_ids
        )
        .execute(&mut *tx)
        .await?;
        if let Some(days) = published_days_ago {
            sqlx::query!(
                r#"UPDATE form_items fi SET snapshot = jsonb_build_object(
                       'stem', i.stem,
                       'options', jsonb_build_array(
                           jsonb_build_object('label', 'A', 'text', i.option_a),
                           jsonb_build_object('label', 'B', 'text', i.option_b),
                           jsonb_build_object('label', 'C', 'text', i.option_c),
                           jsonb_build_object('label', 'D', 'text', i.option_d)),
                       'key', i.answer_key, 'domain_id', i.domain_id, 'level', i.level)
                   FROM items i WHERE fi.item_id = i.id AND fi.form_id = $1"#,
                fid
            )
            .execute(&mut *tx)
            .await?;
            let at = now - Duration::days(days);
            sqlx::query!(
                "UPDATE forms SET status = 'published', published_at = $2, published_by = $3, version = 4, updated_at = $2 WHERE id = $1",
                fid,
                at,
                admin
            )
            .execute(&mut *tx)
            .await?;
        } else {
            sqlx::query!("UPDATE forms SET version = 17, updated_at = $2 WHERE id = $1", fid, now - Duration::hours(20)).execute(&mut *tx).await?;
        }
        form_ids.push(fid);
    }

    // sittings: two past (simulated), one open now for the demo
    let sittings = [
        ("September window", form_ids[0], now - Duration::days(80), now - Duration::days(73), 450, 90),
        ("October window", form_ids[1], now - Duration::days(45), now - Duration::days(40), 450, 90),
        ("December window", form_ids[0], now - Duration::hours(1), now + Duration::days(14), 40, 60),
    ];
    let mut sitting_ids = Vec::new();
    for (name, fid, opens, closes, cap, dur) in sittings {
        let sid = sqlx::query_scalar!(
            "INSERT INTO sittings (name, form_id, opens_at, closes_at, capacity, duration_minutes, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
            name,
            fid,
            opens,
            closes,
            cap,
            dur,
            opens - Duration::days(20)
        )
        .fetch_one(&mut *tx)
        .await?;
        sitting_ids.push((sid, fid, closes, dur));
    }

    // December roster: 12 candidates, one with 1.5x time; two fixed demo codes
    let mut code_rng = ChaCha8Rng::seed_from_u64(20_261_203);
    let (mut c_names, mut c_emails, mut c_codes, mut c_pct) = (vec![], vec![], vec![], vec![]);
    for (i, (name, email)) in CANDIDATES.iter().enumerate() {
        c_names.push(name.to_string());
        c_emails.push(email.to_string());
        c_codes.push(match i {
            0 => DEMO_CODE.to_string(),
            1 => DEMO_CODE_EXTENDED.to_string(),
            _ => access_code(&mut code_rng),
        });
        c_pct.push(if i == 1 { 150i16 } else { 100 });
    }
    sqlx::query!(
        "INSERT INTO candidates (sitting_id, name, email, access_code, time_multiplier_pct)
         SELECT $1, u.n, u.e, u.c, u.p FROM UNNEST($2::text[], $3::text[], $4::text[], $5::smallint[]) AS u(n, e, c, p)",
        sitting_ids[2].0,
        &c_names,
        &c_emails,
        &c_codes,
        &c_pct
    )
    .execute(&mut *tx)
    .await?;

    // simulated history: 400 candidates per past sitting, with planted problems for the flags demo
    type Plan<'a> = (&'a Vec<usize>, [(i32, Quirk); 5], u64);
    let plans: [Plan<'_>; 2] = [
        (&form_a, [(5, Quirk::Hard), (18, Quirk::Easy), (30, Quirk::Weak), (45, Quirk::Miskey), (56, Quirk::Dead)], 20_260_914),
        (&form_b, [(9, Quirk::Weak), (22, Quirk::Miskey), (35, Quirk::Hard), (48, Quirk::Dead), (58, Quirk::Easy)], 20_261_012),
    ];
    for (k, (list, quirks, seed)) in plans.iter().enumerate() {
        let (sid, fid, closes, dur) = sitting_ids[k];
        let keys: Vec<OptionLabel> = list.iter().map(|i| items[*i].key).collect();
        let sim_items: Vec<SimItem> = list
            .iter()
            .enumerate()
            .map(|(p, i)| {
                let pos = p as i32 + 1;
                let quirk = quirks.iter().find(|q| q.0 == pos).map(|q| q.1);
                sim_item(ids[*i], items[*i].level, items[*i].key, quirk, *seed)
            })
            .collect();
        let seed = *seed;
        let sims = tokio::task::spawn_blocking(move || simulate(seed, 400, &sim_items)).await.map_err(AppError::internal)?;
        store_simulation(&mut tx, sid, fid, 42, &keys, &sims, seed as i64, closes - Duration::hours(2), dur).await?;
    }
    tx.commit().await?;

    for (fid, name) in [(form_ids[0], "Form A"), (form_ids[1], "Form B")] {
        store::form_analysis(st, fid, 0, name, None).await?;
    }
    tracing::info!(items = n, enemy_pairs = pairs.len(), "demo seed complete; demo access codes {DEMO_CODE} and {DEMO_CODE_EXTENDED} (1.5x time)");
    Ok(())
}
