//! Demo seed (LINTEL_SEED=true). Idempotent: skipped when admin@lintel.dev exists.
//! Sign-in audit events are evaluated by the real policy engine, so their traces are genuine.

use crate::crypto::{hash_password, random_token, sha256};
use chrono::{DateTime, Duration, Timelike, Utc};
use lintel_policy::{
    diff, evaluate, Action, AppRef, Condition, Context, FactorReq, Field, Names, Op, Platform, Risk, Rule, RuleSet, Subject,
};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use sqlx::types::ipnetwork::IpNetwork;
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub const ADMIN_EMAIL: &str = "admin@lintel.dev";
pub const DEMO_USER_PASSWORD: &str = "lintel-demo-user";
const EVENTS: usize = 2000;

const FIRST: &[&str] = &[
    "Ava", "Ben", "Chloe", "Dana", "Eli", "Fatima", "Gabe", "Hana", "Ivan", "Jade", "Kai", "Lena", "Milo", "Nora", "Omar",
    "Priya", "Quinn", "Rosa", "Sam", "Tara", "Uma", "Victor", "Wren", "Xavier", "Yara", "Zane", "Aiko", "Bruno", "Carmen",
    "Dmitri", "Elif", "Felix", "Greta", "Hugo", "Ines", "Jonas", "Keira", "Liam", "Maya", "Nils", "Olga", "Pablo", "Rhea",
    "Sven", "Talia", "Ulf", "Vera", "Wade", "Yusuf", "Zoe",
];
const LAST: &[&str] = &[
    "Okafor", "Nair", "Lee", "Schmidt", "Garcia", "Patel", "Kowalski", "Murphy", "Rossi", "Tanaka", "Silva", "Novak",
    "Haddad", "Johansson", "Dubois", "Khan", "Fischer", "Moreau", "Brennan", "Castillo", "Weber", "Lindqvist", "Abara",
    "Costa", "Ivanova", "Mendez", "OConnell", "Park", "Quist", "Reyes", "Stone", "Thorne", "Varga", "Walsh", "Young",
    "Zimmer", "Adeyemi", "Bauer", "Chen", "Dalton",
];

struct GroupSeed {
    name: &'static str,
    desc: &'static str,
    size: usize,
}

const GROUPS: &[GroupSeed] = &[
    GroupSeed { name: "Engineering", desc: "Product engineering, platform and SRE.", size: 37 },
    GroupSeed { name: "Contractors", desc: "External contractors on fixed-term engagements.", size: 14 },
    GroupSeed { name: "Finance", desc: "Accounting, payroll and FP&A.", size: 10 },
    GroupSeed { name: "Sales", desc: "Account executives and sales engineering.", size: 18 },
    GroupSeed { name: "Support", desc: "Customer support and success.", size: 16 },
    GroupSeed { name: "People Ops", desc: "HR, recruiting and IT operations.", size: 8 },
    GroupSeed { name: "Design", desc: "Product and brand design.", size: 10 },
    GroupSeed { name: "Executives", desc: "Leadership team.", size: 6 },
];

/// (app name, slug, policy index 0=Standard 1=Sensitive, assigned groups; "*" = all)
const APPS: &[(&str, &str, usize, &[&str])] = &[
    ("Payroll", "payroll", 1, &["Finance", "People Ops", "Executives"]),
    ("Code Hosting", "code", 0, &["Engineering", "Contractors", "Design"]),
    ("CRM", "crm", 0, &["Sales", "Support", "Executives"]),
    ("Wiki", "wiki", 0, &["*"]),
    ("Design Tool", "design", 0, &["Design", "Engineering"]),
    ("Data Warehouse", "warehouse", 1, &["Engineering", "Finance", "Executives"]),
    ("Ticketing", "tickets", 0, &["*"]),
    ("Expenses", "expenses", 0, &["*"]),
    ("Status Page", "status", 0, &["*"]),
    ("Admin Tools", "admin", 1, &["Engineering", "People Ops"]),
];

