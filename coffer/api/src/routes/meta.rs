//! Meta, auth and principals.

use axum::extract::{Request, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::audit;
use crate::auth::{self, Ctx, CurrentUser};
use crate::dto::*;
use crate::engine::Snapshot;
use crate::error::{ApiError, ApiResult, Problem};
use crate::extract::{Json, Query};
use crate::state::AppState;
use crate::types::PrincipalKind;

#[utoipa::path(get, path = "/meta", operation_id = "getMeta", security(()),
    responses((status = 200, body = Meta), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn get_meta(State(state): State<AppState>) -> axum::Json<Meta> {
    axum::Json(Meta {
        version: env!("CARGO_PKG_VERSION").into(),
        public_origin: state.cfg.public_origin.clone(),
        demo_email: state.demo_email(),
    })
}

const EMAIL_WINDOW_FAILS: i64 = 5;
const IP_WINDOW_FAILS: i64 = 20;
const WINDOW_SECS: i64 = 15 * 60;

/// Seconds to wait, or None when under both limits. Any DB error propagates (fails closed).
async fn rate_limited(state: &AppState, email: &str, ip: Option<&str>) -> ApiResult<Option<u64>> {
    let r = sqlx::query!(
        r#"SELECT
             (SELECT count(*) FROM login_attempts WHERE email_lower = $1 AND NOT succeeded
                AND attempted_at > now() - make_interval(secs => $3)) AS "email_fails!",
             (SELECT min(attempted_at) FROM (SELECT attempted_at FROM login_attempts WHERE email_lower = $1 AND NOT succeeded
                AND attempted_at > now() - make_interval(secs => $3) ORDER BY attempted_at DESC LIMIT $4) e) AS email_oldest,
             (SELECT count(*) FROM login_attempts WHERE $2::text IS NOT NULL AND ip = $2::text::inet AND NOT succeeded
                AND attempted_at > now() - make_interval(secs => $3)) AS "ip_fails!",
             (SELECT min(attempted_at) FROM (SELECT attempted_at FROM login_attempts WHERE $2::text IS NOT NULL AND ip = $2::text::inet
                AND NOT succeeded AND attempted_at > now() - make_interval(secs => $3) ORDER BY attempted_at DESC LIMIT $5) i) AS ip_oldest,
             now() AS "now!""#,
        email,
        ip,
        WINDOW_SECS as f64,
        EMAIL_WINDOW_FAILS,
        IP_WINDOW_FAILS
    )
    .fetch_one(&state.db)
    .await?;
    let wait = |oldest: Option<chrono::DateTime<chrono::Utc>>| -> u64 {
        oldest.map(|o| (o + chrono::Duration::seconds(WINDOW_SECS) - r.now).num_seconds().max(1) as u64).unwrap_or(WINDOW_SECS as u64)
    };
    if r.email_fails >= EMAIL_WINDOW_FAILS {
        return Ok(Some(wait(r.email_oldest)));
    }
    if r.ip_fails >= IP_WINDOW_FAILS {
        return Ok(Some(wait(r.ip_oldest)));
    }
    Ok(None)
}

async fn session_body(state: &AppState, user_id: Uuid, view_as: Option<Uuid>) -> ApiResult<Session> {
    let snap = Snapshot::load(&state.db, &[]).await?;
    let user = principal_dto(&snap, user_id).ok_or(ApiError::Unauthenticated)?;
    let is_admin = snap.principals.get(&user_id).is_some_and(|p| p.is_admin);
    let viewing_as = match view_as {
        Some(id) => Some(principal_dto(&snap, id).ok_or_else(|| ApiError::validation("X-View-As names an unknown principal."))?),
        None => None,
    };
    Ok(Session { user, is_admin, read_only: viewing_as.is_some(), viewing_as })
}

#[utoipa::path(post, path = "/auth/login", operation_id = "login", security(()), request_body = LoginRequest,
    responses((status = 200, body = Session),
        (status = 401, body = Problem, content_type = "application/problem+json"),
        (status = 429, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn login(State(state): State<AppState>, req: Request) -> ApiResult<Response> {
    let peer = auth::peer(req.extensions());
    let ip = auth::client_ip(state.cfg.trusted_proxy_hops, req.headers(), peer);
    let ua = req.headers().get(header::USER_AGENT).and_then(|v| v.to_str().ok()).map(str::to_string);
    let Json(body) = <Json<LoginRequest> as axum::extract::FromRequest<AppState>>::from_request(req, &state).await?;
    let email = body.email.trim().to_lowercase();
    if email.is_empty() || email.len() > 254 || body.password.is_empty() || body.password.len() > auth::MAX_PASSWORD_LEN {
        return Err(ApiError::InvalidCredentials);
    }
    let ip_s = ip.map(|i| i.to_string());
    if let Some(secs) = rate_limited(&state, &email, ip_s.as_deref()).await? {
        let mins = secs.div_ceil(60);
        return Err(ApiError::RateLimited {
            retry_after: secs,
            detail: format!("Too many sign-in attempts. Try again in {mins} minute{}.", if mins == 1 { "" } else { "s" }),
        });
    }
    let row = sqlx::query!(
        r#"SELECT u.principal_id, u.password_hash, p.name FROM users u JOIN principals p ON p.id = u.principal_id
           WHERE lower(u.email) = $1 AND u.disabled_at IS NULL"#,
        email
    )
    .fetch_optional(&state.db)
    .await?;
    let ok = auth::verify_password(&state, body.password, row.as_ref().and_then(|r| r.password_hash.clone())).await?;
    sqlx::query!(
        "INSERT INTO login_attempts (email_lower, ip, succeeded) VALUES ($1, $2::text::inet, $3)",
        email,
        ip_s,
        ok
    )
    .execute(&state.db)
    .await?;
    let Some(user) = row.filter(|_| ok) else {
        audit::record(
            &state.db,
            audit::Event {
                actor_id: None,
                actor_display: None,
                action: "auth.login_failed",
                target_kind: "session",
                target_id: None,
                target_display: &email,
                summary: format!("Failed sign-in for {email}"),
                detail: serde_json::json!({"email": email, "ip": ip_s}),
            },
        )
        .await?;
        return Err(ApiError::InvalidCredentials);
    };
    let cookie = auth::create_session(&state, user.principal_id, ip, ua).await?;
    audit::record(
        &state.db,
        audit::Event {
            actor_id: Some(user.principal_id),
            actor_display: Some(&user.name),
            action: "auth.login",
            target_kind: "session",
            target_id: None,
            target_display: &email,
            summary: format!("{} signed in", user.name),
            detail: serde_json::json!({"ip": ip_s}),
        },
    )
    .await?;
    let body = session_body(&state, user.principal_id, None).await?;
    let mut resp = axum::Json(body).into_response();
    resp.headers_mut().append(header::SET_COOKIE, auth::session_cookie(&state, &cookie, auth::SESSION_IDLE_SECS));
    Ok(resp)
}

#[utoipa::path(post, path = "/auth/logout", operation_id = "logout",
    responses((status = 204, description = "Signed out."), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn logout(State(state): State<AppState>, ctx: Ctx) -> ApiResult<Response> {
    let u: &CurrentUser = &ctx.user;
    sqlx::query!("DELETE FROM sessions WHERE id = $1", u.session_id).execute(&state.db).await?;
    audit::record(
        &state.db,
        audit::Event {
            actor_id: Some(u.id),
            actor_display: Some(&u.name),
            action: "auth.logout",
            target_kind: "session",
            target_id: None,
            target_display: &u.email,
            summary: format!("{} signed out", u.name),
            detail: serde_json::json!({}),
        },
    )
    .await?;
    let mut resp = StatusCode::NO_CONTENT.into_response();
    resp.headers_mut().append(header::SET_COOKIE, auth::session_cookie(&state, "", 0));
    Ok(resp)
}

#[utoipa::path(get, path = "/auth/session", operation_id = "getSession",
    responses((status = 200, body = Session), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn get_session(State(state): State<AppState>, ctx: Ctx) -> ApiResult<axum::Json<Session>> {
    Ok(axum::Json(session_body(&state, ctx.user.id, ctx.view_as).await?))
}

pub fn principal_ref(snap: &Snapshot, id: Uuid) -> Option<PrincipalRef> {
    let p = snap.principals.get(&id)?;
    Some(PrincipalRef { id, kind: p.kind, name: p.name.clone(), external: p.external })
}

pub fn principal_dto(snap: &Snapshot, id: Uuid) -> Option<Principal> {
    let p = snap.principals.get(&id)?;
    let mut out = Principal {
        id,
        kind: p.kind,
        name: p.name.clone(),
        external: p.external,
        email: None,
        organization: None,
        group_names: None,
        member_count: None,
        guest_member_count: None,
        owner: None,
    };
    match p.kind {
        PrincipalKind::User => {
            out.email = p.email.clone();
            out.organization = p.organization.clone();
            let mut names: Vec<String> = snap.user_groups.get(&id).into_iter().flatten().map(|g| snap.display(*g)).collect();
            names.sort();
            names.truncate(3);
            out.group_names = Some(names);
        }
        PrincipalKind::Group => {
            let m = snap.group_members.get(&id).map(Vec::as_slice).unwrap_or(&[]);
            out.member_count = Some(m.len() as i64);
            out.guest_member_count = Some(m.iter().filter(|u| snap.principals.get(u).is_some_and(|x| x.external)).count() as i64);
        }
        PrincipalKind::Agent => {
            out.owner = p.owner.and_then(|o| principal_ref(snap, o));
        }
    }
    Some(out)
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct PrincipalQuery {
    /// person = internal users, guest = external users.
    pub kind: Option<String>,
    /// Case-insensitive prefix match on name or email.
    pub q: Option<String>,
}

#[utoipa::path(get, path = "/principals", operation_id = "listPrincipals", params(PrincipalQuery),
    responses((status = 200, body = PrincipalList), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn list_principals(State(state): State<AppState>, ctx: Ctx, Query(q): Query<PrincipalQuery>) -> ApiResult<axum::Json<PrincipalList>> {
    if ctx.user.is_external {
        return Err(ApiError::Forbidden("Guests cannot browse the directory.".into()));
    }
    let filter = q.kind.as_deref();
    if filter.is_some_and(|k| !matches!(k, "person" | "guest" | "group" | "agent")) {
        return Err(ApiError::validation("kind must be person, guest, group or agent."));
    }
    let needle = q.q.as_deref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    if needle.as_ref().is_some_and(|n| n.chars().count() > 100) {
        return Err(ApiError::validation("q is limited to 100 characters."));
    }
    let snap = Snapshot::load(&state.db, &[]).await?;
    let mut rows: Vec<Principal> = snap
        .principals
        .iter()
        .filter(|(_, p)| match filter {
            Some("person") => p.kind == PrincipalKind::User && !p.external,
            Some("guest") => p.kind == PrincipalKind::User && p.external,
            Some("group") => p.kind == PrincipalKind::Group,
            Some("agent") => p.kind == PrincipalKind::Agent,
            _ => true,
        })
        .filter(|(_, p)| match &needle {
            None => true,
            Some(n) => p.name.to_lowercase().starts_with(n.as_str())
                || p.name.to_lowercase().split_whitespace().any(|w| w.starts_with(n.as_str()))
                || p.email.as_deref().is_some_and(|e| e.to_lowercase().starts_with(n.as_str())),
        })
        .filter_map(|(id, _)| principal_dto(&snap, *id))
        .collect();
    let order = |k: PrincipalKind| match k {
        PrincipalKind::User => 0,
        PrincipalKind::Group => 1,
        PrincipalKind::Agent => 2,
    };
    rows.sort_by(|a, b| order(a.kind).cmp(&order(b.kind)).then(a.external.cmp(&b.external)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(axum::Json(PrincipalList { principals: rows }))
}
