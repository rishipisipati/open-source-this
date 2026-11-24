//! The call: tickets, WebSocket upgrade checks, a full sim call over a real socket (greeting,
//! typed turn, barge-in, audio turn, hangup, receipt), and G8: every end cause in ws-protocol
//! section 6 wipes, sends `wiped` last (when the socket is open), empties the registry and counts
//! the wipe. G5 (LLM cache dropped) runs against a fake Ollama.

mod common;

use std::sync::atomic::Ordering;
use std::time::Duration;

use common::fakes::{self, Fake, MODEL, REPLY};
use common::ws::{connect_raw, open, silence_frames, ticket, tone_frames, wait_no_calls, Call};
use common::{expect, TestApp, ORIGIN};
use serde_json::{json, Value};
use zeromemory_api::config::EngineMode;
use zeromemory_api::domain::wipe::EndReason;
use zeromemory_api::engine::sim::{scripted_reply, STT_PHRASES};

fn is_final_agent(e: &Value, utt: u64) -> bool {
    e["type"] == "caption" && e["role"] == "agent" && e["final"] == true && e["utterance_id"] == utt
}

fn is_state(e: &Value, s: &str) -> bool {
    e["type"] == "state" && e["state"] == s
}

fn check_frames(c: &Call, utt: u32) {
    let f: Vec<_> = c.frames.iter().filter(|f| f.utt == utt).collect();
    assert!(!f.is_empty(), "no audio for utterance {utt}");
    for (i, fr) in f.iter().enumerate() {
        assert_eq!(fr.version, 1);
        assert_eq!(fr.seq as usize, i, "seq has no gaps");
        assert_eq!(fr.flags & 1 == 1, i == f.len() - 1, "only the last chunk has bit0");
        assert!(fr.samples > 0 && fr.samples <= 960);
    }
    assert_eq!(f[0].flags & 2, 2, "first chunk starts a sentence");
    assert_eq!(f[0].sentence, 0);
}

async fn wiped(c: &mut Call) -> (Value, Option<u16>) {
    let code = c.until_closed().await;
    let last = c.last_event().clone();
    assert_eq!(last["type"], "wiped", "wiped is the last message: {:?}", c.types());
    let n = c.events.len();
    assert!(n >= 2 && is_state(&c.events[n - 2], "wiping"), "state wiping right before the receipt: {:?}", c.types());
    (last, code)
}

