//! Footage: multipart upload streamed to HASHMARK_MEDIA_DIR (byte cap enforced while streaming,
//! magic-byte sniff, server-generated file names) and Range streaming via tower-http ServeFile.

use std::path::PathBuf;

use axum::body::Body;
use axum::extract::multipart::MultipartRejection;
use axum::extract::{Multipart, Path, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use tokio::io::AsyncWriteExt;
use tower::ServiceExt;
use tower_http::services::ServeFile;

use super::auth::CurrentUser;
use super::matches::load;
use super::AppState;
use crate::error::{AppError, AppResult};
use crate::model::Match;
use crate::store::matches;

const ALLOWED_TYPES: [&str; 4] = ["video/mp4", "video/webm", "video/quicktime", "application/octet-stream"];
const ALLOWED_EXT: [&str; 4] = ["mp4", "m4v", "webm", "mov"];

/// Sniff the container from the first bytes: (mime, extension).
pub fn sniff(head: &[u8]) -> Option<(&'static str, &'static str)> {
    if head.len() >= 4 && head[..4] == [0x1A, 0x45, 0xDF, 0xA3] {
        return Some(("video/webm", "webm"));
    }
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        return Some(if &head[8..12] == b"qt  " { ("video/quicktime", "mov") } else { ("video/mp4", "mp4") });
    }
    None
}

/// Server-generated names only: `<match id>-<hex>.<ext>`. Anything else is never joined to a path.
pub fn safe_name(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else { return false };
    let Some((id, rand)) = stem.split_once('-') else { return false };
    ["mp4", "webm", "mov"].contains(&ext)
        && !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_digit())
        && !rand.is_empty()
        && rand.bytes().all(|b| b.is_ascii_hexdigit())
}

fn media_path(st: &AppState, name: &str) -> Option<PathBuf> {
    safe_name(name).then(|| st.cfg.media_dir.join(name))
}

/// Best-effort removal of a footage file (after the DB change committed).
pub async fn remove_media(st: &AppState, name: &str) {
    if let Some(p) = media_path(st, name) {
        if let Err(e) = tokio::fs::remove_file(&p).await {
            tracing::warn!(error = %e, file = %name, "could not remove footage file");
        }
    }
}

/// Is the footage file present on disk?
pub async fn exists(st: &AppState, name: &str) -> bool {
    match media_path(st, name) {
        Some(p) => tokio::fs::try_exists(p).await.unwrap_or(false),
        None => false,
    }
}

/// Deletes the temp file unless disarmed (any early return cleans up).
struct TempGuard(Option<PathBuf>);

impl Drop for TempGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn human_bytes(n: u64) -> String {
    const GIB: u64 = 1024 * 1024 * 1024;
    const MIB: u64 = 1024 * 1024;
    if n >= GIB {
        format!("{:.1} GB", n as f64 / GIB as f64)
    } else {
        format!("{:.1} MB", n as f64 / MIB as f64)
    }
}

fn rand_hex() -> AppResult<String> {
    let mut b = [0u8; 8];
    getrandom::getrandom(&mut b).map_err(AppError::internal)?;
    Ok(hex::encode(b))
}

