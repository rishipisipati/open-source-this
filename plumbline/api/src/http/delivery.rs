//! Candidate player. Accepts only the `pl_attempt` cookie; answer keys are never serialised here.

use axum::extract::{FromRequestParts, Request, State};
use axum::http::{header, request::Parts};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Duration, Utc};

use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use utoipa::ToSchema;

use super::items::ItemOption;
use super::sittings::AttemptStatus;
use super::{client_ip, cookie_header, peer_addr, read_cookie, Api, ApiJson, ApiPath, AppState, ATTEMPT_COOKIE};
use crate::engine::{allowed_minutes, OptionLabel};
use crate::error::{AppError, ApiResult};
use crate::openapi::{R400, R401, R403, R404, R409, R429};
use crate::security::{hash_token, new_token, normalize_access_code};
use crate::store;

/// Seconds of network grace after the deadline during which saves are still accepted.
pub const GRACE_SECS: i64 = 5;

/// The candidate behind a valid `pl_attempt` cookie.
pub struct AttemptAuth {
    pub candidate_id: i64,
}

impl FromRequestParts<AppState> for AttemptAuth {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> Result<Self, AppError> {
        let token = read_cookie(&parts.headers, ATTEMPT_COOKIE).ok_or(AppError::Unauthenticated)?;
        let hash = hash_token(&token);
        let cid = sqlx::query_scalar!(
            r#"SELECT candidate_id AS "candidate_id!" FROM sessions WHERE token_hash = $1 AND kind = 'attempt' AND expires_at > now()"#,
            hash
        )
        .fetch_optional(&st.pool)
        .await?
        .ok_or(AppError::Unauthenticated)?;
        Ok(AttemptAuth { candidate_id: cid })
    }
}

struct Ctx {
    candidate_name: String,
    pct: i16,
    opens_at: DateTime<Utc>,
    closes_at: DateTime<Utc>,
    duration_minutes: i32,
    form_id: i64,
    item_count: i64,
    attempt_id: Option<i64>,
    started_at: Option<DateTime<Utc>>,
    deadline_at: Option<DateTime<Utc>>,
    submitted_at: Option<DateTime<Utc>>,
    submit_reason: Option<String>,
}

impl Ctx {
    fn status(&self) -> AttemptStatus {
        AttemptStatus::of(self.started_at, self.submitted_at)
    }
    fn expired(&self, now: DateTime<Utc>) -> bool {
        self.submitted_at.is_none() && self.deadline_at.is_some_and(|d| now > d + Duration::seconds(GRACE_SECS))
    }
}

async fn ctx_by(conn: &mut PgConnection, candidate_id: Option<i64>, code: Option<&str>) -> ApiResult<Option<(i64, Ctx)>> {
    let r = sqlx::query!(
        r#"SELECT c.id, c.name, c.time_multiplier_pct, s.opens_at, s.closes_at, s.duration_minutes, s.form_id,
                  (SELECT count(*) FROM form_items fi WHERE fi.form_id = s.form_id) AS "item_count!",
                  a.id AS "attempt_id?", a.started_at AS "started_at?", a.deadline_at AS "deadline_at?", a.submitted_at, a.submit_reason
           FROM candidates c
           JOIN sittings s ON s.id = c.sitting_id
           LEFT JOIN attempts a ON a.candidate_id = c.id
           WHERE NOT c.simulated AND (($1::bigint IS NOT NULL AND c.id = $1) OR ($2::text IS NOT NULL AND c.access_code = $2))"#,
        candidate_id,
        code
    )
    .fetch_optional(conn)
    .await?;
    Ok(r.map(|r| {
        (
            r.id,
            Ctx {
                candidate_name: r.name,
                pct: r.time_multiplier_pct,
                opens_at: r.opens_at,
                closes_at: r.closes_at,
                duration_minutes: r.duration_minutes,
                form_id: r.form_id,
                item_count: r.item_count,
                attempt_id: r.attempt_id,
                started_at: r.started_at,
                deadline_at: r.deadline_at,
                submitted_at: r.submitted_at,
                submit_reason: r.submit_reason,
            },
        )
    }))
}

async fn ctx_for(conn: &mut PgConnection, candidate_id: i64) -> ApiResult<Ctx> {
    ctx_by(conn, Some(candidate_id), None).await?.map(|x| x.1).ok_or(AppError::Unauthenticated)
}

async fn exam_name(conn: &mut PgConnection) -> ApiResult<String> {
    Ok(store::program(conn).await?.name)
}

// ----------------------------------------------------------------------------------- session

#[derive(Deserialize, ToSchema)]
pub struct AccessCodeRequest {
    #[schema(min_length = 8, max_length = 20)]
    pub access_code: String,
}