#[tokio::test]
async fn full_sim_call_with_barge_in_and_receipt() {
    let app = TestApp::authed().await;
    let addr = app.serve().await;
    let pid = app.persona_id("Brother Null").await;
    let mut c = open(&app, addr, pid).await;
    let ready = c.events.last().cloned().unwrap_or_default();
    assert_eq!(ready["persona"]["name"], "Brother Null");
    assert_eq!(ready["mode"], "sim");
    assert_eq!(ready["limits"]["say_max_chars"], 500);

    // Greeting (utterance 1): spoken, captioned, then `played` -> listening.
    let g = c.wait_for(|e| is_final_agent(e, 1)).await;
    assert!(g["text"].as_str().unwrap_or("").starts_with("Welcome."));
    assert_eq!(g["sentence_ends"].as_array().map(Vec::len), Some(2));
    check_frames(&c, 1);
    c.send(json!({"type": "played", "utterance_id": 1})).await;
    c.wait_for(|e| is_state(e, "listening")).await;

    // Typed turn (user 1 -> agent 2), then barge-in by voice while the agent speaks.
    c.send(json!({"type": "say", "text": "a typed canary"})).await;
    let u = c.wait_for(|e| e["type"] == "caption" && e["role"] == "user").await;
    assert_eq!((u["utterance_id"].as_u64(), u["final"].as_bool()), (Some(1), Some(true)));
    c.wait_for(|e| is_state(e, "speaking") && e["utterance_id"] == 2).await;
    let m = c.wait_for(|e| e["type"] == "metrics").await;
    assert_eq!(m["turn"], 1);
    c.send(json!({"type": "say", "text": "too soon"})).await;
    let rl = c.wait_for(|e| e["type"] == "error").await;
    assert_eq!((rl["code"].as_str(), rl["fatal"].as_bool()), (Some("rate_limited"), Some(false)));
    c.send_pcm(&tone_frames(25)).await;
    let i = c.wait_for(|e| is_state(e, "interrupted")).await;
    assert_eq!(i["utterance_id"], 2);
    let cut = c.events.iter().rev().find(|e| is_final_agent(e, 2)).cloned().unwrap_or_default();
    assert_eq!(cut["interrupted"], true, "the last final agent caption is marked interrupted");
    c.wait_for(|e| is_state(e, "listening")).await;

    // The interrupting speech continues and becomes user utterance 2 (sim STT phrase 0).
    c.send_pcm(&tone_frames(45)).await;
    c.send_pcm(&silence_frames(35)).await;
    let u2 = c.wait_for(|e| e["type"] == "caption" && e["role"] == "user" && e["final"] == true).await;
    assert_eq!(u2["utterance_id"], 2);
    assert_eq!(u2["text"], STT_PHRASES[0]);
    let partial = c.events.iter().any(|e| e["type"] == "caption" && e["role"] == "user" && e["final"] == false);
    assert!(partial, "sim sends one partial user caption mid-utterance");
    assert!(c.events.iter().any(|e| e["type"] == "vad" && e["speech"] == true));
    let a3 = c.wait_for(|e| is_final_agent(e, 3)).await;
    assert_eq!(a3["text"], scripted_reply("Brother Null", 2));
    assert_eq!(a3["interrupted"], false);
    check_frames(&c, 3);
    c.send(json!({"type": "played", "utterance_id": 3})).await;
    c.wait_for(|e| is_state(e, "listening")).await;
    c.send(json!({"type": "bogus"})).await;
    let bad = c.wait_for(|e| e["type"] == "error").await;
    assert_eq!(bad["code"], "bad_message");

    c.send(json!({"type": "hangup"})).await;
    let (r, code) = wiped(&mut c).await;
    assert_eq!(code, Some(1000));
    assert_eq!(r["reason"], "hangup");
    assert_eq!(r["turns"], 2);
    assert_eq!(r["model_cache"], "sim");
    let zeroed = r["audio_bytes_zeroed"].as_u64().unwrap_or(0) as usize;
    assert!(zeroed >= c.sent_audio_bytes + c.audio_bytes(None), "{zeroed}");
    assert!(r["context_tokens_dropped"].as_u64().unwrap_or(0) > 50);
    assert!(r["duration_ms"].as_u64().is_some());

    let v = app.get("/api/vow").await;
    expect("GET", "/api/vow", &v, 200);
    assert_eq!(v.body["active_calls"], 0);
    assert_eq!(v.body["wipes_since_boot"], 1);
}

#[tokio::test]
async fn audio_bytes_zeroed_is_bytes_in_plus_out() {
    let app = TestApp::authed().await;
    let addr = app.serve().await;
    let voice = app.get("/api/voices").await.body["items"][0]["id"].as_i64().unwrap_or(1);
    let p = app
        .post(
            "/api/personas",
            json!({"name": "Quiet", "system_prompt": "Be brief.", "model": "sim", "voice_id": voice, "greeting": ""}),
        )
        .await;
    expect("POST", "/api/personas", &p, 201);
    let mut c = open(&app, addr, p.body["id"].as_i64().unwrap_or(0)).await;
    c.wait_for(|e| is_state(e, "listening")).await;
    c.send_pcm(&silence_frames(10)).await;
    c.send(json!({"type": "say", "text": "hello"})).await;
    c.wait_for(|e| is_final_agent(e, 2)).await;
    check_frames(&c, 2);
    c.send(json!({"type": "hangup"})).await;
    let (r, _) = wiped(&mut c).await;
    assert_eq!(r["audio_bytes_zeroed"].as_u64(), Some((6400 + c.audio_bytes(None)) as u64));
    assert_eq!(r["turns"], 1);
}

