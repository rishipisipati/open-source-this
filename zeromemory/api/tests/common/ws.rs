//! WebSocket test client for the call protocol (tokio-tungstenite): opens a call with a ticket,
//! sends control messages and PCM, and records events and agent audio frames.

use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use super::{expect, TestApp, ORIGIN};

#[derive(Debug, Clone)]
pub struct Frame {
    pub version: u8,
    pub flags: u8,
    pub sentence: u16,
    pub utt: u32,
    pub seq: u32,
    pub samples: usize,
}

pub struct Call {
    pub ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    pub events: Vec<Value>,
    pub frames: Vec<Frame>,
    pub close: Option<CloseFrame>,
    pub closed: bool,
    pub sent_audio_bytes: usize,
}

pub async fn ticket(app: &TestApp, persona_id: i64) -> Value {
    let r = app.post("/api/calls/tickets", json!({"persona_id": persona_id})).await;
    expect("POST", "/api/calls/tickets", &r, 201);
    r.body
}

/// Connect with explicit headers; Err(status) when the upgrade is refused.
pub async fn connect_raw(addr: SocketAddr, path: &str, origin: Option<&str>, cookie: Option<&str>) -> Result<Call, u16> {
    let mut req = format!("ws://{addr}{path}").into_client_request().expect("request");
    if let Some(o) = origin {
        req.headers_mut().insert("origin", HeaderValue::from_str(o).expect("origin"));
    }
    if let Some(c) = cookie {
        req.headers_mut().insert("cookie", HeaderValue::from_str(c).expect("cookie"));
    }
    match tokio_tungstenite::connect_async(req).await {
        Ok((ws, _)) => Ok(Call { ws, events: Vec::new(), frames: Vec::new(), close: None, closed: false, sent_audio_bytes: 0 }),
        Err(tokio_tungstenite::tungstenite::Error::Http(resp)) => Err(resp.status().as_u16()),
        Err(e) => panic!("ws connect failed: {e}"),
    }
}

/// Ticket + connect + `start`; returns after `ready`.
pub async fn open(app: &TestApp, addr: SocketAddr, persona_id: i64) -> Call {
    let t = ticket(app, persona_id).await;
    let path = t["ws_path"].as_str().expect("ws_path").to_string();
    let mut c = connect_raw(addr, &path, Some(ORIGIN), app.cookie.as_deref()).await.expect("upgrade");
    let first = c.next_event().await.expect("first event");
    assert_eq!(first["type"], "state");
    assert_eq!(first["state"], "connecting");
    c.send(json!({"type": "start", "protocol": 1, "turn_mode": "auto"})).await;
    let ready = c.wait_for(|e| e["type"] == "ready").await;
    assert_eq!(ready["in_rate"], 16000);
    assert_eq!(ready["out_rate"], 24000);
    c
}

impl Call {
    pub async fn send(&mut self, v: Value) {
        self.ws.send(Message::Text(v.to_string().into())).await.expect("send");
    }

    pub async fn send_text(&mut self, s: &str) {
        self.ws.send(Message::Text(s.to_string().into())).await.expect("send");
    }

    /// PCM16 LE in 20 ms (640 B) frames.
    pub async fn send_pcm(&mut self, samples: &[i16]) {
        for chunk in samples.chunks(320) {
            let mut b = Vec::with_capacity(chunk.len() * 2);
            for s in chunk {
                b.extend_from_slice(&s.to_le_bytes());
            }
            self.sent_audio_bytes += b.len();
            self.ws.send(Message::Binary(b.into())).await.expect("send pcm");
        }
    }

    /// Next JSON event (binary frames are recorded on the way). None once closed.
    pub async fn next_event(&mut self) -> Option<Value> {
        loop {
            if self.closed {
                return None;
            }
            let msg = match tokio::time::timeout(Duration::from_secs(10), self.ws.next()).await {
                Ok(m) => m,
                Err(_) => panic!("timed out waiting for a call event; got so far: {:?}", self.types()),
            };
            match msg {
                Some(Ok(Message::Text(t))) => {
                    let v: Value = serde_json::from_str(&t).expect("json event");
                    self.events.push(v.clone());
                    return Some(v);
                }
                Some(Ok(Message::Binary(b))) => {
                    assert!(b.len() >= 12, "short audio frame");
                    self.frames.push(Frame {
                        version: b[0],
                        flags: b[1],
                        sentence: u16::from_le_bytes([b[2], b[3]]),
                        utt: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
                        seq: u32::from_le_bytes([b[8], b[9], b[10], b[11]]),
                        samples: (b.len() - 12) / 2,
                    });
                }
                Some(Ok(Message::Close(f))) => {
                    self.close = f;
                    self.closed = true;
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => {
                    eprintln!("ws read error: {e}");
                    self.closed = true;
                }
                None => self.closed = true,
            }
        }
    }

    pub async fn wait_for(&mut self, pred: impl Fn(&Value) -> bool) -> Value {
        while let Some(e) = self.next_event().await {
            if pred(&e) {
                return e;
            }
        }
        panic!("socket closed before the expected event; got: {:?}", self.types());
    }

    /// Read until the server closes; returns the close code.
    pub async fn until_closed(&mut self) -> Option<u16> {
        while self.next_event().await.is_some() {}
        self.close.as_ref().map(|f| u16::from(f.code))
    }

    pub fn types(&self) -> Vec<String> {
        self.events
            .iter()
            .map(|e| match e["type"].as_str() {
                Some("state") => format!("state:{}", e["state"].as_str().unwrap_or("")),
                Some(t) => t.to_string(),
                None => "?".into(),
            })
            .collect()
    }

    pub fn last_event(&self) -> &Value {
        self.events.last().expect("events")
    }

    /// Received agent audio bytes (headers excluded) for an utterance (or all with None).
    pub fn audio_bytes(&self, utt: Option<u32>) -> usize {
        self.frames.iter().filter(|f| utt.is_none_or(|u| f.utt == u)).map(|f| f.samples * 2).sum()
    }
}

/// `n` frames (20 ms each) of a loud tone (speech for the VAD, loud enough to barge in).
pub fn tone_frames(n: usize) -> Vec<i16> {
    (0..n * 320).map(|i| (0.3 * 32767.0 * (i as f32 * std::f32::consts::TAU * 220.0 / 16000.0).sin()) as i16).collect()
}

pub fn silence_frames(n: usize) -> Vec<i16> {
    vec![0; n * 320]
}

/// Poll The Vow until no call is open; returns wipes_since_boot.
pub async fn wait_no_calls(app: &TestApp) -> u64 {
    for _ in 0..100 {
        let r = app.get("/api/vow").await;
        if r.body["active_calls"] == 0 {
            return r.body["wipes_since_boot"].as_u64().unwrap_or(0);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("call registry did not empty");
}
