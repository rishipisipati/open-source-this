//! Demo seed (SEED_DEMO=true): the demo admin from env, then `seed_demo` for domain data.
//! Runs in one transaction under an advisory lock, so several API tasks starting together are safe.

use chrono::{DateTime, Duration, SubsecRound, Utc};
use serde_json::{json, Value};
use sqlx::{PgConnection, PgPool};
use std::collections::HashMap;

use crate::domain::graph::{self, Graph};
use crate::domain::guardrails::LedgerEntry;
use crate::domain::replay::{self, Journey};
use crate::domain::{simulator, Profile};
use crate::runner::{self, Enr};
use crate::store::live::{self, EventInsert, ProfileUpsert};
use crate::store::profiles::Population;
use crate::store::{catalog, journeys};

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::http::auth::hash_new_password;
use crate::store::users;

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

/// Demo data: ~5,000 profiles and ~120k events over the last 30 days (the same seeded generator
/// as the simulator), 6 segments, 10 templates, 4 journeys (3 live, 1 draft). The live journeys'
/// enrollments, trace steps and outbox are produced by replaying the 30 days through the engine,
/// exactly what the live runner would have written. Idempotent: skips when journeys exist.
async fn seed_demo(conn: &mut PgConnection, _cfg: &Config, admin_id: Option<i64>) -> AppResult<()> {
    let existing: i64 = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM journeys"#).fetch_one(&mut *conn).await?;
    if existing > 0 {
        return Ok(());
    }
    let started = std::time::Instant::now();
    let now = Utc::now().trunc_subsecs(0);
    let syn = simulator::generate(DEMO_PROFILES, DEMO_SEED, now, DEMO_DAYS);

    // Profiles + events (bulk UNNEST; events marked processed: they are history).
    let mut last_event: Vec<Option<DateTime<Utc>>> = vec![None; syn.profiles.len()];
    for e in &syn.events {
        last_event[e.profile] = Some(e.ts);
    }
    let upserts: Vec<ProfileUpsert> = syn
        .profiles
        .iter()
        .zip(&last_event)
        .map(|(p, last)| ProfileUpsert {
            external_id: p.external_id.clone(),
            email: p.email.clone(),
            phone: p.phone.clone(),
            first_name: p.first_name.clone(),
            last_name: p.last_name.clone(),
            timezone: Some(p.timezone.clone()),
            signed_up_at: p.signed_up_at,
            attributes: Value::Object(p.attributes.clone()),
            last_event_at: *last,
        })
        .collect();
    let (ids, _) = live::upsert_profiles(&mut *conn, &upserts).await?;
    let db_id = |idx: usize| ids.get(&syn.profiles[idx].external_id).copied().unwrap_or(0);
    const PLATFORMS: [&str; 3] = ["web", "ios", "android"];
    let rows: Vec<EventInsert> = syn
        .events
        .iter()
        .map(|e| EventInsert {
            profile_id: db_id(e.profile),
            name: e.name.into(),
            ts: e.ts,
            props: match e.name {
                "session_start" => json!({"platform": PLATFORMS[usize::try_from(e.value).unwrap_or(0) % 3]}),
                "add_to_cart" => json!({"sku": format!("SKU-{:03}", e.value % 97), "amount_cents": e.value}),
                "purchase" => json!({"amount_cents": e.value}),
                _ => json!({}),
            },
            client_id: None,
        })
        .collect();
    live::insert_events(&mut *conn, &rows, true).await?;

    // Segments.
    let mut seg = Vec::new();
    for (name, desc, rules) in demo_segments() {
        seg.push(catalog::insert_segment(&mut *conn, name, Some(desc), &rules).await?.id);
    }
    // Templates.
    let mut tpl = Vec::new();
    for (name, channel, subject, body) in DEMO_TEMPLATES {
        tpl.push(catalog::insert_template(&mut *conn, name, channel, subject, body).await?.id);
    }

    // Journeys.
    let published = now - Duration::days(DEMO_DAYS) - Duration::hours(2);
    let mut live_ids = Vec::new();
    for (k, (name, graph, live)) in demo_journeys(&seg, &tpl).into_iter().enumerate() {
        let v = serde_json::to_value(&graph).map_err(AppError::internal)?;
        let id = journeys::insert(&mut *conn, name, &v, admin_id).await?;
        if live {
            if k == 0 {
                // Onboarding has a version history: v1 without the engagement split.
                let mut v1 = graph.clone();
                v1.nodes.retain(|n| n.id != "engaged" && n.id != "tips");
                v1.edges.retain(|e| e.from != "engaged" && e.from != "tips");
                for e in &mut v1.edges {
                    if e.from == "wait1d" {
                        e.to = "nudge".into();
                    }
                }
                let v1 = serde_json::to_value(&v1).map_err(AppError::internal)?;
                journeys::publish(&mut *conn, id, &v1, admin_id, Some(published - Duration::days(3))).await?;
            }
            let (ver, _) = journeys::publish(&mut *conn, id, &v, admin_id, Some(published)).await?;
            live_ids.push((id, ver, graph));
        }
    }

    // Replay the live journeys through the engine and persist what the runner would have written.
    let inputs = runner::engine_inputs(&mut *conn).await?;
    let mut pop = Population::from_profiles(syn.profiles.iter().enumerate().map(|(i, p)| Profile { id: db_id(i), ..p.clone() }).collect());
    for e in &syn.events {
        pop.push_event(db_id(e.profile), e.name, e.ts);
    }
    let mut ledgers: HashMap<i64, Vec<LedgerEntry>> = HashMap::new();
    let mut versions = HashMap::new();
    let mut enrs = Vec::new();
    let from = now - Duration::days(DEMO_DAYS);
    for (jid, ver, graph) in &live_ids {
        let Some(g) = graph::compile(graph) else { continue };
        {
            let j = Journey::new(&g, *jid, &inputs.segments, &inputs.guardrails, &inputs.templates);
            for (idx, p) in pop.profiles.iter().enumerate() {
                let ledger = ledgers.entry(p.id).or_default();
                for run in replay::replay_profile(&j, p, &pop.events[idx], &pop.names, from, now, ledger, true) {
                    enrs.push(Enr { id: None, journey_id: *jid, version: *ver, profile_id: p.id, state: run.state, next_seq: 0, dirty: true, out: run.out });
                }
            }
        }
        versions.insert((*jid, *ver), g);
    }
    runner::persist(&mut *conn, &enrs, &versions, true).await?;
    tracing::info!(profiles = pop.profiles.len(), events = rows.len(), enrollments = enrs.len(), ms = started.elapsed().as_millis() as u64, "seeded demo data");
    Ok(())
}