pub async fn upload(
    State(st): State<AppState>,
    _me: CurrentUser,
    Path(raw): Path<String>,
    multipart: Result<Multipart, MultipartRejection>,
) -> AppResult<Json<Match>> {
    let m = load(&st, &raw).await?;
    if m.is_sim() {
        return Err(AppError::conflict("not-video", "Simulated session", "A simulated session has no footage to upload."));
    }
    let mut mp = multipart.map_err(|_| AppError::UnsupportedFile("Send multipart/form-data with a `file` field.".into()))?;
    let cap = st.cfg.max_upload_bytes;
    tokio::fs::create_dir_all(&st.cfg.media_dir).await.map_err(AppError::internal)?;
    let bad_stream = |_| AppError::BadRequest("The upload was interrupted or malformed.".into());
    let mut written: Option<(TempGuard, u64, &'static str, &'static str)> = None;
    while let Some(mut field) = mp.next_field().await.map_err(bad_stream)? {
        if field.name() != Some("file") || written.is_some() {
            continue;
        }
        if let Some(ct) = field.content_type() {
            if !ALLOWED_TYPES.contains(&ct) {
                return Err(AppError::UnsupportedFile("Upload an MP4, WebM or MOV video.".into()));
            }
        }
        if let Some(ext) = field.file_name().and_then(|n| n.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase()) {
            if !ALLOWED_EXT.contains(&ext.as_str()) {
                return Err(AppError::UnsupportedFile("Upload an MP4, WebM or MOV video.".into()));
            }
        }
        let tmp = st.cfg.media_dir.join(format!(".upload-{}.part", rand_hex()?));
        let guard = TempGuard(Some(tmp.clone()));
        let mut file = tokio::fs::File::create(&tmp).await.map_err(AppError::internal)?;
        let mut total: u64 = 0;
        let mut head: Vec<u8> = Vec::with_capacity(16);
        while let Some(chunk) = field.chunk().await.map_err(bad_stream)? {
            total += chunk.len() as u64;
            if total > cap {
                return Err(AppError::TooLarge(format!("The limit is {}.", human_bytes(cap))));
            }
            if head.len() < 12 {
                let need = 12 - head.len();
                head.extend_from_slice(&chunk[..need.min(chunk.len())]);
            }
            file.write_all(&chunk).await.map_err(AppError::internal)?;
        }
        file.flush().await.map_err(AppError::internal)?;
        file.sync_all().await.map_err(AppError::internal)?;
        let (mime, ext) = sniff(&head).ok_or_else(|| AppError::UnsupportedFile("That file is not an MP4, WebM or MOV video.".into()))?;
        written = Some((guard, total, mime, ext));
    }
    let Some((mut guard, bytes, mime, ext)) = written else {
        return Err(AppError::UnsupportedFile("Attach the video as the `file` field.".into()));
    };
    let name = format!("{}-{}.{ext}", m.id, rand_hex()?);
    let final_path = st.cfg.media_dir.join(&name);
    let tmp = guard.0.take().ok_or_else(|| AppError::internal("temp file missing"))?;
    if let Err(e) = tokio::fs::rename(&tmp, &final_path).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(AppError::internal(e));
    }
    let mut new_guard = TempGuard(Some(final_path));
    let mut tx = st.pool.begin().await?;
    let locked = matches::lock(&mut tx, m.id).await?.ok_or_else(|| AppError::NotFound(format!("Session {} does not exist.", m.id)))?;
    matches::set_video(&mut *tx, m.id, &name, mime, i64::try_from(bytes).map_err(AppError::internal)?).await?;
    tx.commit().await?;
    new_guard.0 = None;
    if let Some(old) = locked.video_file {
        remove_media(&st, &old).await;
    }
    Ok(Json(load(&st, &raw).await?.to_dto()))
}

pub async fn stream(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, req: Request) -> AppResult<Response> {
    let m = load(&st, &raw).await?;
    let none = || AppError::NotFound(format!("Session {} has no footage.", m.id));
    let name = m.video_file.clone().ok_or_else(none)?;
    let path = media_path(&st, &name).ok_or_else(none)?;
    let size = tokio::fs::metadata(&path).await.ok().map(|md| md.len());
    if size.is_none() {
        return Err(none());
    }
    let res = ServeFile::new(&path).oneshot(req).await.map_err(AppError::internal)?;
    match res.status() {
        StatusCode::RANGE_NOT_SATISFIABLE => Err(AppError::RangeNotSatisfiable(size)),
        StatusCode::NOT_FOUND => Err(none()),
        _ => {
            let mut res = res.map(Body::new).into_response();
            if let Some(mime) = m.video_mime.as_deref().and_then(|v| HeaderValue::from_str(v).ok()) {
                res.headers_mut().insert(header::CONTENT_TYPE, mime);
            }
            res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache"));
            Ok(res)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_containers() {
        assert_eq!(sniff(b"\0\0\0\x18ftypisom\0\0"), Some(("video/mp4", "mp4")));
        assert_eq!(sniff(b"\0\0\0\x14ftypqt  \0\0"), Some(("video/quicktime", "mov")));
        assert_eq!(sniff(&[0x1A, 0x45, 0xDF, 0xA3, 1]), Some(("video/webm", "webm")));
        assert_eq!(sniff(b"<html><body>"), None);
    }

    #[test]
    fn only_generated_names_are_paths() {
        assert!(safe_name("12-ab09.mp4"));
        for bad in ["../x.mp4", "12-ab/../x.mp4", "12-zz.mp4", "12-ab.exe", "x-ab.mp4", "12.mp4", "-ab.mp4"] {
            assert!(!safe_name(bad), "{bad}");
        }
    }
}
