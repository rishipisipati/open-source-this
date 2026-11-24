//! Amnesia guarantees G1, G2, G6, G7 (ADR section 6). G3 lives in privacy_logs.rs (own binary,
//! global subscriber); G4 in call/actor.rs unit tests + calls.rs; G5 and G8 in calls.rs.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::ws::{open, silence_frames, tone_frames};
use common::{expect, TestApp};
use serde_json::json;
use sqlx::PgPool;
use zeromemory_api::domain::vow::{COLUMNS, TABLES};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

/// The allowlists as written in the header of handoff/arch/schema.sql (the frozen source).
fn schema_sql_allowlists() -> (BTreeSet<String>, BTreeMap<String, BTreeSet<String>>) {
    let text = std::fs::read_to_string(format!("{ROOT}/handoff/arch/schema.sql")).expect("schema.sql");
    let lines: Vec<String> = text.lines().map(|l| l.trim_start_matches("--").trim().to_string()).collect();
    let t = lines.iter().position(|l| l.starts_with("TABLE ALLOWLIST")).expect("table allowlist");
    let ident = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    let list = lines[t + 1..]
        .iter()
        .find(|l| l.contains(',') && l.split(',').all(|x| ident(x.trim())))
        .expect("table list line");
    let tables: BTreeSet<String> = list.split(',').map(|s| s.trim().to_string()).collect();
    let c = lines.iter().position(|l| l.starts_with("COLUMN ALLOWLIST")).expect("column allowlist");
    let mut cols: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut current = String::new();
    for l in &lines[c + 1..] {
        if l.starts_with("Query used") {
            break;
        }
        let body = match l.split_once(':') {
            Some((name, rest)) if !name.contains(' ') => {
                current = name.to_string();
                rest
            }
            _ => l.as_str(),
        };
        cols.entry(current.clone())
            .or_default()
            .extend(body.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string));
    }
    (tables, cols)
}

async fn live_schema(pool: &PgPool) -> (BTreeSet<String>, BTreeMap<String, BTreeSet<String>>) {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_schema::text, table_name::text FROM information_schema.tables
         WHERE table_schema NOT IN ('pg_catalog', 'information_schema')",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let tables = rows.into_iter().map(|(s, t)| if s == "public" { t } else { format!("{s}.{t}") }).collect();
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name::text, column_name::text FROM information_schema.columns
         WHERE table_schema NOT IN ('pg_catalog', 'information_schema')",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut cols: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (t, c) in rows {
        cols.entry(t).or_default().insert(c);
    }
    (tables, cols)
}

#[tokio::test]
async fn g1_tables_and_columns_equal_the_allowlists() {
    let app = TestApp::new().await;
    let (want_t, want_c) = schema_sql_allowlists();
    let (got_t, got_c) = live_schema(&app.pool).await;
    assert_eq!(got_t, want_t, "no table can hold a conversation");
    assert_eq!(got_c, want_c, "no column can hold a conversation");
    // The API's copy (used by The Vow) is the same list.
    let code_t: BTreeSet<String> = TABLES.iter().map(|s| s.to_string()).collect();
    let code_c: BTreeMap<String, BTreeSet<String>> =
        COLUMNS.iter().map(|(t, cs)| (t.to_string(), cs.iter().map(|c| c.to_string()).collect())).collect();
    assert_eq!(code_t, want_t);
    assert_eq!(code_c, want_c);
}

async fn content_hashes(pool: &PgPool) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    for t in ["users", "personas", "voices", "_sqlx_migrations"] {
        // Table names come from the fixed list above, never from input.
        let q = format!("SELECT md5(string_agg(t::text, '|' ORDER BY t::text)) FROM {t} t");
        out.push((t.to_string(), sqlx::query_scalar(&q).fetch_one(pool).await.unwrap()));
    }
    let s: Option<String> = sqlx::query_scalar(
        "SELECT md5(string_agg((token_hash, user_id, created_at, expires_at, user_agent)::text, '|' ORDER BY token_hash)) FROM sessions",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    out.push(("sessions".into(), s));
    out
}