#[tokio::test]
async fn ticket_errors_and_admission() {
    let app = TestApp::authed().await;
    let addr = app.serve().await;
    let pid = app.persona_id("Sister Lethe").await;
    let r = app.post("/api/calls/tickets", json!({"persona_id": 99_999})).await;
    expect("POST", "/api/calls/tickets", &r, 404);
    let r = app.post("/api/calls/tickets", json!({"persona_id": "one"})).await;
    expect("POST", "/api/calls/tickets", &r, 422);
    let anon = TestApp { cookie: None, ..app.clone() };
    let r = anon.post("/api/calls/tickets", json!({"persona_id": pid})).await;
    expect("POST", "/api/calls/tickets", &r, 401);

    // Two tickets minted before either call opens: the second upgrade hits the race re-check.
    let t1 = ticket(&app, pid).await;
    let t2 = ticket(&app, pid).await;
    assert_eq!(t1["ttl_ms"], 30000);
    assert!(t1["ws_path"].as_str().unwrap_or("").starts_with("/api/calls/ws?ticket="));
    let mut c = connect_raw(addr, t1["ws_path"].as_str().unwrap_or(""), Some(ORIGIN), app.cookie.as_deref()).await.expect("first");
    c.next_event().await;
    let second = connect_raw(addr, t2["ws_path"].as_str().unwrap_or(""), Some(ORIGIN), app.cookie.as_deref()).await;
    assert_eq!(second.err(), Some(409), "one call per user, re-checked at upgrade");
    let r = app.post("/api/calls/tickets", json!({"persona_id": pid})).await;
    expect("POST", "/api/calls/tickets", &r, 409);
    assert!(r.body["type"].as_str().unwrap_or("").ends_with("/call-active"));
    // Single use: the consumed ticket cannot open another socket.
    let reuse = connect_raw(addr, t1["ws_path"].as_str().unwrap_or(""), Some(ORIGIN), app.cookie.as_deref()).await;
    assert_eq!(reuse.err(), Some(401));
    c.send(json!({"type": "hangup"})).await;
    assert_eq!(c.until_closed().await, Some(1000));
    wait_no_calls(&app).await;
}

#[tokio::test]
async fn upgrade_checks_origin_cookie_ticket_in_order() {
    let app = TestApp::authed().await;
    let addr = app.serve().await;
    let pid = app.persona_id("Night Shift").await;
    let t = ticket(&app, pid).await;
    let path = t["ws_path"].as_str().unwrap_or("").to_string();
    let cookie = app.cookie.as_deref();
    assert_eq!(connect_raw(addr, &path, Some("https://evil.example"), cookie).await.err(), Some(403));
    assert_eq!(connect_raw(addr, &path, None, cookie).await.err(), Some(403));
    assert_eq!(connect_raw(addr, &path, Some(ORIGIN), None).await.err(), Some(401));
    assert_eq!(connect_raw(addr, "/api/calls/ws?ticket=nope", Some(ORIGIN), cookie).await.err(), Some(401));
    // Another user's ticket is bound to their session.
    let other = app.second_user("second@zeromemory.dev").await;
    let other_pid = other
        .post("/api/personas", json!({"name": "Theirs", "system_prompt": "x", "model": "sim", "voice_id": 1}))
        .await
        .body["id"]
        .as_i64()
        .unwrap_or(0);
    let theirs = ticket(&other, other_pid).await;
    let p2 = theirs["ws_path"].as_str().unwrap_or("");
    assert_eq!(connect_raw(addr, p2, Some(ORIGIN), cookie).await.err(), Some(401));
    // The original ticket was never consumed by the refused attempts above (origin/cookie fail first).
    let mut c = connect_raw(addr, &path, Some(ORIGIN), cookie).await.expect("valid upgrade");
    c.next_event().await;
    c.send(json!({"type": "hangup"})).await;
    c.until_closed().await;
}

