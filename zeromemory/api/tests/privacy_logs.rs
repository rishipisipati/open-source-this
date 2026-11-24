//! G3: no utterance text reaches any log. Own test binary: one global subscriber at TRACE for
//! every target (log-crate records from tungstenite/reqwest bridged in), with the API's own
//! clamp policy applied exactly as main.rs does for RUST_LOG=trace. A sim call over a real socket
//! with a `say` canary and audio frames; the captured output must contain none of the canary,
//! the sim STT phrases, the scripted replies, the greeting or the ticket.

mod common;

use std::sync::{Arc, Mutex, OnceLock};

use common::ws::{connect_raw, silence_frames, ticket, tone_frames};
use common::{TestApp, ORIGIN};
use serde_json::json;
use tracing_subscriber::EnvFilter;
use zeromemory_api::engine::sim::all_fixture_strings;

const CANARY: &str = "ZEBRA-CANARY-7731 violet lighthouse";

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Buf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if let Ok(mut v) = self.0.lock() {
            v.extend_from_slice(b);
        }
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn capture() -> &'static Buf {
    static B: OnceLock<Buf> = OnceLock::new();
    B.get_or_init(|| {
        let buf = Buf::default();
        let _ = tracing_log::LogTracer::init();
        let (directives, _) = zeromemory_api::logging::clamp_directives(Some("trace"));
        let w = buf.clone();
        let sub = tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::new(directives))
            .with_writer(move || w.clone())
            .with_ansi(false)
            .finish();
        tracing::subscriber::set_global_default(sub).expect("global subscriber");
        buf
    })
}

#[tokio::test]
async fn g3_no_utterance_text_in_any_log() {
    let buf = capture();
    let app = TestApp::authed().await;
    let addr = app.serve().await;
    let pid = app.persona_id("Brother Null").await;
    let greeting: String = sqlx::query_scalar("SELECT greeting FROM personas WHERE id = $1").bind(pid).fetch_one(&app.pool).await.unwrap();
    let t = ticket(&app, pid).await;
    let raw_ticket = t["ticket"].as_str().unwrap().to_string();
    let mut c = connect_raw(addr, t["ws_path"].as_str().unwrap(), Some(ORIGIN), app.cookie.as_deref()).await.unwrap();
    c.send(json!({"type": "start", "protocol": 1})).await;
    c.wait_for(|e| e["type"] == "caption" && e["role"] == "agent" && e["final"] == true).await;
    c.send(json!({"type": "say", "text": CANARY})).await;
    c.wait_for(|e| e["type"] == "caption" && e["role"] == "agent" && e["final"] == true && e["utterance_id"] == 2).await;
    c.send_pcm(&tone_frames(40)).await; // barge-in, then an audio utterance
    c.send_pcm(&silence_frames(35)).await;
    c.wait_for(|e| e["type"] == "caption" && e["role"] == "agent" && e["final"] == true && e["utterance_id"] == 3).await;
    c.send(json!({"type": "bogus", "text": CANARY})).await;
    c.wait_for(|e| e["type"] == "error").await;
    c.send(json!({"type": "hangup"})).await;
    c.until_closed().await;
    assert_eq!(c.last_event()["type"], "wiped");
    // Let the actor's last log line land.
    common::ws::wait_no_calls(&app).await;

    let out = String::from_utf8_lossy(&buf.0.lock().unwrap()).to_string();
    assert!(out.contains("call_opened") && out.contains("call_wiped"), "capture works: {} bytes", out.len());
    assert!(out.contains("audio_bytes_zeroed"), "counts are logged");
    let mut needles: Vec<String> = vec![CANARY.into(), "ZEBRA-CANARY".into(), hex::encode(CANARY), greeting.clone(), raw_ticket];
    for s in all_fixture_strings() {
        needles.push(s.to_string());
        needles.extend(s.split(['.', '!', '?']).map(str::trim).filter(|p| p.len() >= 12).map(str::to_string));
    }
    needles.extend(greeting.split('.').map(str::trim).filter(|p| p.len() >= 12).map(str::to_string));
    for n in needles {
        assert!(!out.contains(&n), "log output contains conversation content: {n:?}");
    }
}