#[tokio::test]
async fn g2_a_call_writes_nothing_to_postgres() {
    let app = TestApp::authed().await;
    let addr = app.serve().await;
    let pid = app.persona_id("The Examiner").await;
    let before = content_hashes(&app.pool).await;
    let mut c = open(&app, addr, pid).await;
    c.send(json!({"type": "say", "text": "write this down please"})).await;
    c.wait_for(|e| e["type"] == "caption" && e["role"] == "agent" && e["final"] == true && e["utterance_id"] == 2).await;
    c.send_pcm(&tone_frames(40)).await;
    c.send_pcm(&silence_frames(35)).await;
    c.wait_for(|e| e["type"] == "caption" && e["role"] == "user" && e["final"] == true && e["utterance_id"] == 2).await;
    c.send(json!({"type": "hangup"})).await;
    c.until_closed().await;
    assert_eq!(c.last_event()["type"], "wiped");
    let after = content_hashes(&app.pool).await;
    assert_eq!(before, after, "every table is byte-identical after a full call");
    let (t, _) = live_schema(&app.pool).await;
    assert_eq!(t, schema_sql_allowlists().0);
    let v = app.get("/api/vow").await;
    expect("GET", "/api/vow", &v, 200);
    assert_eq!(v.body["tables"]["matches"], true);
    assert_eq!(v.body["tables"]["columns_match"], true);
    assert_eq!(v.body["logs"]["request_bodies_logged"], false);
    assert_eq!(v.body["logs"]["query_strings_logged"], false);
    let anon = TestApp { cookie: None, ..app.clone() };
    expect("GET", "/api/vow", &anon.get("/api/vow").await, 401);
}

#[tokio::test]
async fn vow_shows_bytes_resident_for_an_open_call() {
    let app = TestApp::authed().await;
    let addr = app.serve().await;
    let mut c = open(&app, addr, app.persona_id("Night Shift").await).await;
    c.send(json!({"type": "say", "text": "hello"})).await;
    c.wait_for(|e| e["type"] == "resident").await;
    let v = app.get("/api/vow").await;
    expect("GET", "/api/vow", &v, 200);
    assert_eq!(v.body["active_calls"], 1);
    let call = &v.body["calls"][0];
    assert_eq!(call["mine"], true);
    assert!(call["ref"].as_str().unwrap().starts_with("c-"));
    assert!(call["context_bytes"].as_u64().unwrap() > 0);
    assert_eq!(
        call["total_bytes"].as_u64().unwrap(),
        call["audio_bytes"].as_u64().unwrap() + call["context_bytes"].as_u64().unwrap()
    );
    c.send(json!({"type": "hangup"})).await;
    c.until_closed().await;
}

/// G6: nginx never logs query strings or bodies, and the call path has no access log at all.
#[test]
fn g6_nginx_log_policy() {
    let raw = std::fs::read_to_string(format!("{ROOT}/web/nginx.conf")).expect("web/nginx.conf");
    let conf: String = raw.lines().map(|l| l.split('#').next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    let ws = conf.find("location = /api/calls/ws").expect("WS location");
    let block = &conf[ws..ws + conf[ws..].find('}').expect("block end")];
    assert!(block.contains("access_log off"), "no access log for the call path");
    assert!(block.contains("Upgrade") && block.contains("proxy_buffering off"));
    let forbidden = ["request", "request_uri", "args", "query_string", "request_body", "is_args", "uri_query"];
    let mut formats = 0;
    for stmt in conf.split(';') {
        let s = stmt.trim();
        if !s.starts_with("log_format") {
            continue;
        }
        formats += 1;
        for var in s.split('$').skip(1) {
            let name: String = var.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            assert!(!forbidden.contains(&name.as_str()) && !name.starts_with("arg_"), "log_format uses ${name}");
        }
    }
    assert!(formats >= 1, "a privacy log_format is defined");
    for stmt in conf.split(';').map(str::trim).filter(|s| s.starts_with("access_log")) {
        assert!(stmt.contains("off") || stmt.contains("privacy"), "access_log must use the privacy format: {stmt}");
    }
    assert!(conf.contains("microphone=(self)"));
    assert!(conf.contains("client_body_buffer_size 11m") && conf.contains("proxy_request_buffering off"));
}

/// G7: the API never writes files.
#[test]
fn g7_api_source_writes_no_files() {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).expect("dir").flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &mut files);
    assert!(files.len() > 10);
    for f in files {
        let src = std::fs::read_to_string(&f).expect("read");
        for needle in ["fs::write", "File::create", "OpenOptions", "fs::copy", "create_dir"] {
            assert!(!src.contains(needle), "{} contains {needle}", f.display());
        }
    }
}