#[tokio::test]
async fn at_capacity_and_engine_unavailable_are_503() {
    let app = TestApp::with_config(|c| c.max_calls = 1).await;
    let mut app = app;
    app.login().await;
    let addr = app.serve().await;
    let mut c = open(&app, addr, app.persona_id("Brother Null").await).await;
    let other = app.second_user("busy@zeromemory.dev").await;
    let pid = other.post("/api/personas", json!({"name": "B", "system_prompt": "x", "model": "sim", "voice_id": 2})).await;
    let r = other.post("/api/calls/tickets", json!({"persona_id": pid.body["id"]})).await;
    expect("POST", "/api/calls/tickets", &r, 503);
    assert!(r.body["type"].as_str().unwrap_or("").ends_with("/at-capacity"));
    c.send(json!({"type": "hangup"})).await;
    c.until_closed().await;
    wait_no_calls(&app).await;
    // Local mode with nothing listening on the engine URLs.
    app.put("/api/engines/mode", json!({"mode": "local"})).await;
    let r = app.post("/api/calls/tickets", json!({"persona_id": app.persona_id("Brother Null").await})).await;
    expect("POST", "/api/calls/tickets", &r, 503);
    assert!(r.body["type"].as_str().unwrap_or("").ends_with("/engine-unavailable"));
}

// ------------------------------------------------------------------ G8: end causes

async fn expect_end(c: &mut Call, reason: &str, close: u16) -> Value {
    let (r, code) = wiped(c).await;
    assert_eq!(r["reason"], reason);
    assert_eq!(code, Some(close));
    r
}

async fn sim_app(f: impl FnOnce(&mut zeromemory_api::Config)) -> (TestApp, std::net::SocketAddr) {
    let mut app = TestApp::with_config(f).await;
    app.login().await;
    let addr = app.serve().await;
    (app, addr)
}

#[tokio::test]
async fn idle_timeout_wipes_with_4000() {
    let (app, addr) = sim_app(|c| c.idle_ms = 400).await;
    let mut c = open(&app, addr, app.persona_id("Sister Lethe").await).await;
    c.send(json!({"type": "mute"})).await; // muted time counts toward idle
    let r = expect_end(&mut c, "idle_timeout", 4000).await;
    assert_eq!(r["turns"], 0);
    assert_eq!(wait_no_calls(&app).await, 1);
}

#[tokio::test]
async fn max_duration_wipes_with_4001() {
    let (app, addr) = sim_app(|c| c.max_call_ms = 500).await;
    let mut c = open(&app, addr, app.persona_id("The Examiner").await).await;
    expect_end(&mut c, "max_duration", 4001).await;
    assert_eq!(wait_no_calls(&app).await, 1);
}

#[tokio::test]
async fn logout_ends_the_call_with_4003() {
    let (app, addr) = sim_app(|_| {}).await;
    let mut c = open(&app, addr, app.persona_id("Night Shift").await).await;
    let out = app.call(axum::http::Method::POST, "/api/auth/logout", None).await;
    assert_eq!(out.status, 204);
    expect_end(&mut c, "session_ended", 4003).await;
    assert_eq!(app.state.hub.active(), 0);
}

#[tokio::test]
async fn server_shutdown_wipes_with_1001() {
    let (app, addr) = sim_app(|_| {}).await;
    let mut c = open(&app, addr, app.persona_id("Brother Null").await).await;
    c.send(json!({"type": "say", "text": "hello"})).await;
    c.wait_for(|e| is_state(e, "thinking")).await;
    app.state.hub.end_all(EndReason::ServerShutdown);
    expect_end(&mut c, "server_shutdown", 1001).await;
    assert!(app.state.hub.wait_empty(Duration::from_secs(2)).await);
    assert_eq!(app.state.hub.wipes_since_boot(), 1);
}

