//! `POST /api/evaluate` and `POST /api/public/graphs/{slug}/evaluate`: no session needed, no Origin
//! check (no side effects), rate limited per client IP first (no DB work) and then per signed-in user
//! with token buckets that fail closed, bounded by a CPU semaphore (503 when busy for 100 ms) and a
//! 300 ms cooperative deadline. The public route enforces the link's assessment profile.

use axum::extract::{ConnectInfo, Path, Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::auth::{client_ip, cookie_value, token_hash, COOKIE_NAME};
use super::{ApiJson, AppState};
use super::public::valid_slug;
use crate::domain::limits::{Deadline, Limits};
use crate::domain::profile::FeatureGate;
use crate::domain::state::{validate_expressions, validate_viewport};
use crate::domain::{evaluate as run_engine, EvalInput, EvalOutput};
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::EvaluateRequest;
use crate::store::{graphs, sessions};

pub const ENGINE_DEADLINE: Duration = Duration::from_millis(300);
pub const SLOT_WAIT: Duration = Duration::from_millis(100);

/// Token bucket per key. Fails closed: a poisoned lock or a full key table rejects.
pub struct TokenBucket {
    inner: Mutex<HashMap<String, (f64, Instant)>>,
    rate: f64,
    burst: f64,
    max_keys: usize,
}

impl TokenBucket {
    pub fn new(rate: f64, burst: f64, max_keys: usize) -> Self {
        TokenBucket { inner: Mutex::new(HashMap::new()), rate, burst, max_keys }
    }

    /// Ok to proceed (takes a token), or Err(retry_after_secs).
    pub fn check(&self, key: &str) -> Result<(), u64> {
        let Ok(mut map) = self.inner.lock() else { return Err(1) };
        let now = Instant::now();
        let (rate, burst) = (self.rate, self.burst);
        if !map.contains_key(key) && map.len() >= self.max_keys {
            map.retain(|_, (tok, t)| *tok + now.duration_since(*t).as_secs_f64() * rate < burst);
            if map.len() >= self.max_keys {
                return Err(1);
            }
        }
        let e = map.entry(key.to_string()).or_insert((burst, now));
        let tokens = (e.0 + now.duration_since(e.1).as_secs_f64() * rate).min(burst);
        if tokens >= 1.0 {
            *e = (tokens - 1.0, now);
            Ok(())
        } else {
            *e = (tokens, now);
            Err((((1.0 - tokens) / rate).ceil() as u64).max(1))
        }
    }
}

/// Rate limiting: the client-IP bucket is checked first (before any DB work), so a flood of
/// random session cookies cannot buy one session lookup per request. A request with a valid
/// session is then also charged to that user's bucket, so one user cannot drain a shared IP.
pub async fn rate_limit(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let token = cookie_value(req.headers(), COOKIE_NAME);
    let ip = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(peer)| client_ip(req.headers(), *peer, st.cfg.trusted_proxy_hops).to_string());
    let ip_key = format!("ip:{}", ip.as_deref().unwrap_or("unknown"));
    if let Err(retry_after_secs) = st.eval_limiter.check(&ip_key) {
        return AppError::RateLimited { retry_after_secs }.into_response();
    }
    if let Some(tok) = token {
        if let Ok(Some(s)) = sessions::active(&st.pool, &token_hash(&tok)).await {
            if let Err(retry_after_secs) = st.eval_limiter.check(&format!("u:{}", s.user_id)) {
                return AppError::RateLimited { retry_after_secs }.into_response();
            }
        }
    }
    next.run(req).await
}

pub async fn evaluate(State(st): State<AppState>, ApiJson(body): ApiJson<EvaluateRequest>) -> AppResult<Json<EvalOutput>> {
    run(&st, body, FeatureGate::OPEN).await
}

/// `POST /api/public/graphs/{slug}/evaluate`: same pipeline (rate limit layer, slots, deadline),
/// with the shared graph's assessment profile enforced by the engine. 404 when not shared.
pub async fn evaluate_public(
    State(st): State<AppState>,
    Path(slug): Path<String>,
    ApiJson(body): ApiJson<EvaluateRequest>,
) -> AppResult<Json<EvalOutput>> {
    let missing = || AppError::NotFound("This graph is not shared, or the link has changed.".into());
    if !valid_slug(&slug) {
        return Err(missing());
    }
    let profile = graphs::profile_by_slug(&st.pool, &slug).await?.ok_or_else(missing)?;
    run(&st, body, profile.gate()).await
}

async fn run(st: &AppState, body: EvaluateRequest, gate: FeatureGate) -> AppResult<Json<EvalOutput>> {
    let mut problems = Vec::new();
    validate_expressions(&body.expressions, "expressions", &mut problems);
    validate_viewport(&body.viewport, "viewport", &mut problems);
    let mut fe = FieldErrors::new();
    for (k, m) in problems {
        fe.add(k, m);
    }
    for (name, v) in [("width_px", body.width_px), ("height_px", body.height_px)] {
        if !(16..=4096).contains(&v) {
            fe.add(name, "Must be 16-4096.");
        }
    }
    fe.check()?;
    let permit = match tokio::time::timeout(SLOT_WAIT, st.engine.clone().acquire_owned()).await {
        Ok(Ok(p)) => p,
        Ok(Err(e)) => return Err(AppError::internal(e)),
        Err(_) => return Err(AppError::EngineBusy { retry_after_secs: 1 }),
    };
    let out = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let start = Instant::now();
        let inp = EvalInput {
            expressions: &body.expressions,
            viewport: body.viewport,
            width_px: body.width_px as u32,
            height_px: body.height_px as u32,
            degrees: body.degrees,
            gate,
        };
        let mut out = run_engine(&inp, Limits::EVALUATE, &Deadline::after(ENGINE_DEADLINE));
        out.elapsed_ms = start.elapsed().as_millis() as u64;
        out
    })
    .await
    .map_err(AppError::internal)?;
    Ok(Json(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_bucket_bursts_then_limits_and_fails_closed() {
        let b = TokenBucket::new(1.0, 3.0, 2);
        for _ in 0..3 {
            assert!(b.check("a").is_ok());
        }
        assert_eq!(b.check("a"), Err(1));
        assert!(b.check("b").is_ok());
        // table full of active keys: a new key is rejected
        assert!(b.check("c").is_err());
    }
}