pub const DEMO_PROFILES: usize = 5000;
pub const DEMO_SEED: u64 = 20_261_126;
pub const DEMO_DAYS: i64 = 30;

fn demo_segments() -> Vec<(&'static str, &'static str, Value)> {
    let attr = |a: &str, op: &str, v: Value| json!({"kind": "attribute", "attribute": a, "operator": op, "value": v});
    let ev = |e: &str, op: &str, c: i64, d: i64| json!({"kind": "event_count", "event": e, "operator": op, "count": c, "within_days": d});
    let and = |c: Vec<Value>| json!({"combinator": "and", "conditions": c});
    vec![
        ("New signups (7 d)", "Signed up in the last 7 days", and(vec![ev("signup", "gte", 1, 7)])),
        ("Engaged pro", "Pro plan, 3+ sessions in 7 days", and(vec![attr("plan", "eq", json!("pro")), ev("session_start", "gte", 3, 7)])),
        ("Trial users", "Currently on a trial", and(vec![attr("plan", "eq", json!("trial"))])),
        ("Cart abandoners (3 d)", "Added to cart, no purchase in 3 days", and(vec![ev("add_to_cart", "gte", 1, 3), ev("purchase", "eq", 0, 3)])),
        (
            "Dormant 14 d",
            "No session for 14 days, still subscribed",
            and(vec![ev("session_start", "eq", 0, 14), attr("unsubscribed", "neq", json!(true))]),
        ),
        (
            "EU customers",
            "Billing country in the EU or UK",
            json!({"combinator": "or", "conditions": [
                attr("country", "in", json!(["DE", "FR", "ES", "NL", "IT"])),
                {"kind": "group", "combinator": "and", "conditions": [attr("country", "eq", json!("GB")), attr("plan", "neq", json!("free"))]}
            ]}),
        ),
    ]
}

