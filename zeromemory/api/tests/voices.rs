//! Voices: presets + clones, multipart upload limits (413 / 415 / 422 / 409 / 503), rename,
//! delete with persona fallback, preview WAV. Clips are synthetic silence; nothing is stored but
//! the conditioning fingerprint.

mod common;

use axum::http::Method;
use common::{expect, Res, TestApp};
use serde_json::json;
use zeromemory_api::domain::clip::wav_bytes;

const BOUNDARY: &str = "zeromemoryTestBoundary";

fn multipart(file: &[u8], name: Option<&str>) -> Vec<u8> {
    let mut b = Vec::new();
    if let Some(n) = name {
        b.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\n{n}\r\n").as_bytes());
    }
    b.extend_from_slice(
        format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"clip.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n")
            .as_bytes(),
    );
    b.extend_from_slice(file);
    b.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    b
}

async fn upload(app: &TestApp, file: &[u8], name: Option<&str>) -> Res {
    let ct = format!("multipart/form-data; boundary={BOUNDARY}");
    app.send(app.raw(Method::POST, "/api/voices", &ct, multipart(file, name))).await
}

fn clip(seconds: usize) -> Vec<u8> {
    wav_bytes(&vec![0i16; 8000 * seconds], 8000)
}

#[tokio::test]
async fn list_presets_then_clones() {
    let app = TestApp::authed().await;
    let r = app.get("/api/voices").await;
    expect("GET", "/api/voices", &r, 200);
    let items = r.body["items"].as_array().unwrap();
    let names: Vec<&str> = items.iter().filter_map(|v| v["name"].as_str()).collect();
    assert_eq!(names, vec!["Hushed", "Warm", "Bright", "Fervent"]);
    assert_eq!(items[1]["is_fallback"], true);
    assert_eq!(items[1]["persona_count"], 1, "Brother Null uses Warm");
    assert!(items.iter().all(|v| v.get("conditioning").is_none()));
    let anon = TestApp { cookie: None, ..app.clone() };
    expect("GET", "/api/voices", &anon.get("/api/voices").await, 401);
}

#[tokio::test]
async fn clone_rename_delete() {
    let app = TestApp::authed().await;
    let r = upload(&app, &clip(6), None).await;
    expect("POST", "/api/voices", &r, 201);
    assert_eq!(r.body["name"], "Cloned voice 1");
    assert_eq!(r.body["kind"], "cloned");
    assert_eq!(r.body["conditioned_by"], "sim");
    assert_eq!(r.body["clip_duration_ms"], 6000);
    let id = r.body["id"].as_i64().unwrap();
    let r2 = upload(&app, &clip(7), Some("Grandfather clock")).await;
    expect("POST", "/api/voices", &r2, 201);
    assert_eq!(r2.body["name"], "Grandfather clock");
    let dup = upload(&app, &clip(7), Some("grandfather CLOCK")).await;
    expect("POST", "/api/voices", &dup, 409);
    // Nothing of the clip is stored: only a 64-byte fingerprint.
    let n: i32 = sqlx::query_scalar("SELECT octet_length(conditioning) FROM voices WHERE id = $1").bind(id).fetch_one(&app.pool).await.unwrap();
    assert_eq!(n, 64);

    let r = app.patch(&format!("/api/voices/{id}"), json!({"name": "Night bell"})).await;
    expect("PATCH", "/api/voices/{id}", &r, 200);
    assert_eq!(r.body["name"], "Night bell");
    let r = app.patch(&format!("/api/voices/{id}"), json!({"name": "  "})).await;
    expect("PATCH", "/api/voices/{id}", &r, 422);
    let r = app.patch(&format!("/api/voices/{id}"), json!({"name": "Grandfather Clock"})).await;
    expect("PATCH", "/api/voices/{id}", &r, 409);
    let r = app.patch("/api/voices/2", json!({"name": "Hot"})).await;
    expect("PATCH", "/api/voices/{id}", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("/builtin-voice"));
    let r = app.patch("/api/voices/424242", json!({"name": "x"})).await;
    expect("PATCH", "/api/voices/{id}", &r, 404);

    // Deleting a clone moves its personas to the fallback preset (Warm) in one transaction.
    let pid = app.persona_id("Sister Lethe").await;
    app.patch(&format!("/api/personas/{pid}"), json!({"voice_id": id})).await;
    let d = app.delete(&format!("/api/voices/{id}")).await;
    expect("DELETE", "/api/voices/{id}", &d, 204);
    let p = app.get("/api/personas").await;
    let lethe = p.body["items"].as_array().unwrap().iter().find(|x| x["id"] == pid).unwrap().clone();
    assert_eq!(lethe["voice_name"], "Warm");
    let d = app.delete(&format!("/api/voices/{id}")).await;
    expect("DELETE", "/api/voices/{id}", &d, 404);
    let d = app.delete("/api/voices/1").await;
    expect("DELETE", "/api/voices/{id}", &d, 409);
    // Another user's clone is invisible.
    let other = app.second_user("v@zeromemory.dev").await;
    let theirs = r2.body["id"].as_i64().unwrap();
    expect("DELETE", "/api/voices/{id}", &other.delete(&format!("/api/voices/{theirs}")).await, 404);
}

