//! No-session read endpoints: shared graphs (Shared view, Embed) and built-in examples.

use axum::extract::{Path, State};
use axum::response::Response;
use axum::Json;

use super::graphs::{render_thumbnail, svg_response};
use super::{AppState, Params};
use crate::domain::examples;
use crate::domain::svg;
use crate::error::{AppError, AppResult};
use crate::model::{ExampleDto, PublicGraph};
use crate::store::graphs;

pub fn valid_slug(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub async fn shared(State(st): State<AppState>, Path(slug): Path<String>) -> AppResult<Json<PublicGraph>> {
    let missing = || AppError::NotFound("This graph is not shared, or the link has changed.".into());
    if !valid_slug(&slug) {
        return Err(missing());
    }
    let g = graphs::public_by_slug(&st.pool, &slug).await?.ok_or_else(missing)?;
    Ok(Json(PublicGraph { slug: g.slug, title: g.title, state: g.state.0, updated_at: g.updated_at, profile: g.profile.0 }))
}

pub async fn examples() -> Json<Vec<ExampleDto>> {
    Json(
        examples::examples()
            .into_iter()
            .map(|e| ExampleDto {
                thumbnail_url: format!("/api/examples/{}/thumbnail.svg", e.key),
                key: e.key,
                title: e.title,
                description: e.description,
                sample: e.sample,
                state: e.state,
            })
            .collect(),
    )
}

pub async fn example_thumbnail(State(st): State<AppState>, Path(key): Path<String>, Params(q): Params) -> AppResult<Response> {
    let ex = examples::example(&key).ok_or_else(|| AppError::NotFound(format!("Example {key} does not exist.")))?;
    let dark = q.get("theme").map(String::as_str) == Some("dark");
    let cached = st.example_svgs.lock().ok().and_then(|m| m.get(ex.key).cloned());
    let body = match cached {
        Some(s) => s,
        None => {
            let (s, complete) = render_thumbnail(&st, ex.state).await?;
            if complete {
                if let Ok(mut m) = st.example_svgs.lock() {
                    m.insert(ex.key, s.clone());
                }
            }
            s
        }
    };
    Ok(svg_response(svg::with_theme(&body, dark), "public, max-age=86400"))
}