#[derive(Serialize, ToSchema)]
pub struct DeliveryOverview {
    pub exam_name: String,
    pub candidate_name: String,
    pub item_count: i64,
    /// Greater than 1 means the UI shows "(extended)".
    pub accommodation: f64,
    /// ceil(duration_minutes x accommodation).
    pub allowed_minutes: i64,
    pub closes_at: DateTime<Utc>,
    pub attempt_status: AttemptStatus,
}

#[utoipa::path(post, path = "/api/delivery/session", tag = "delivery", operation_id = "redeemAccessCode", security(()),
    request_body = AccessCodeRequest,
    responses((status = 200, description = "Code accepted. Set-Cookie carries pl_attempt.", body = DeliveryOverview), R400, R403, R404, R409, R429))]
pub async fn redeem(State(st): State<AppState>, req: Request) -> Response {
    match redeem_inner(st, req).await {
        Ok(r) => r,
        Err(e) => e.into_response(),
    }
}

async fn redeem_inner(st: AppState, req: Request) -> ApiResult<Response> {
    let ip = client_ip(&st.cfg, req.headers(), peer_addr(req.extensions()));
    let ApiJson(b) = <ApiJson<AccessCodeRequest> as axum::extract::FromRequest<()>>::from_request(req, &()).await?;
    let len = b.access_code.trim().chars().count();
    if !(8..=20).contains(&len) {
        return Err(AppError::BadRequest("access_code: must be 8-20 characters".into()));
    }
    let key = format!("ip:{ip}");
    st.code_limiter.check(&[key.as_str()]).map_err(|s| AppError::RateLimited { retry_after: s })?;
    let mut conn = st.pool.acquire().await?;
    let found = match normalize_access_code(&b.access_code) {
        Some(code) => ctx_by(&mut conn, None, Some(&code)).await?,
        None => None,
    };
    let Some((candidate_id, mut c)) = found else {
        st.code_limiter.record_failure(&[key.as_str()]).map_err(|s| AppError::RateLimited { retry_after: s })?;
        tracing::info!(ip = %ip, "access code not recognised");
        return Err(AppError::NotFound {
            code: "code-not-recognised",
            detail: "We don't recognise that code. Check it against your confirmation and try again.".into(),
        });
    };
    let now = super::now();
    if c.expired(now) {
        if let Some(aid) = c.attempt_id {
            let deadline = c.deadline_at.unwrap_or(now);
            if let Some(f) = store::finalize_attempt(&mut conn, aid, "timeout", deadline).await? {
                store::spawn_refresh(&st, f);
            }
            c.submitted_at = Some(deadline);
        }
    }
    if c.submitted_at.is_some() {
        return Err(AppError::conflict("attempt-submitted", "This exam has already been submitted."));
    }
    if c.started_at.is_none() && (now < c.opens_at || now > c.closes_at) {
        return Err(AppError::conflict(
            "sitting-not-open",
            format!("This exam opens {} and closes {} (UTC).", c.opens_at.format("%Y-%m-%d %H:%M"), c.closes_at.format("%Y-%m-%d %H:%M")),
        ));
    }
    let allowed = allowed_minutes(c.duration_minutes, c.pct);
    let expires = c.closes_at + Duration::minutes(allowed.max(180) + 60);
    let (token, hash) = new_token();
    // One active device per candidate: older attempt sessions stop working.
    sqlx::query!("DELETE FROM sessions WHERE kind = 'attempt' AND candidate_id = $1", candidate_id).execute(&mut *conn).await?;
    sqlx::query!(
        "INSERT INTO sessions (token_hash, kind, candidate_id, expires_at) VALUES ($1, 'attempt', $2, $3)",
        hash,
        candidate_id,
        expires
    )
    .execute(&mut *conn)
    .await?;
    let overview = DeliveryOverview {
        exam_name: exam_name(&mut conn).await?,
        candidate_name: c.candidate_name.clone(),
        item_count: c.item_count,
        accommodation: f64::from(c.pct) / 100.0,
        allowed_minutes: allowed,
        closes_at: c.closes_at,
        attempt_status: c.status(),
    };
    let mut res = Api(overview).into_response();
    if let Some(v) = cookie_header(&st.cfg, ATTEMPT_COOKIE, &token, "/api/delivery", "Strict", (expires - now).num_seconds()) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    Ok(res)
}

// ----------------------------------------------------------------------------------- attempt

#[derive(Serialize, ToSchema)]
pub struct DeliveryItem {
    pub position: i32,
    pub stem: String,
    pub options: Vec<ItemOption>,
}

#[derive(Deserialize, ToSchema)]
pub struct ResponseSave {
    #[schema(required = true)]
    pub choice: Option<OptionLabel>,
    pub flagged: bool,
}