#[tokio::test]
async fn socket_drop_wipes_without_receipt() {
    let (app, addr) = sim_app(|_| {}).await;
    let mut c = open(&app, addr, app.persona_id("Brother Null").await).await;
    c.send(json!({"type": "say", "text": "hello"})).await;
    c.wait_for(|e| is_state(e, "speaking")).await;
    drop(c);
    assert_eq!(wait_no_calls(&app).await, 1);
}

#[tokio::test]
async fn protocol_violations_close_1008_and_1009() {
    let (app, addr) = sim_app(|c| c.start_timeout_ms = 300).await;
    let pid = app.persona_id("Brother Null").await;
    // No `start` in time.
    let t = ticket(&app, pid).await;
    let mut c = connect_raw(addr, t["ws_path"].as_str().unwrap_or(""), Some(ORIGIN), app.cookie.as_deref()).await.expect("up");
    assert_eq!(c.until_closed().await, Some(1008));
    assert!(c.events.iter().all(|e| e["type"] != "wiped"));
    wait_no_calls(&app).await;
    // Unparsable JSON.
    let mut c = open(&app, addr, pid).await;
    c.send_text("{not json").await;
    assert_eq!(c.until_closed().await, Some(1008));
    wait_no_calls(&app).await;
    // Text frame over 4 KiB.
    let mut c = open(&app, addr, pid).await;
    c.send_text(&format!("{{\"type\":\"say\",\"text\":\"{}\"}}", "x".repeat(5000))).await;
    assert_eq!(c.until_closed().await, Some(1009));
    assert_eq!(wait_no_calls(&app).await, 3);
}

// ------------------------------------------------------------------ local mode + G5

async fn local_app(f: impl FnOnce(&mut zeromemory_api::Config)) -> (TestApp, std::net::SocketAddr, Fake) {
    let fake = fakes::start().await;
    let url = fake.url.clone();
    let mut app = TestApp::with_config(move |c| {
        c.engine_mode = EngineMode::Local;
        c.ollama_url = url.clone();
        c.voice_engine_url = url;
        f(c);
    })
    .await;
    app.login().await;
    let addr = app.serve().await;
    (app, addr, fake)
}

#[tokio::test]
async fn ticket_waits_for_voice_engine_warm_up() {
    let (app, _addr, fake) = local_app(|_| {}).await;
    let pid = app.persona_id("Sister Lethe").await;
    fake.state.warming.store(true, std::sync::atomic::Ordering::SeqCst);
    let r = app.post("/api/calls/tickets", json!({"persona_id": pid})).await;
    expect("POST", "/api/calls/tickets", &r, 503);
    assert!(r.body["detail"].as_str().unwrap_or("").contains("still loading"));
    fake.state.warming.store(false, std::sync::atomic::Ordering::SeqCst);
    let r = app.post("/api/calls/tickets", json!({"persona_id": pid})).await;
    expect("POST", "/api/calls/tickets", &r, 201);
}

#[tokio::test]
async fn local_call_streams_ollama_and_unloads_on_hangup() {
    let (app, addr, fake) = local_app(|_| {}).await;
    let mut c = open(&app, addr, app.persona_id("Sister Lethe").await).await;
    assert_eq!(c.events.last().map(|e| e["mode"].clone()), Some(json!("local")));
    c.wait_for(|e| is_final_agent(e, 1)).await;
    c.send(json!({"type": "say", "text": "hello"})).await;
    let a = c.wait_for(|e| is_final_agent(e, 2)).await;
    assert_eq!(a["text"], REPLY);
    assert_eq!(a["sentence_ends"].as_array().map(Vec::len), Some(2));
    check_frames(&c, 2);
    assert!(fake.state.unloads().is_empty(), "no unload while the call is open");
    c.send(json!({"type": "hangup"})).await;
    let (r, _) = wiped(&mut c).await;
    assert_eq!(r["model_cache"], "unloaded");
    assert_eq!(fake.state.unloads(), vec![(MODEL.to_string(), 0)]);
    // Only the greeting (persona configuration) may be cached by the voice engine; replies never.
    let calls = fake.state.tts_calls.lock().map(|v| v.clone()).unwrap_or_default();
    assert!(calls.iter().any(|(cache, _)| *cache), "greeting sentences are cacheable");
    for (cache, text) in &calls {
        if REPLY.contains(text.trim()) {
            assert!(!cache, "a model reply must never be cached: {text}");
        }
    }
}