const DEMO_TEMPLATES: [(&str, &str, Option<&str>, &str); 10] = [
    ("Welcome #1", "email", Some("Welcome, {{ first_name | default: \"there\" }}"), "Hi {{ first_name | default: \"there\" }},\n\nyour workspace is ready. Start with the checklist on your home screen.\n\nThe Switchyard team"),
    ("Getting started tips", "email", Some("3 tips for your first week"), "Hi {{ first_name | default: \"there\" }}, here are three things teams on the {{ plan | default: \"free\" }} plan do first."),
    ("Finish setup nudge", "push", Some("Finish setting up"), "{{ first_name | default: \"Hey\" }}, two steps left to get your workspace going."),
    ("Cart reminder", "email", Some("You left something in your cart"), "Hi {{ first_name | default: \"there\" }}, your cart is saved. Pick up where you left off."),
    ("Cart reminder SMS", "sms", None, "Your cart is waiting, {{ first_name | default: \"friend\" }}. Reply STOP to opt out."),
    ("Cart last call", "push", Some("Last call"), "Items in your cart are going fast."),
    ("Trial ending", "email", Some("Your trial ends soon"), "Hi {{ first_name | default: \"there\" }}, your trial ends in a few days. Upgrade to keep your journeys running."),
    ("Upgrade offer", "push", Some("20 % off Pro"), "Upgrade this week and save 20 %."),
    ("We miss you", "email", Some("It has been a while, {{ first_name | default: \"friend\" }}"), "Here is what changed since your last visit."),
    ("Win-back SMS", "sms", None, "{{ first_name | default: \"Hi\" }}, come back and see what is new. Reply STOP to opt out."),
];