#[derive(Serialize, ToSchema)]
pub struct ResponseState {
    pub position: i32,
    #[schema(required = true)]
    pub choice: Option<OptionLabel>,
    pub flagged: bool,
    pub saved_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct Attempt {
    pub status: AttemptStatus,
    pub exam_name: String,
    pub item_count: i64,
    pub started_at: DateTime<Utc>,
    pub deadline_at: DateTime<Utc>,
    /// The client derives clock skew from this; the timer counts to deadline_at.
    pub server_now: DateTime<Utc>,
    /// All items in position order (empty once submitted). No key, rationale, bank id or stats.
    pub items: Vec<DeliveryItem>,
    pub responses: Vec<ResponseState>,
}

async fn attempt_dto(conn: &mut PgConnection, c: &Ctx) -> ApiResult<Attempt> {
    let (Some(aid), Some(started), Some(deadline)) = (c.attempt_id, c.started_at, c.deadline_at) else {
        return Err(AppError::conflict("attempt-not-started", "Start the exam first."));
    };
    let mut items = Vec::new();
    if c.submitted_at.is_none() {
        let rows = sqlx::query!("SELECT position, snapshot FROM form_items WHERE form_id = $1 ORDER BY position", c.form_id)
            .fetch_all(&mut *conn)
            .await?;
        for r in rows {
            let s = store::parse_snapshot(r.snapshot)?;
            items.push(DeliveryItem {
                position: r.position,
                stem: s.stem,
                options: s
                    .options
                    .into_iter()
                    .filter_map(|o| OptionLabel::parse(&o.label).map(|l| ItemOption { label: l, text: o.text }))
                    .collect(),
            });
        }
    }
    let responses = sqlx::query!("SELECT position, choice, flagged, saved_at FROM responses WHERE attempt_id = $1 ORDER BY position", aid)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .map(|r| ResponseState {
            position: i32::from(r.position),
            choice: r.choice.as_deref().and_then(OptionLabel::parse),
            flagged: r.flagged,
            saved_at: r.saved_at,
        })
        .collect();
    Ok(Attempt {
        status: c.status(),
        exam_name: exam_name(conn).await?,
        item_count: c.item_count,
        started_at: started,
        deadline_at: deadline,
        server_now: super::now(),
        items,
        responses,
    })
}

/// Finalise a timed-out attempt in place (and refresh bank stats in the background).
async fn close_if_expired(st: &AppState, conn: &mut PgConnection, c: &mut Ctx) -> ApiResult<()> {
    let now = super::now();
    if c.expired(now) {
        if let (Some(aid), Some(deadline)) = (c.attempt_id, c.deadline_at) {
            if let Some(f) = store::finalize_attempt(conn, aid, "timeout", deadline).await? {
                store::spawn_refresh(st, f);
            }
            c.submitted_at = Some(deadline);
            c.submit_reason = Some("timeout".into());
        }
    }
    Ok(())
}

#[utoipa::path(get, path = "/api/delivery/attempt", tag = "delivery", operation_id = "getAttempt", security(("attemptSession" = [])),
    responses((status = 200, description = "The attempt as the candidate may see it.", body = Attempt), R401, R409))]
pub async fn get_attempt(State(st): State<AppState>, auth: AttemptAuth) -> ApiResult<Api<Attempt>> {
    let mut conn = st.pool.acquire().await?;
    let mut c = ctx_for(&mut conn, auth.candidate_id).await?;
    close_if_expired(&st, &mut conn, &mut c).await?;
    Ok(Api(attempt_dto(&mut conn, &c).await?))
}

#[utoipa::path(post, path = "/api/delivery/attempt/start", tag = "delivery", operation_id = "startAttempt", security(("attemptSession" = [])),
    responses((status = 200, description = "The running attempt.", body = Attempt), R401, R403, R409))]
pub async fn start_attempt(State(st): State<AppState>, auth: AttemptAuth) -> ApiResult<Api<Attempt>> {
    let mut conn = st.pool.acquire().await?;
    let mut c = ctx_for(&mut conn, auth.candidate_id).await?;
    if c.attempt_id.is_none() {
        let now = super::now();
        if now < c.opens_at || now > c.closes_at {
            return Err(AppError::conflict("sitting-not-open", "This exam is not open right now."));
        }
        let deadline = now + Duration::minutes(allowed_minutes(c.duration_minutes, c.pct));
        sqlx::query!(
            "INSERT INTO attempts (candidate_id, form_id, started_at, deadline_at) VALUES ($1, $2, $3, $4) ON CONFLICT (candidate_id) DO NOTHING",
            auth.candidate_id,
            c.form_id,
            now,
            deadline
        )
        .execute(&mut *conn)
        .await?;
        c = ctx_for(&mut conn, auth.candidate_id).await?;
    }
    close_if_expired(&st, &mut conn, &mut c).await?;
    if c.submitted_at.is_some() {
        return Err(AppError::conflict("attempt-submitted", "This exam has already been submitted."));
    }
    Ok(Api(attempt_dto(&mut conn, &c).await?))
}