#[tokio::test]
async fn upload_limits() {
    let app = TestApp::authed().await;
    let r = upload(&app, b"%PDF-1.7 definitely not audio, sorry", None).await;
    expect("POST", "/api/voices", &r, 415);
    let r = upload(&app, &clip(3), None).await;
    expect("POST", "/api/voices", &r, 422);
    assert!(r.body["errors"]["file"].is_array());
    let r = upload(&app, &clip(61), None).await;
    expect("POST", "/api/voices", &r, 422);
    let mut big = clip(5);
    big.resize(10 * 1024 * 1024 + 1, 0);
    let r = upload(&app, &big, None).await;
    expect("POST", "/api/voices", &r, 413);
    let r = app.post("/api/voices", json!({"file": "nope"})).await;
    expect("POST", "/api/voices", &r, 422);
    let anon = TestApp { cookie: None, ..app.clone() };
    expect("POST", "/api/voices", &upload(&anon, &clip(6), None).await, 401);
    // 20 clones per user.
    let admin: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = $1").bind(common::EMAIL).fetch_one(&app.pool).await.unwrap();
    sqlx::query(
        "INSERT INTO voices (owner_id, kind, name, conditioning, conditioning_sha256, conditioned_by, clip_duration_ms)
         SELECT $1, 'cloned', 'v' || g, '\\x01', decode(repeat('00', 32), 'hex'), 'sim', 6000 FROM generate_series(1, 20) g",
    )
    .bind(admin)
    .execute(&app.pool)
    .await
    .unwrap();
    let r = upload(&app, &clip(6), None).await;
    expect("POST", "/api/voices", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("/limit-reached"));
}

#[tokio::test]
async fn local_mode_without_voice_engine_is_503() {
    let app = TestApp::authed().await;
    let m = app.put("/api/engines/mode", json!({"mode": "local"})).await;
    expect("PUT", "/api/engines/mode", &m, 200);
    let r = upload(&app, &clip(6), None).await;
    expect("POST", "/api/voices", &r, 503);
    let r = app.get("/api/voices/2/preview").await;
    expect("GET", "/api/voices/{id}/preview", &r, 503);
}

#[tokio::test]
async fn preview_wav() {
    let app = TestApp::authed().await;
    let r = app.get("/api/voices/3/preview?expressiveness=0.8").await;
    expect("GET", "/api/voices/{id}/preview", &r, 200);
    assert_eq!(r.headers.get("cache-control").and_then(|v| v.to_str().ok()), Some("no-store"));
    let r = app.get("/api/voices/9999/preview").await;
    expect("GET", "/api/voices/{id}/preview", &r, 404);
    let r = app.get("/api/voices/1/preview?expressiveness=2").await;
    expect("GET", "/api/voices/{id}/preview", &r, 422);
    let anon = TestApp { cookie: None, ..app.clone() };
    expect("GET", "/api/voices/{id}/preview", &anon.get("/api/voices/1/preview").await, 401);
}

#[tokio::test]
async fn preview_bytes_are_a_24k_wav() {
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let app = TestApp::authed().await;
    let req = app.request(Method::GET, "/api/voices/2/preview", None);
    let res = app.router.clone().oneshot(req).await.unwrap();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]), 24_000);
    // "I will not remember this." = 25 chars x 65 ms at 24 kHz, PCM16.
    assert_eq!(bytes.len(), 44 + 25 * 1560 * 2);
}

#[tokio::test]
async fn cloning_disabled_is_409() {
    let mut app = TestApp::with_config(|c| c.voice_cloning = false).await;
    app.login().await;
    let r = upload(&app, &clip(6), None).await;
    expect("POST", "/api/voices", &r, 409);
    assert!(r.body["type"].as_str().unwrap_or("").ends_with("/cloning-disabled"));
}