fn demo_journeys(seg: &[i64], tpl: &[i64]) -> Vec<(&'static str, Graph, bool)> {
    let s = |i: usize| seg.get(i).copied().unwrap_or(1);
    let t = |i: usize| tpl.get(i).copied().unwrap_or(1);
    let node = |id: &str, ty: &str, title: &str, x: f64, y: f64, config: Value| {
        json!({"id": id, "type": ty, "title": title, "position": {"x": x, "y": y}, "config": config})
    };
    let edge = |f: &str, p: &str, to: &str| json!({"from": f, "port": p, "to": to});
    let dur = |a: i64, u: &str| json!({"amount": a, "unit": u});
    let wait = |ev: &str, a: i64, u: &str, el: &str, tl: &str| json!({"event": ev, "timeout": dur(a, u), "event_label": el, "timeout_label": tl});
    let msg = |i: usize| json!({"template_id": t(i)});
    let exit = |r: &str| json!({"reason": r});
    let rule = |c: Value| json!({"rule": {"combinator": "and", "conditions": [c]}});
    let onboarding = json!({
        "goal": {"event": "purchase", "within_days": 14},
        "nodes": [
            node("entry", "entry", "Signed up", 0.0, 160.0, json!({"segment_id": null, "trigger_event": "signup", "re_entry": "never"})),
            node("hold", "holdout", "10 % holdout", 200.0, 160.0, json!({"percent": 10, "seed": 2026})),
            node("welcome", "message", "Welcome email", 400.0, 80.0, msg(0)),
            node("wait1d", "delay", "Wait 1 day", 600.0, 80.0, dur(1, "days")),
            node("engaged", "split", "Engaged?", 800.0, 80.0, rule(json!({"kind": "event_count", "event": "session_start", "operator": "gte", "count": 2, "within_days": 7}))),
            node("tips", "message", "Tips email", 1000.0, 0.0, msg(1)),
            node("nudge", "message", "Setup nudge", 1000.0, 160.0, msg(2)),
            node("done", "exit", "Onboarded", 1200.0, 80.0, exit("onboarded")),
            node("held_out", "exit", "Held out", 400.0, 280.0, exit("holdout")),
        ],
        "edges": [
            edge("entry", "out", "hold"), edge("hold", "treat", "welcome"), edge("hold", "held", "held_out"),
            edge("welcome", "out", "wait1d"), edge("wait1d", "out", "engaged"), edge("engaged", "yes", "tips"),
            edge("engaged", "no", "nudge"), edge("tips", "out", "done"), edge("nudge", "out", "done"),
        ]
    });
    let cart = json!({
        "goal": {"event": "purchase", "within_days": 3},
        "nodes": [
            node("entry", "entry", "Added to cart", 0.0, 120.0, json!({"segment_id": null, "trigger_event": "add_to_cart", "re_entry": "after_exit"})),
            node("w4h", "wait", "Wait for purchase", 200.0, 120.0, wait("purchase", 4, "hours", "bought", "4 h passed")),
            node("bought", "exit", "Purchased", 400.0, 0.0, exit("purchased")),
            node("remind", "message", "Cart reminder", 400.0, 200.0, msg(3)),
            node("w1d", "wait", "Wait 1 day", 600.0, 200.0, wait("purchase", 1, "days", "bought", "no purchase")),
            node("phone", "split", "Has phone?", 800.0, 260.0, rule(json!({"kind": "attribute", "attribute": "phone", "operator": "exists", "value": null}))),
            node("sms", "message", "Cart SMS", 1000.0, 200.0, msg(4)),
            node("push", "message", "Last call push", 1000.0, 320.0, msg(5)),
            node("done", "exit", "Done", 1200.0, 260.0, exit("completed")),
        ],
        "edges": [
            edge("entry", "out", "w4h"), edge("w4h", "event", "bought"), edge("w4h", "timeout", "remind"),
            edge("remind", "out", "w1d"), edge("w1d", "event", "bought"), edge("w1d", "timeout", "phone"),
            edge("phone", "yes", "sms"), edge("phone", "no", "push"), edge("sms", "out", "done"), edge("push", "out", "done"),
        ]
    });
    let trial = json!({
        "goal": {"event": "plan_upgraded", "within_days": 14},
        "nodes": [
            node("entry", "entry", "Trial session", 0.0, 100.0, json!({"segment_id": s(2), "trigger_event": "session_start", "re_entry": "never"})),
            node("ending", "message", "Trial ending", 200.0, 100.0, msg(6)),
            node("wait3d", "delay", "Wait 3 days", 400.0, 100.0, dur(3, "days")),
            node("pro", "split", "Upgraded?", 600.0, 100.0, rule(json!({"kind": "attribute", "attribute": "plan", "operator": "eq", "value": "pro"}))),
            node("offer", "message", "Upgrade offer", 800.0, 180.0, msg(7)),
            node("upgraded", "exit", "Upgraded", 800.0, 20.0, exit("upgraded")),
            node("done", "exit", "Done", 1000.0, 180.0, exit("completed")),
        ],
        "edges": [
            edge("entry", "out", "ending"), edge("ending", "out", "wait3d"), edge("wait3d", "out", "pro"),
            edge("pro", "yes", "upgraded"), edge("pro", "no", "offer"), edge("offer", "out", "done"),
        ]
    });
    let winback = json!({
        "goal": {"event": "session_start", "within_days": 7},
        "nodes": [
            node("entry", "entry", "Dormant 14 d", 0.0, 100.0, json!({"segment_id": s(4), "trigger_event": null, "re_entry": "after_exit"})),
            node("miss", "message", "We miss you", 200.0, 100.0, msg(8)),
            node("w3d", "wait", "Wait for a session", 400.0, 100.0, wait("session_start", 3, "days", "came back", "still away")),
            node("back", "exit", "Came back", 600.0, 20.0, exit("reactivated")),
            node("sms", "message", "Win-back SMS", 600.0, 180.0, msg(9)),
            node("done", "exit", "Done", 800.0, 180.0, exit("completed")),
        ],
        "edges": [
            edge("entry", "out", "miss"), edge("miss", "out", "w3d"), edge("w3d", "event", "back"),
            edge("w3d", "timeout", "sms"), edge("sms", "out", "done"),
        ]
    });
    let parse = |v: Value| serde_json::from_value::<Graph>(v).unwrap_or_default();
    vec![
        ("Onboarding", parse(onboarding), true),
        ("Cart abandonment", parse(cart), true),
        ("Trial to Pro upgrade", parse(trial), true),
        ("Win-back", parse(winback), false),
    ]
}