#[utoipa::path(put, path = "/api/delivery/attempt/responses/{position}", tag = "delivery", operation_id = "saveResponse",
    security(("attemptSession" = [])), params(("position" = i32, Path, minimum = 1, maximum = 300)), request_body = ResponseSave,
    responses((status = 200, description = "Saved state for the position.", body = ResponseState), R400, R401, R403, R404, R409))]
pub async fn save_response(
    State(st): State<AppState>,
    auth: AttemptAuth,
    ApiPath(position): ApiPath<i64>,
    ApiJson(b): ApiJson<ResponseSave>,
) -> ApiResult<Api<ResponseState>> {
    if !(1..=300).contains(&position) {
        return Err(AppError::BadRequest("position: must be between 1 and 300".into()));
    }
    let mut conn = st.pool.acquire().await?;
    let mut c = ctx_for(&mut conn, auth.candidate_id).await?;
    let Some(aid) = c.attempt_id else {
        return Err(AppError::conflict("attempt-not-started", "Start the exam first."));
    };
    close_if_expired(&st, &mut conn, &mut c).await?;
    if c.submitted_at.is_some() {
        return Err(AppError::conflict("attempt-closed", "Time is up or the exam was submitted; answers can no longer change."));
    }
    if position > c.item_count {
        return Err(AppError::not_found(format!("This exam has {} questions.", c.item_count)));
    }
    let now = super::now();
    // The CTE takes a share lock on the open attempt, so a concurrent submit/finalise serialises with this save.
    let saved = sqlx::query_scalar!(
        r#"WITH a AS (
             SELECT id FROM attempts WHERE id = $1 AND submitted_at IS NULL AND deadline_at + make_interval(secs => $6) >= $5 FOR SHARE
           )
           INSERT INTO responses (attempt_id, position, choice, flagged, saved_at)
           SELECT a.id, $2, $3, $4, $5 FROM a
           ON CONFLICT (attempt_id, position) DO UPDATE SET choice = EXCLUDED.choice, flagged = EXCLUDED.flagged, saved_at = EXCLUDED.saved_at
           RETURNING saved_at"#,
        aid,
        position as i16,
        b.choice.map(OptionLabel::as_str),
        b.flagged,
        now,
        GRACE_SECS as f64
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| AppError::conflict("attempt-closed", "Time is up or the exam was submitted; answers can no longer change."))?;
    Ok(Api(ResponseState { position: position as i32, choice: b.choice, flagged: b.flagged, saved_at: saved }))
}

#[derive(Serialize, ToSchema)]
pub struct SubmitResult {
    #[schema(value_type = String, example = "submitted")]
    pub status: &'static str,
    pub submitted_at: DateTime<Utc>,
    /// candidate | timeout
    #[schema(value_type = String)]
    pub reason: &'static str,
    pub answered: i64,
    pub item_count: i64,
}

#[utoipa::path(post, path = "/api/delivery/attempt/submit", tag = "delivery", operation_id = "submitAttempt", security(("attemptSession" = [])),
    responses((status = 200, description = "Submitted.", body = SubmitResult), R401, R403, R409))]
pub async fn submit_attempt(State(st): State<AppState>, auth: AttemptAuth) -> ApiResult<Api<SubmitResult>> {
    let mut tx = st.pool.begin().await?;
    let c = ctx_for(&mut tx, auth.candidate_id).await?;
    let (Some(aid), Some(deadline)) = (c.attempt_id, c.deadline_at) else {
        return Err(AppError::conflict("attempt-not-started", "Start the exam first."));
    };
    let mut refresh = None;
    let (submitted_at, reason) = match c.submitted_at {
        Some(t) => (t, if c.submit_reason.as_deref() == Some("timeout") { "timeout" } else { "candidate" }),
        None => {
            let now = super::now();
            let (at, reason) = if now > deadline { (deadline, "timeout") } else { (now, "candidate") };
            refresh = store::finalize_attempt(&mut tx, aid, reason, at).await?;
            if refresh.is_none() {
                // Someone else closed it in the meantime; report what was stored.
                let r = sqlx::query!(r#"SELECT submitted_at AS "submitted_at!", submit_reason AS "reason!" FROM attempts WHERE id = $1"#, aid)
                    .fetch_one(&mut *tx)
                    .await?;
                (r.submitted_at, if r.reason == "timeout" { "timeout" } else { "candidate" })
            } else {
                (at, reason)
            }
        }
    };
    let answered =
        sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM responses WHERE attempt_id = $1 AND choice IS NOT NULL"#, aid).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    if let Some(f) = refresh {
        store::spawn_refresh(&st, f);
    }
    Ok(Api(SubmitResult { status: "submitted", submitted_at, reason, answered, item_count: c.item_count }))
}