fn s(id: Uuid) -> String {
    id.to_string()
}

fn cond(field: Field, op: Op, values: Vec<String>) -> Condition {
    Condition { field, op, values }
}

fn rule(name: &str, conditions: Vec<Condition>, action: Action) -> Rule {
    Rule { id: Uuid::now_v7(), name: name.into(), enabled: true, conditions, action }
}

fn pick<'a, T>(rng: &mut StdRng, items: &'a [(T, u32)]) -> &'a T {
    let total: u32 = items.iter().map(|(_, w)| w).sum();
    let mut x = rng.gen_range(0..total.max(1));
    for (v, w) in items {
        if x < *w {
            return v;
        }
        x -= w;
    }
    &items[0].0
}

fn v7_at(t: DateTime<Utc>) -> Uuid {
    let ts = uuid::Timestamp::from_unix(uuid::NoContext, t.timestamp().max(0) as u64, t.timestamp_subsec_nanos());
    Uuid::new_v7(ts)
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

type SeedEvent =
    (DateTime<Utc>, Uuid, Uuid, Uuid, i32, String, String, Option<Uuid>, Option<String>, serde_json::Value, serde_json::Value);

struct Person {
    id: Uuid,
    email: String,
    name: String,
    dept: &'static str,
    country: &'static str,
    active: bool,
    admin: bool,
    totp: bool,
    webauthn: bool,
    groups: Vec<Uuid>,
    created_at: DateTime<Utc>,
}

/// Returns Ok(true) when data was inserted, Ok(false) when the seed was already present.
pub async fn seed(pool: &PgPool, admin_password: &str) -> Result<bool, String> {
    let exists = sqlx::query_scalar!("SELECT id FROM users WHERE email = $1", ADMIN_EMAIL).fetch_optional(pool).await.map_err(err)?;
    if exists.is_some() {
        return Ok(false);
    }
    let admin_pw = admin_password.to_string();
    let (admin_hash, user_hash) = tokio::task::spawn_blocking(move || -> Result<(String, String), String> {
        Ok((hash_password(&admin_pw)?, hash_password(DEMO_USER_PASSWORD)?))
    })
    .await
    .map_err(err)??;

    let mut rng = StdRng::seed_from_u64(0x11_7e1);
    let now = Utc::now();
    let mut tx = pool.begin().await.map_err(err)?;

    // ---- groups
    let group_ids: Vec<Uuid> = GROUPS.iter().map(|_| Uuid::now_v7()).collect();
    let gid: HashMap<&str, Uuid> = GROUPS.iter().zip(&group_ids).map(|(g, id)| (g.name, *id)).collect();
    let gnames: Vec<String> = GROUPS.iter().map(|g| g.name.to_string()).collect();
    let gdescs: Vec<String> = GROUPS.iter().map(|g| g.desc.to_string()).collect();
    sqlx::query!(
        "INSERT INTO groups (id, name, description) SELECT * FROM UNNEST($1::uuid[], $2::text[], $3::text[])",
        &group_ids,
        &gnames,
        &gdescs
    )
    .execute(&mut *tx)
    .await
    .map_err(err)?;

    // ---- zones
    let office = Uuid::now_v7();
    let vpn = Uuid::now_v7();
    let anywhere = Uuid::now_v7();
    let net = |s: &str| s.parse::<IpNetwork>().map_err(err);
    let office_nets = vec![net("198.51.100.0/24")?];
    let vpn_nets = vec![net("203.0.113.0/24")?, net("10.8.0.0/16")?];
    sqlx::query!(
        "INSERT INTO network_zones (id, name, cidrs, is_default) VALUES ($1, 'Office HQ', $2, false), ($3, 'VPN', $4, false), ($5, 'Anywhere', '{}', true)",
        office,
        &office_nets,
        vpn,
        &vpn_nets,
        anywhere
    )
    .execute(&mut *tx)
    .await
    .map_err(err)?;

    // ---- people
    let mut people: Vec<Person> = Vec::new();
    let mut emails = HashSet::new();
    people.push(Person {
        id: Uuid::now_v7(),
        email: ADMIN_EMAIL.into(),
        name: "Lintel Admin".into(),
        dept: "People Ops",
        country: "US",
        active: true,
        admin: true,
        totp: true,
        webauthn: true,
        groups: vec![gid["People Ops"], gid["Engineering"]],
        created_at: now - Duration::days(120),
    });
    emails.insert(ADMIN_EMAIL.to_string());
    let countries = [("US", 50u32), ("GB", 30), ("DE", 20)];
    let mut n = 0usize;
    for g in GROUPS {
        for _ in 0..g.size {
            let (first, last) = (FIRST[(n * 7 + 3) % FIRST.len()], LAST[(n * 11 + n / 9) % LAST.len()]);
            n += 1;
            let mut email = format!("{}.{}@example.com", first.to_lowercase(), last.to_lowercase());
            let mut k = 2;
            while emails.contains(&email) {
                email = format!("{}.{}{}@example.com", first.to_lowercase(), last.to_lowercase(), k);
                k += 1;
            }
            emails.insert(email.clone());
            let contractor = g.name == "Contractors";
            let f: u32 = rng.gen_range(0..100);
            let (totp, webauthn) = if contractor {
                (f < 55, false)
            } else {
                (f < 70, (25..55).contains(&f) || f >= 92)
            };
            let mut groups = vec![gid[g.name]];
            if contractor && people.len().is_multiple_of(3) {
                groups.push(gid["Engineering"]);
            }
            people.push(Person {
                id: Uuid::now_v7(),
                email,
                name: format!("{first} {last}"),
                dept: g.name,
                country: if contractor && rng.gen_bool(0.4) { "DE" } else { pick(&mut rng, &countries) },
                active: true,
                admin: false,
                totp,
                webauthn,
                groups,
                created_at: now - Duration::days(rng.gen_range(15..400)),
            });
        }
    }
    // a few suspended people, one more admin
    for i in [9usize, 40, 77] {
        people[i].active = false;
    }
    if let Some(p) = people.iter_mut().find(|p| p.dept == "People Ops" && !p.admin) {
        p.admin = true;
    }
    let ids: Vec<Uuid> = people.iter().map(|p| p.id).collect();
    sqlx::query!(
        r#"INSERT INTO users (id, email, display_name, department, country, status, is_admin, password_hash,
                              totp_enrolled_at, webauthn_enrolled_at, created_at, updated_at)
           SELECT u.id, u.email, u.name, u.dept, u.country, u.status, u.admin, u.hash, u.totp, u.webauthn, u.created, u.created
           FROM UNNEST($1::uuid[], $2::text[], $3::text[], $4::text[], $5::text[], $6::text[], $7::bool[], $8::text[],
                       $9::timestamptz[], $10::timestamptz[], $11::timestamptz[])
                AS u(id, email, name, dept, country, status, admin, hash, totp, webauthn, created)"#,
        &ids,
        &people.iter().map(|p| p.email.clone()).collect::<Vec<_>>(),
        &people.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        &people.iter().map(|p| p.dept.to_string()).collect::<Vec<_>>(),
        &people.iter().map(|p| p.country.to_string()).collect::<Vec<_>>(),
        &people.iter().map(|p| if p.active { "active".to_string() } else { "suspended".to_string() }).collect::<Vec<_>>(),
        &people.iter().map(|p| p.admin).collect::<Vec<_>>(),
        &people.iter().map(|p| if p.admin { admin_hash.clone() } else { user_hash.clone() }).collect::<Vec<_>>(),
        &people.iter().map(|p| p.totp.then_some(p.created_at)).collect::<Vec<_>>() as &[Option<DateTime<Utc>>],
        &people.iter().map(|p| p.webauthn.then_some(p.created_at)).collect::<Vec<_>>() as &[Option<DateTime<Utc>>],
        &people.iter().map(|p| p.created_at).collect::<Vec<_>>()
    )
    .execute(&mut *tx)
    .await
    .map_err(err)?;
    let (mg, mu): (Vec<Uuid>, Vec<Uuid>) = people.iter().flat_map(|p| p.groups.iter().map(move |g| (*g, p.id))).unzip();
    sqlx::query!("INSERT INTO memberships (group_id, user_id) SELECT * FROM UNNEST($1::uuid[], $2::uuid[])", &mg, &mu)
        .execute(&mut *tx)
        .await
        .map_err(err)?;

    // ---- apps (ids first: policies reference them)
    let app_ids: Vec<Uuid> = APPS.iter().map(|_| Uuid::now_v7()).collect();
    let aid: HashMap<&str, Uuid> = APPS.iter().zip(&app_ids).map(|(a, id)| (a.0, *id)).collect();

    // ---- policies
    let all_countries = vec!["US".to_string(), "GB".to_string(), "DE".to_string()];
    let block_high = rule("Block high-risk sign-ins", vec![cond(Field::Risk, Op::Gte, vec!["high".into()])], Action::deny());
    let contractors_off = rule(
        "Contractors off-network need MFA",
        vec![cond(Field::Group, Op::AnyOf, vec![s(gid["Contractors"])]), cond(Field::Zone, Op::NotIn, vec![s(office), s(vpn)])],
        Action::mfa(FactorReq::Any, None),
    );
    let code_mfa = rule(
        "Code Hosting MFA every 12 h",
        vec![cond(Field::App, Op::AnyOf, vec![s(aid["Code Hosting"])])],
        Action::mfa(FactorReq::Any, Some(12)),
    );
    let mobile = rule(
        "Mobile outside the office",
        vec![cond(Field::Platform, Op::In, vec!["ios".into(), "android".into()]), cond(Field::Zone, Op::NotIn, vec![s(office)])],
        Action::mfa(FactorReq::Totp, Some(24)),
    );
    let std_versions = vec![
        RuleSet { rules: vec![], default_action: Action::allow() },
        RuleSet { rules: vec![block_high.clone(), contractors_off.clone(), code_mfa.clone()], default_action: Action::allow() },
        RuleSet {
            rules: vec![block_high.clone(), contractors_off.clone(), code_mfa.clone(), mobile.clone()],
            default_action: Action::allow(),
        },
    ];
    let mut mobile_off = mobile.clone();
    mobile_off.enabled = false;
    let geo = rule("Block unexpected countries", vec![cond(Field::Country, Op::NotIn, all_countries)], Action::deny());
    let mut contractors_block = contractors_off.clone();
    contractors_block.name = "Contractors off-network blocked".into();
    contractors_block.action = Action::deny();
    let crm_mfa = rule(
        "CRM MFA every 24 h",
        vec![cond(Field::App, Op::AnyOf, vec![s(aid["CRM"])])],
        Action::mfa(FactorReq::Any, Some(24)),
    );
    let std_draft = RuleSet {
        rules: vec![block_high.clone(), geo, contractors_block, code_mfa.clone(), crm_mfa, mobile_off],
        default_action: Action::allow(),
    };

    let sens_rules = vec![
        rule("Block high-risk sign-ins", vec![cond(Field::Risk, Op::Gte, vec!["high".into()])], Action::deny()),
        rule("No contractors", vec![cond(Field::Group, Op::AnyOf, vec![s(gid["Contractors"])])], Action::deny()),
        rule(
            "Admin Tools only from office or VPN",
            vec![cond(Field::App, Op::AnyOf, vec![s(aid["Admin Tools"])]), cond(Field::Zone, Op::NotIn, vec![s(office), s(vpn)])],
            Action::deny(),
        ),
        rule(
            "Finance on-network every 8 h",
            vec![cond(Field::Group, Op::AnyOf, vec![s(gid["Finance"])]), cond(Field::Zone, Op::In, vec![s(office), s(vpn)])],
            Action::mfa(FactorReq::Any, Some(8)),
        ),
        rule("Medium risk needs WebAuthn", vec![cond(Field::Risk, Op::Gte, vec!["medium".into()])], Action::mfa(FactorReq::Webauthn, None)),
    ];
    let sens_versions = vec![
        RuleSet { rules: vec![], default_action: Action::mfa(FactorReq::Any, None) },
        RuleSet { rules: sens_rules, default_action: Action::mfa(FactorReq::Any, None) },
    ];
    let policies = [("Standard access", Uuid::now_v7(), std_versions), ("Sensitive data", Uuid::now_v7(), sens_versions)];
    let admin_id = people[0].id;
    for (name, pid, versions) in &policies {
        sqlx::query!(
            "INSERT INTO policies (id, name, published_version, created_at, updated_at) VALUES ($1, $2, $3, $4, $5)",
            pid,
            name,
            versions.len() as i32,
            now - Duration::days(60),
            now - Duration::days(3)
        )
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        for (i, v) in versions.iter().enumerate() {
            let changes = if i == 0 { vec![] } else { diff(&versions[i - 1], v) };
            let summary = if i == 0 {
                "Policy created".to_string()
            } else {
                changes.iter().map(|c| c.summary.as_str()).collect::<Vec<_>>().join("; ")
            };
            let at = now - Duration::days(60 - 25 * i as i64);
            sqlx::query!(
                r#"INSERT INTO policy_versions (policy_id, version, rules, default_action, summary, change_count, published_by, published_at)
                   VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
                pid,
                i as i32 + 1,
                serde_json::to_value(&v.rules).map_err(err)?,
                serde_json::to_value(&v.default_action).map_err(err)?,
                summary,
                changes.len() as i32,
                admin_id,
                at
            )
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        }
    }
    let std_id = policies[0].1;
    sqlx::query!(
        r#"INSERT INTO policy_drafts (policy_id, based_on_version, revision, rules, default_action, updated_by, updated_at)
           VALUES ($1, 3, 3, $2, $3, $4, $5)"#,
        std_id,
        serde_json::to_value(&std_draft.rules).map_err(err)?,
        serde_json::to_value(&std_draft.default_action).map_err(err)?,
        admin_id,
        now - Duration::hours(5)
    )
    .execute(&mut *tx)
    .await
    .map_err(err)?;

    // ---- apps + assignments
    let mut app_groups: Vec<(Uuid, Uuid)> = Vec::new();
    for (a, id) in APPS.iter().zip(&app_ids) {
        for g in a.3 {
            if *g == "*" {
                app_groups.extend(group_ids.iter().map(|gid| (*id, *gid)));
            } else {
                app_groups.push((*id, gid[g]));
            }
        }
    }
    sqlx::query!(
        r#"INSERT INTO apps (id, display_name, client_id, client_secret_hash, redirect_uris, policy_id, created_at, updated_at)
           SELECT a.id, a.name, a.cid, a.hash, ARRAY[a.uri], a.pid, a.at, a.at
           FROM UNNEST($1::uuid[], $2::text[], $3::text[], $4::bytea[], $5::text[], $6::uuid[], $7::timestamptz[])
                AS a(id, name, cid, hash, uri, pid, at)"#,
        &app_ids,
        &APPS.iter().map(|a| a.0.to_string()).collect::<Vec<_>>(),
        &APPS.iter().map(|_| format!("lnt_{}", crate::crypto::random_base62(10))).collect::<Vec<_>>(),
        &APPS.iter().map(|_| sha256(random_token().as_bytes())).collect::<Vec<_>>(),
        &APPS.iter().map(|a| format!("https://{}.apps.example.com/oidc/callback", a.1)).collect::<Vec<_>>(),
        &APPS.iter().map(|a| policies[a.2].1).collect::<Vec<_>>(),
        &APPS.iter().map(|_| now - Duration::days(58)).collect::<Vec<_>>()
    )
    .execute(&mut *tx)
    .await
    .map_err(err)?;
    let (ag_a, ag_g): (Vec<Uuid>, Vec<Uuid>) = app_groups.iter().copied().unzip();
    sqlx::query!("INSERT INTO app_groups (app_id, group_id) SELECT * FROM UNNEST($1::uuid[], $2::uuid[])", &ag_a, &ag_g)
        .execute(&mut *tx)
        .await
        .map_err(err)?;

    // ---- sign-in audit events, evaluated by the engine against each app's published version
    let mut names = Names::default();
    for (g, id) in GROUPS.iter().zip(&group_ids) {
        names.groups.insert(*id, g.name.into());
    }
    for (a, id) in APPS.iter().zip(&app_ids) {
        names.apps.insert(*id, a.0.into());
    }
    names.zones.insert(office, "Office HQ".into());
    names.zones.insert(vpn, "VPN".into());
    names.zones.insert(anywhere, "Anywhere".into());
    let app_refs: Vec<AppRef> = app_ids
        .iter()
        .map(|id| AppRef { id: *id, group_ids: app_groups.iter().filter(|(a, _)| a == id).map(|(_, g)| *g).collect() })
        .collect();
    let subjects: Vec<Subject> = people
        .iter()
        .map(|p| Subject {
            id: p.id,
            display_name: p.name.clone(),
            active: p.active,
            country: p.country.into(),
            group_ids: p.groups.clone(),
            totp: p.totp,
            webauthn: p.webauthn,
        })
        .collect();
    let published: Vec<(Uuid, i32, &RuleSet)> = policies
        .iter()
        .filter_map(|(_, id, v)| v.last().map(|last| (*id, v.len() as i32, last)))
        .collect();
    let platforms = [(Platform::Windows, 40u32), (Platform::Macos, 30), (Platform::Ios, 12), (Platform::Android, 8), (Platform::Linux, 8), (Platform::Other, 2)];
    let risks = [(Risk::Low, 85u32), (Risk::Medium, 12), (Risk::High, 3)];
    let zones = [(0u8, 45u32), (1, 25), (2, 30)];
    let travel = ["FR", "NL", "BR", "IN", "SG"];
    let uas = [
        (Platform::Windows, "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/130.0 Safari/537.36"),
        (Platform::Macos, "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_6) AppleWebKit/605.1.15 Version/18.0 Safari/605.1.15"),
        (Platform::Ios, "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148"),
        (Platform::Android, "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 Chrome/130.0 Mobile Safari/537.36"),
        (Platform::Linux, "Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0"),
        (Platform::Other, "lintel-cli/1.0"),
    ];

    let mut ev: Vec<SeedEvent> = Vec::with_capacity(EVENTS);
    while ev.len() < EVENTS {
        let at = now - Duration::seconds(rng.gen_range(30..14 * 86_400));
        let business = (8..19).contains(&at.hour());
        if !business && rng.gen_bool(0.7) {
            continue;
        }
        let ui = rng.gen_range(1..subjects.len());
        let u = &subjects[ui];
        let assigned: Vec<usize> = (0..app_refs.len()).filter(|i| app_refs[*i].group_ids.iter().any(|g| u.group_ids.contains(g))).collect();
        let ai = if assigned.is_empty() || rng.gen_bool(0.05) { rng.gen_range(0..app_refs.len()) } else { assigned[rng.gen_range(0..assigned.len())] };
        let app = &app_refs[ai];
        let (pid, pver, set) = published[APPS[ai].2];
        let zone_kind = *pick(&mut rng, &zones);
        let (zone_id, ip) = match zone_kind {
            0 => (office, format!("198.51.100.{}", rng.gen_range(2..250))),
            1 => (vpn, format!("10.8.{}.{}", rng.gen_range(0..16), rng.gen_range(2..250))),
            _ => (anywhere, format!("192.0.2.{}", rng.gen_range(2..250))),
        };
        let platform = *pick(&mut rng, &platforms);
        let risk = *pick(&mut rng, &risks);
        let country = if rng.gen_bool(0.06) { travel[rng.gen_range(0..travel.len())].to_string() } else { u.country.clone() };
        let ctx = Context { zone_id, country: country.clone(), platform, risk };
        let (d, trace) = evaluate(set, u, app, &ctx, &names);
        let ua = uas.iter().find(|(p, _)| *p == platform).map(|(_, s)| *s).unwrap_or("");
        let context = serde_json::json!({
            "ip": ip, "zone_id": zone_id, "zone_name": names.zones.get(&zone_id), "country": country,
            "platform": platform, "risk": risk, "user_agent": ua,
        });
        ev.push((
            at,
            u.id,
            app.id,
            pid,
            pver,
            d.outcome.as_str().into(),
            d.reason.as_str().into(),
            d.matched_rule_id,
            d.matched_rule_name,
            context,
            serde_json::to_value(&trace).map_err(err)?,
        ));
    }
    ev.sort_by_key(|e| e.0);
    for chunk in ev.chunks(500) {
        sqlx::query!(
            r#"INSERT INTO audit_events (id, occurred_at, type, action, user_id, app_id, policy_id, policy_version, outcome, reason,
                                         matched_rule_id, matched_rule_name, context, trace)
               SELECT e.id, e.at, 'signin', 'signin', e.uid, e.aid, e.pid, e.pver, e.outcome, e.reason, e.rid, e.rname, e.ctx, e.trace
               FROM UNNEST($1::uuid[], $2::timestamptz[], $3::uuid[], $4::uuid[], $5::uuid[], $6::int4[], $7::text[], $8::text[],
                           $9::uuid[], $10::text[], $11::jsonb[], $12::jsonb[])
                    AS e(id, at, uid, aid, pid, pver, outcome, reason, rid, rname, ctx, trace)"#,
            &chunk.iter().map(|e| v7_at(e.0)).collect::<Vec<_>>(),
            &chunk.iter().map(|e| e.0).collect::<Vec<_>>(),
            &chunk.iter().map(|e| e.1).collect::<Vec<_>>(),
            &chunk.iter().map(|e| e.2).collect::<Vec<_>>(),
            &chunk.iter().map(|e| e.3).collect::<Vec<_>>(),
            &chunk.iter().map(|e| e.4).collect::<Vec<_>>(),
            &chunk.iter().map(|e| e.5.clone()).collect::<Vec<_>>(),
            &chunk.iter().map(|e| e.6.clone()).collect::<Vec<_>>(),
            &chunk.iter().map(|e| e.7).collect::<Vec<_>>() as &[Option<Uuid>],
            &chunk.iter().map(|e| e.8.clone()).collect::<Vec<_>>() as &[Option<String>],
            &chunk.iter().map(|e| e.9.clone()).collect::<Vec<_>>(),
            &chunk.iter().map(|e| e.10.clone()).collect::<Vec<_>>()
        )
        .execute(&mut *tx)
        .await
        .map_err(err)?;
    }
    sqlx::query!(
        r#"UPDATE users u SET last_signin_at = x.m
           FROM (SELECT user_id, max(occurred_at) AS m FROM audit_events WHERE type = 'signin' GROUP BY user_id) x
           WHERE u.id = x.user_id"#
    )
    .execute(&mut *tx)
    .await
    .map_err(err)?;
    tx.commit().await.map_err(err)?;
    Ok(true)
}
