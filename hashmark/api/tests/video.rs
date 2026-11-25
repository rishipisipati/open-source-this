//! Footage: multipart upload (cap, type allowlist + sniff, sim conflict) and Range streaming.
//! Binary responses: status and headers only.

mod common;

use axum::body::Body;
use axum::http::{header, Method, Request};
use common::{expect, match_id, multipart, TestApp};
use serde_json::json;

fn mp4(len: usize) -> Vec<u8> {
    let mut v = b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2".to_vec();
    v.resize(len, 0x41);
    v
}

async fn app_with_media(cap: u64) -> (TestApp, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("hashmark-media-{}-{}", std::process::id(), rand_suffix()));
    let d = dir.clone();
    let mut app = TestApp::with_config(move |c| {
        c.media_dir = d;
        c.max_upload_bytes = cap;
    })
    .await;
    app.login().await;
    std::fs::create_dir_all(&dir).expect("media dir");
    (app, dir)
}

fn rand_suffix() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
}

#[tokio::test]
async fn upload_and_stream_with_range() {
    let (app, dir) = app_with_media(10_000).await;
    let r = app.post("/api/matches", json!({"name": "League R8", "kind": "video"})).await;
    let id = r.body["id"].as_i64().unwrap_or(0);
    let uri = format!("/api/matches/{id}/video");

    // No footage yet.
    expect("GET", "/api/matches/{matchId}/video", &app.get(&uri).await, 404);

    let r = app.send(multipart(&app, &uri, "../../etc/passwd.mp4", "video/mp4", &mp4(4000))).await;
    expect("PUT", "/api/matches/{matchId}/video", &r, 200);
    assert_eq!(r.body["has_video"], true);
    let files: Vec<String> = std::fs::read_dir(&dir).expect("dir").filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].starts_with(&format!("{id}-")) && files[0].ends_with(".mp4"), "client name never used: {files:?}");

    let r = app.get(&uri).await;
    expect("GET", "/api/matches/{matchId}/video", &r, 200);
    assert_eq!(r.headers.get(header::ACCEPT_RANGES).and_then(|v| v.to_str().ok()), Some("bytes"));
    assert_eq!(r.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()), Some("video/mp4"));
    assert_eq!(r.headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()), Some("4000"));

    let ranged = |range: &str| {
        Request::builder().method(Method::GET).uri(&uri).header(header::COOKIE, app.cookie.clone().unwrap_or_default()).header(header::RANGE, range).body(Body::empty()).expect("req")
    };
    let r = app.send(ranged("bytes=100-199")).await;
    expect("GET", "/api/matches/{matchId}/video", &r, 206);
    assert_eq!(r.headers.get(header::CONTENT_RANGE).and_then(|v| v.to_str().ok()), Some("bytes 100-199/4000"));
    let r = app.send(ranged("bytes=9000-9100")).await;
    expect("GET", "/api/matches/{matchId}/video", &r, 416);
    assert_eq!(r.headers.get(header::CONTENT_RANGE).and_then(|v| v.to_str().ok()), Some("bytes */4000"));

    // Replacing the footage removes the old file.
    let r = app.send(multipart(&app, &uri, "b.webm", "video/webm", &[0x1A, 0x45, 0xDF, 0xA3, 1, 2, 3, 4, 5, 6, 7, 8])).await;
    expect("PUT", "/api/matches/{matchId}/video", &r, 200);
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 1);

    // Delete removes the file too.
    expect("DELETE", "/api/matches/{matchId}", &app.delete(&format!("/api/matches/{id}")).await, 204);
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn upload_errors() {
    let (app, dir) = app_with_media(1000).await;
    let r = app.post("/api/matches", json!({"name": "Tape", "kind": "video"})).await;
    let id = r.body["id"].as_i64().unwrap_or(0);
    let uri = format!("/api/matches/{id}/video");

    let r = app.send(multipart(&app, &uri, "a.mp4", "video/mp4", &mp4(5000))).await;
    expect("PUT", "/api/matches/{matchId}/video", &r, 413);
    let r = app.send(multipart(&app, &uri, "a.mp4", "video/mp4", b"<html>not a video</html>")).await;
    expect("PUT", "/api/matches/{matchId}/video", &r, 415);
    let r = app.send(multipart(&app, &uri, "a.exe", "application/x-msdownload", &mp4(100))).await;
    expect("PUT", "/api/matches/{matchId}/video", &r, 415);
    let r = app.put(&uri, json!({"file": "x"})).await;
    expect("PUT", "/api/matches/{matchId}/video", &r, 415);
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 0, "temp files cleaned up");

    let sim = match_id(&app, "Spring Cup").await;
    let r = app.send(multipart(&app, &format!("/api/matches/{sim}/video"), "a.mp4", "video/mp4", &mp4(100))).await;
    expect("PUT", "/api/matches/{matchId}/video", &r, 409);
    let r = app.send(multipart(&app, "/api/matches/99999/video", "a.mp4", "video/mp4", &mp4(100))).await;
    expect("PUT", "/api/matches/{matchId}/video", &r, 404);

    // CSRF: an upload without a matching Origin is refused.
    let mut req = multipart(&app, &uri, "a.mp4", "video/mp4", &mp4(100));
    req.headers_mut().insert(header::ORIGIN, "https://evil.example".parse().expect("hv"));
    assert_eq!(app.send(req).await.status, 403);
    // Signed out.
    let anon = TestApp::new().await;
    let r = anon.send(multipart(&anon, &uri, "a.mp4", "video/mp4", &mp4(100))).await;
    expect("PUT", "/api/matches/{matchId}/video", &r, 401);
    expect("GET", "/api/matches/{matchId}/video", &anon.get(&uri).await, 401);
    let _ = std::fs::remove_dir_all(&dir);
}