#[tokio::test]
async fn unload_after_socket_drop_and_idle_timeout() {
    let (app, addr, fake) = local_app(|c| c.idle_ms = 600).await;
    let c = open(&app, addr, app.persona_id("Sister Lethe").await).await;
    drop(c);
    wait_no_calls(&app).await;
    assert_eq!(fake.state.unloads().len(), 1, "socket drop unloads");
    let mut c = open(&app, addr, app.persona_id("Sister Lethe").await).await;
    let r = expect_end(&mut c, "idle_timeout", 4000).await;
    assert_eq!(r["model_cache"], "unloaded");
    assert_eq!(fake.state.unloads().len(), 2, "idle timeout unloads");
}

#[tokio::test]
async fn unload_is_deferred_while_another_call_uses_the_model() {
    let (app, addr, fake) = local_app(|_| {}).await;
    let other = app.second_user("two@zeromemory.dev").await;
    let p2 = other
        .post("/api/personas", json!({"name": "Other", "system_prompt": "x", "model": MODEL, "voice_id": 2, "greeting": ""}))
        .await;
    let mut a = open(&app, addr, app.persona_id("Sister Lethe").await).await;
    let mut b = open(&other, addr, p2.body["id"].as_i64().unwrap_or(0)).await;
    a.send(json!({"type": "hangup"})).await;
    let (ra, _) = wiped(&mut a).await;
    assert_eq!(ra["model_cache"], "deferred");
    assert!(fake.state.unloads().is_empty());
    b.send(json!({"type": "hangup"})).await;
    let (rb, _) = wiped(&mut b).await;
    assert_eq!(rb["model_cache"], "unloaded");
    assert_eq!(fake.state.unloads().len(), 1);
}

#[tokio::test]
async fn kept_and_not_supported_receipts() {
    let (app, addr, fake) = local_app(|c| c.wipe_unloads_model = false).await;
    let mut c = open(&app, addr, app.persona_id("Sister Lethe").await).await;
    c.send(json!({"type": "hangup"})).await;
    assert_eq!(wiped(&mut c).await.0["model_cache"], "kept");
    assert!(fake.state.unloads().is_empty());

    let (app, addr, fake) = local_app(|_| {}).await;
    fake.state.fail_unload.store(true, Ordering::SeqCst);
    let mut c = open(&app, addr, app.persona_id("Sister Lethe").await).await;
    c.send(json!({"type": "hangup"})).await;
    assert_eq!(wiped(&mut c).await.0["model_cache"], "not_supported");
}

#[tokio::test]
async fn engine_failure_wipes_with_4002() {
    let (app, addr, fake) = local_app(|_| {}).await;
    fake.state.fail_chat.store(true, Ordering::SeqCst);
    let mut c = open(&app, addr, app.persona_id("Sister Lethe").await).await;
    c.send(json!({"type": "say", "text": "hello"})).await;
    let e = c.wait_for(|e| e["type"] == "error").await;
    assert_eq!((e["code"].as_str(), e["fatal"].as_bool()), (Some("llm_failed"), Some(true)));
    let r = expect_end(&mut c, "engine_failure", 4002).await;
    assert_eq!(r["model_cache"], "unloaded");
    assert_eq!(fake.state.chats.load(Ordering::SeqCst), 2, "one retry before failing");
}
