//! Minimal OIDC provider: discovery, JWKS, authorize (code + PKCE S256), token, userinfo.

use crate::auth::{AuthUser, ClientIp, CurrentSession};
use crate::crypto::{b64_decode, b64url, ct_eq, generate_signing_key, pkce_matches, random_bytes, random_token, seal, sha256, unseal, Keys};
use crate::error::{AppError, AppResult};
use crate::snapshot;
use crate::state::AppState;
use axum::extract::rejection::FormRejection;
use axum::extract::{Query, RawQuery, State};
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, LOCATION, PRAGMA, USER_AGENT, WWW_AUTHENTICATE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use chrono::Utc;
use ed25519_dalek::{SigningKey, VerifyingKey};
use lintel_policy::{platform_from_user_agent, resolve_zone, Context, Outcome, Risk};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

const TOKEN_TTL: i64 = 600;

pub async fn load_or_create_keys(pool: &PgPool, secret: &str) -> Result<Keys, String> {
    let existing = sqlx::query!("SELECT kid FROM signing_keys WHERE status = 'active'")
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?;
    if existing.is_none() {
        let sk = generate_signing_key();
        let suffix: String = random_bytes::<2>().iter().map(|b| format!("{b:02x}")).collect();
        let kid = format!("{}-{suffix}", Utc::now().format("%Y-%m-%d"));
        let sealed = seal(secret, &sk.to_bytes())?;
        sqlx::query!(
            r#"INSERT INTO signing_keys (kid, public_key, private_key_sealed) VALUES ($1, $2, $3)
               ON CONFLICT (status) WHERE status = 'active' DO NOTHING"#,
            kid,
            sk.verifying_key().to_bytes().to_vec(),
            sealed
        )
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    }
    let row = sqlx::query!("SELECT kid, public_key, private_key_sealed FROM signing_keys WHERE status = 'active'")
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
    let raw: [u8; 32] = unseal(secret, &row.private_key_sealed)?.try_into().map_err(|_| "bad private key length".to_string())?;
    let signing = SigningKey::from_bytes(&raw);
    if signing.verifying_key().to_bytes().as_slice() != row.public_key.as_slice() {
        return Err("signing key does not match its public key".into());
    }
    let mut public = Vec::new();
    for r in sqlx::query!(
        r#"SELECT kid, public_key FROM signing_keys
           WHERE status = 'active' OR (status = 'retired' AND retired_at > now() - interval '24 hours') ORDER BY created_at DESC"#
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?
    {
        let b: [u8; 32] = r.public_key.try_into().map_err(|_| "bad public key length".to_string())?;
        public.push((r.kid, VerifyingKey::from_bytes(&b).map_err(|e| e.to_string())?));
    }
    Ok(Keys { kid: row.kid, signing, public })
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct OidcDiscovery {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub userinfo_endpoint: String,
    pub jwks_uri: String,
    pub response_types_supported: Vec<String>,
    pub grant_types_supported: Vec<String>,
    pub subject_types_supported: Vec<String>,
    pub id_token_signing_alg_values_supported: Vec<String>,
    pub scopes_supported: Vec<String>,
    pub token_endpoint_auth_methods_supported: Vec<String>,
    pub code_challenge_methods_supported: Vec<String>,
    pub claims_supported: Vec<String>,
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[utoipa::path(get, path = "/oidc/.well-known/openid-configuration", tag = "oidc", responses((status = 200, body = OidcDiscovery)))]
pub async fn discovery(State(st): State<AppState>) -> Json<OidcDiscovery> {
    let iss = st.cfg.issuer();
    Json(OidcDiscovery {
        authorization_endpoint: format!("{iss}/authorize"),
        token_endpoint: format!("{iss}/token"),
        userinfo_endpoint: format!("{iss}/userinfo"),
        jwks_uri: format!("{iss}/jwks"),
        issuer: iss,
        response_types_supported: strs(&["code"]),
        grant_types_supported: strs(&["authorization_code"]),
        subject_types_supported: strs(&["public"]),
        id_token_signing_alg_values_supported: strs(&["EdDSA"]),
        scopes_supported: strs(&["openid", "email", "profile"]),
        token_endpoint_auth_methods_supported: strs(&["client_secret_basic", "client_secret_post"]),
        code_challenge_methods_supported: strs(&["S256"]),
        claims_supported: strs(&["sub", "email", "name"]),
    })
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Jwk {
    pub kty: String,
    pub crv: String,
    pub x: String,
    pub kid: String,
    pub alg: String,
    #[serde(rename = "use")]
    pub use_: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Jwks {
    pub keys: Vec<Jwk>,
}

#[utoipa::path(get, path = "/oidc/jwks", tag = "oidc", responses((status = 200, body = Jwks)))]
pub async fn jwks(State(st): State<AppState>) -> Json<Jwks> {
    Json(Jwks {
        keys: st
            .keys
            .public
            .iter()
            .map(|(kid, k)| Jwk {
                kty: "OKP".into(),
                crv: "Ed25519".into(),
                x: b64url(k.as_bytes()),
                kid: kid.clone(),
                alg: "EdDSA".into(),
                use_: "sig".into(),
            })
            .collect(),
    })
}

/// Percent-encodes everything except RFC 3986 unreserved characters.
pub fn pct(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn pct_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| (b as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn redirect(to: &str) -> Response {
    let mut res = StatusCode::FOUND.into_response();
    if let Ok(v) = HeaderValue::from_str(to) {
        res.headers_mut().insert(LOCATION, v);
    }
    res.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

fn with_params(base: &str, params: &[(&str, Option<&str>)]) -> String {
    let mut url = base.to_string();
    let mut sep = if base.contains('?') { '&' } else { '?' };
    for (k, v) in params {
        if let Some(v) = v {
            url.push(sep);
            url.push_str(k);
            url.push('=');
            url.push_str(&pct(v));
            sep = '&';
        }
    }
    url
}

#[derive(Debug, Deserialize)]
pub struct AuthorizeQuery {
    pub response_type: Option<String>,
    pub client_id: Option<String>,
    pub redirect_uri: Option<String>,
    pub scope: Option<String>,
    pub state: Option<String>,
    pub nonce: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
    pub interaction: Option<Uuid>,
}

fn invalid_client(detail: &str) -> AppError {
    AppError::BadRequest { code: "invalid-client", title: "Unknown client or redirect URI", detail: detail.into() }
}

fn factor_fits(required: Option<&str>, used: Option<&str>) -> bool {
    match (required.unwrap_or("any"), used) {
        (_, None) => false,
        ("any", Some(_)) => true,
        (r, Some(u)) => r == u,
    }
}

async fn issue_code(st: &AppState, authz_id: Uuid) -> AppResult<String> {
    let code = random_token();
    sqlx::query!(
        r#"UPDATE oidc_authorizations SET status = 'code_issued', code_hash = $2, expires_at = now() + interval '60 seconds'
           WHERE id = $1"#,
        authz_id,
        sha256(code.as_bytes())
    )
    .execute(&st.pool)
    .await?;
    Ok(code)
}

fn signin_redirect(raw_query: &str) -> Response {
    redirect(&format!("/signin?return_to={}", pct(&format!("/oidc/authorize?{raw_query}"))))
}

#[utoipa::path(get, path = "/oidc/authorize", tag = "oidc",
    params(("response_type" = Option<String>, Query), ("client_id" = Option<String>, Query), ("redirect_uri" = Option<String>, Query),
           ("scope" = Option<String>, Query), ("state" = Option<String>, Query), ("nonce" = Option<String>, Query),
           ("code_challenge" = Option<String>, Query), ("code_challenge_method" = Option<String>, Query), ("interaction" = Option<Uuid>, Query)),
    responses((status = 302, description = "Redirect to sign-in, MFA step, or the client's redirect_uri."), (status = 400, body = crate::error::Problem)))]
pub async fn authorize(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    q: Result<Query<AuthorizeQuery>, axum::extract::rejection::QueryRejection>,
    sess: Option<AuthUserOpt>,
) -> AppResult<Response> {
    let raw = raw.unwrap_or_default();
    let Ok(Query(q)) = q else { return Err(invalid_client("Malformed authorization request.")) };
    let sess = sess.and_then(|s| s.0);

    if let Some(interaction) = q.interaction {
        return resume(&st, interaction, sess, &raw).await;
    }

    // 1. Client + redirect_uri: never redirect on failure.
    let client_id = q.client_id.as_deref().unwrap_or("");
    let app = sqlx::query!("SELECT id, display_name, redirect_uris, policy_id FROM apps WHERE client_id = $1", client_id)
        .fetch_optional(&st.pool)
        .await?
        .ok_or_else(|| invalid_client("Unknown client_id."))?;
    let redirect_uri = q.redirect_uri.clone().unwrap_or_default();
    if !app.redirect_uris.iter().any(|u| u == &redirect_uri) {
        return Err(invalid_client("redirect_uri is not registered for this client."));
    }
    let state = q.state.as_deref();
    let err = |code: &str, desc: &str| {
        Ok(redirect(&with_params(&redirect_uri, &[("error", Some(code)), ("error_description", Some(desc)), ("state", state)])))
    };

    // 2. Request parameters (errors go back to the client).
    if q.response_type.as_deref() != Some("code") {
        return err("unsupported_response_type", "Only response_type=code is supported.");
    }
    let scope = q.scope.clone().unwrap_or_default();
    let scopes: Vec<&str> = scope.split_whitespace().collect();
    if !scopes.contains(&"openid") {
        return err("invalid_scope", "scope must include openid.");
    }
    let challenge = q.code_challenge.clone().unwrap_or_default();
    let challenge_ok = (43..=128).contains(&challenge.len())
        && challenge.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'));
    if !challenge_ok || q.code_challenge_method.as_deref() != Some("S256") {
        return err("invalid_request", "PKCE with code_challenge_method=S256 is required.");
    }
    if state.is_some_and(|s| s.len() > 1024) || q.nonce.as_deref().is_some_and(|n| n.len() > 1024) {
        return err("invalid_request", "state or nonce is too long.");
    }

    // 3. Session.
    let Some(sess) = sess else { return Ok(signin_redirect(&raw)) };

    // 4. Context + engine decision on the app's PUBLISHED policy.
    let subj = snapshot::load_subject(&st.pool, sess.user_id).await?.ok_or(AppError::Unauthenticated("Your session has expired."))?;
    let app_info = snapshot::load_app(&st.pool, app.id).await?.ok_or(AppError::NotFound("No app with that id."))?;
    let zones = snapshot::load_zones(&st.pool).await?;
    let zone_id = match ip {
        Some(ip) => resolve_zone(ip, &zones.nets, zones.default_id),
        None => zones.default_id,
    };
    let header = |name: &Option<String>| name.as_ref().and_then(|h| headers.get(h.as_str())).and_then(|v| v.to_str().ok()).map(str::trim);
    let country = header(&st.cfg.country_header)
        .map(str::to_ascii_uppercase)
        .filter(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()))
        .unwrap_or_else(|| subj.country.clone());
    let risk = header(&st.cfg.risk_header).and_then(Risk::parse).unwrap_or(Risk::Low);
    let ua = headers.get(USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    let platform = platform_from_user_agent(ua);
    let ctx = Context { zone_id, country, platform, risk };
    let published = snapshot::published(&st.pool, app.policy_id).await?;
    let names = snapshot::load_names(&st.pool).await?;
    let (decision, trace) = lintel_policy::evaluate(&published.set, &subj, &app_info.app, &ctx, &names);

    let context_json = serde_json::json!({
        "ip": ip.map(|i| i.to_string()),
        "zone_id": zone_id,
        "zone_name": zones.names.get(&zone_id),
        "country": ctx.country,
        "platform": ctx.platform,
        "risk": ctx.risk,
        "user_agent": ua.chars().take(256).collect::<String>(),
    });
    sqlx::query!(
        r#"INSERT INTO audit_events (id, type, action, user_id, app_id, policy_id, policy_version, outcome, reason,
                                     matched_rule_id, matched_rule_name, context, trace)
           VALUES ($1, 'signin', 'signin', $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)"#,
        Uuid::now_v7(),
        subj.id,
        app.id,
        app.policy_id,
        published.version,
        decision.outcome.as_str(),
        decision.reason.as_str(),
        decision.matched_rule_id,
        decision.matched_rule_name,
        context_json,
        serde_json::to_value(&trace)?
    )
    .execute(&st.pool)
    .await?;
    sqlx::query!("UPDATE users SET last_signin_at = now() WHERE id = $1", subj.id).execute(&st.pool).await?;

    if decision.outcome == Outcome::Deny {
        return err("access_denied", "Sign-in was denied by policy.");
    }
    let required = (decision.outcome == Outcome::Mfa).then(|| decision.factor.map(|f| f.as_str()).unwrap_or("any"));
    let mfa_ok = match (decision.outcome, decision.frequency, decision.hours) {
        (Outcome::Mfa, Some(lintel_policy::Frequency::Hours), Some(h)) => {
            factor_fits(required, sess.mfa_factor.as_deref())
                && sess.mfa_verified_at.is_some_and(|t| t > Utc::now() - chrono::Duration::hours(i64::from(h)))
        }
        _ => false,
    };
    let id = Uuid::now_v7();
    let pending = decision.outcome == Outcome::Mfa && !mfa_ok;
    sqlx::query!(
        r#"INSERT INTO oidc_authorizations (id, app_id, user_id, session_id, status, redirect_uri, scope, state, nonce,
                                            code_challenge, required_factor, expires_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now() + interval '5 minutes')"#,
        id,
        app.id,
        subj.id,
        sess.session_id,
        if pending { "pending_mfa" } else { "code_issued" },
        redirect_uri,
        scopes.join(" "),
        q.state,
        q.nonce,
        challenge,
        required
    )
    .execute(&st.pool)
    .await?;
    if pending {
        return Ok(redirect(&with_params(
            "/signin/mfa",
            &[("interaction", Some(&id.to_string())), ("factor", required), ("app", Some(&app.display_name))],
        )));
    }
    let code = issue_code(&st, id).await?;
    Ok(redirect(&with_params(&redirect_uri, &[("code", Some(&code)), ("state", state)])))
}

async fn resume(st: &AppState, interaction: Uuid, sess: Option<CurrentSession>, raw: &str) -> AppResult<Response> {
    let a = sqlx::query!(
        r#"SELECT a.user_id, a.redirect_uri, a.state, a.required_factor, a.created_at, ap.display_name
           FROM oidc_authorizations a JOIN apps ap ON ap.id = a.app_id
           WHERE a.id = $1 AND a.status = 'pending_mfa' AND a.expires_at > now()"#,
        interaction
    )
    .fetch_optional(&st.pool)
    .await?
    .ok_or_else(|| invalid_client("This sign-in has expired. Start again from the app."))?;
    let Some(sess) = sess else { return Ok(signin_redirect(raw)) };
    if sess.user_id != a.user_id {
        return Err(invalid_client("This sign-in belongs to another account."));
    }
    let verified = factor_fits(a.required_factor.as_deref(), sess.mfa_factor.as_deref())
        && sess.mfa_verified_at.is_some_and(|t| t >= a.created_at);
    if !verified {
        return Ok(redirect(&with_params(
            "/signin/mfa",
            &[("interaction", Some(&interaction.to_string())), ("factor", a.required_factor.as_deref()), ("app", Some(&a.display_name))],
        )));
    }
    let code = issue_code(st, interaction).await?;
    Ok(redirect(&with_params(&a.redirect_uri, &[("code", Some(&code)), ("state", a.state.as_deref())])))
}

/// Optional session (authorize works with or without one).
pub struct AuthUserOpt(pub Option<CurrentSession>);

impl<S: Send + Sync> axum::extract::OptionalFromRequestParts<S> for AuthUserOpt {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut axum::http::request::Parts, s: &S) -> Result<Option<Self>, Self::Rejection> {
        Ok(Some(AuthUserOpt(
            <AuthUser as axum::extract::FromRequestParts<S>>::from_request_parts(parts, s).await.ok().map(|a| a.0),
        )))
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TokenRequest {
    pub grant_type: Option<String>,
    pub code: Option<String>,
    pub redirect_uri: Option<String>,
    pub code_verifier: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TokenResponse {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub scope: String,
    pub id_token: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct OAuthError {
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_description: Option<String>,
}

fn oauth_err(status: StatusCode, error: &str, desc: &str, www: Option<&'static str>) -> Response {
    let mut res = (status, Json(OAuthError { error: error.into(), error_description: Some(desc.into()) })).into_response();
    res.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res.headers_mut().insert(PRAGMA, HeaderValue::from_static("no-cache"));
    if let Some(w) = www {
        res.headers_mut().insert(WWW_AUTHENTICATE, HeaderValue::from_static(w));
    }
    res
}

#[derive(Serialize, Deserialize)]
struct IdClaims {
    iss: String,
    sub: String,
    aud: String,
    exp: i64,
    iat: i64,
    auth_time: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    nonce: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    amr: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct AccessClaims {
    iss: String,
    sub: String,
    aud: String,
    client_id: String,
    scope: String,
    exp: i64,
    iat: i64,
    jti: String,
}

fn basic_credentials(headers: &HeaderMap) -> Option<(String, String)> {
    let v = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let enc = v.strip_prefix("Basic ").or_else(|| v.strip_prefix("basic "))?;
    let dec = String::from_utf8(b64_decode(enc.trim())?).ok()?;
    let (id, secret) = dec.split_once(':')?;
    Some((pct_decode(id), pct_decode(secret)))
}

#[utoipa::path(post, path = "/oidc/token", tag = "oidc", request_body(content = TokenRequest, content_type = "application/x-www-form-urlencoded"),
    responses((status = 200, body = TokenResponse), (status = 400, body = OAuthError), (status = 401, body = OAuthError)))]
pub async fn token(State(st): State<AppState>, headers: HeaderMap, form: Result<Form<TokenRequest>, FormRejection>) -> Response {
    match token_inner(&st, &headers, form).await {
        Ok(r) => r,
        Err(e) => e.into_response(),
    }
}

async fn token_inner(st: &AppState, headers: &HeaderMap, form: Result<Form<TokenRequest>, FormRejection>) -> AppResult<Response> {
    let Ok(Form(f)) = form else {
        return Ok(oauth_err(StatusCode::BAD_REQUEST, "invalid_request", "Send an application/x-www-form-urlencoded body.", None));
    };
    let basic = basic_credentials(headers);
    let used_basic = basic.is_some();
    let (client_id, secret) = match (basic, f.client_id.clone(), f.client_secret.clone()) {
        (Some(c), _, _) => c,
        (None, Some(id), Some(s)) => (id, s),
        _ => return Ok(oauth_err(StatusCode::UNAUTHORIZED, "invalid_client", "Client authentication required.", Some("Basic realm=\"lintel\""))),
    };
    let app = sqlx::query!("SELECT id, client_secret_hash FROM apps WHERE client_id = $1", client_id).fetch_optional(&st.pool).await?;
    let given = sha256(secret.as_bytes());
    let dummy = [0u8; 32];
    let (app_id, ok) = match &app {
        Some(a) => (Some(a.id), ct_eq(&given, &a.client_secret_hash)),
        None => {
            // Same work for unknown clients.
            let _ = ct_eq(&given, &dummy);
            (None, false)
        }
    };
    let Some(app_id) = app_id.filter(|_| ok) else {
        let www = if used_basic { Some("Basic realm=\"lintel\"") } else { None };
        return Ok(oauth_err(StatusCode::UNAUTHORIZED, "invalid_client", "Client authentication failed.", www));
    };
    if f.grant_type.as_deref() != Some("authorization_code") {
        return Ok(oauth_err(StatusCode::BAD_REQUEST, "unsupported_grant_type", "Only authorization_code is supported.", None));
    }
    let (Some(code), Some(redirect_uri), Some(verifier)) = (f.code, f.redirect_uri, f.code_verifier) else {
        return Ok(oauth_err(StatusCode::BAD_REQUEST, "invalid_request", "code, redirect_uri and code_verifier are required.", None));
    };
    if !(43..=128).contains(&verifier.len()) {
        return Ok(oauth_err(StatusCode::BAD_REQUEST, "invalid_request", "code_verifier must be 43-128 characters.", None));
    }
    // Single use: the status flip happens in one UPDATE; a replay finds no 'code_issued' row.
    let a = sqlx::query!(
        r#"UPDATE oidc_authorizations SET status = 'redeemed', redeemed_at = now()
           WHERE code_hash = $1 AND app_id = $2 AND status = 'code_issued' AND expires_at > now()
           RETURNING user_id, redirect_uri, scope, nonce, code_challenge, required_factor, session_id, created_at"#,
        sha256(code.as_bytes()),
        app_id
    )
    .fetch_optional(&st.pool)
    .await?;
    let Some(a) = a else {
        return Ok(oauth_err(StatusCode::BAD_REQUEST, "invalid_grant", "Authorization code expired or already used.", None));
    };
    if !ct_eq(a.redirect_uri.as_bytes(), redirect_uri.as_bytes()) || !pkce_matches(&verifier, &a.code_challenge) {
        return Ok(oauth_err(StatusCode::BAD_REQUEST, "invalid_grant", "redirect_uri or code_verifier does not match.", None));
    }
    let u = sqlx::query!(
        r#"SELECT u.email, u.display_name, u.status, s.created_at AS "session_created?"
           FROM users u LEFT JOIN sessions s ON s.id = $2 WHERE u.id = $1"#,
        a.user_id,
        a.session_id
    )
    .fetch_optional(&st.pool)
    .await?;
    let Some(u) = u.filter(|u| u.status == "active") else {
        return Ok(oauth_err(StatusCode::BAD_REQUEST, "invalid_grant", "The user can no longer sign in.", None));
    };
    let now = Utc::now().timestamp();
    let scopes: Vec<&str> = a.scope.split(' ').collect();
    let iss = st.cfg.issuer();
    let mut amr = vec!["pwd".to_string()];
    if a.required_factor.is_some() {
        amr.push("mfa".into());
    }
    let id_claims = IdClaims {
        iss: iss.clone(),
        sub: a.user_id.to_string(),
        aud: client_id.clone(),
        exp: now + TOKEN_TTL,
        iat: now,
        auth_time: u.session_created.unwrap_or(a.created_at).timestamp(),
        nonce: a.nonce,
        email: scopes.contains(&"email").then(|| u.email.clone()),
        name: scopes.contains(&"profile").then(|| u.display_name.clone()),
        amr,
    };
    let at_claims = AccessClaims {
        iss,
        sub: a.user_id.to_string(),
        aud: client_id.clone(),
        client_id,
        scope: a.scope.clone(),
        exp: now + TOKEN_TTL,
        iat: now,
        jti: Uuid::now_v7().to_string(),
    };
    let id_token = st.keys.sign_jwt("JWT", &id_claims).map_err(AppError::Internal)?;
    let access_token = st.keys.sign_jwt("at+jwt", &at_claims).map_err(AppError::Internal)?;
    let mut res = Json(TokenResponse { access_token, token_type: "Bearer".into(), expires_in: TOKEN_TTL, scope: a.scope, id_token })
        .into_response();
    res.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res.headers_mut().insert(PRAGMA, HeaderValue::from_static("no-cache"));
    Ok(res)
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Userinfo {
    pub sub: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_verified: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

const BEARER_INVALID: &str = "Bearer error=\"invalid_token\"";

#[utoipa::path(get, path = "/oidc/userinfo", tag = "oidc", responses((status = 200, body = Userinfo), (status = 401, body = OAuthError)))]
pub async fn userinfo(State(st): State<AppState>, headers: HeaderMap) -> Response {
    let invalid = || oauth_err(StatusCode::UNAUTHORIZED, "invalid_token", "The access token is invalid or expired.", Some(BEARER_INVALID));
    let token = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .map(str::trim);
    let Some(token) = token else {
        return oauth_err(StatusCode::UNAUTHORIZED, "invalid_token", "Bearer token required.", Some("Bearer"));
    };
    let Some(claims) = st.keys.verify_jwt::<AccessClaims>(token, "at+jwt") else { return invalid() };
    if claims.iss != st.cfg.issuer() || claims.exp <= Utc::now().timestamp() {
        return invalid();
    }
    let Ok(sub) = Uuid::parse_str(&claims.sub) else { return invalid() };
    let user = match sqlx::query!("SELECT email, display_name, status FROM users WHERE id = $1", sub).fetch_optional(&st.pool).await {
        Ok(u) => u,
        Err(e) => return AppError::from(e).into_response(),
    };
    let Some(u) = user.filter(|u| u.status == "active") else { return invalid() };
    let scopes: Vec<&str> = claims.scope.split(' ').collect();
    let email = scopes.contains(&"email");
    let mut res = Json(Userinfo {
        sub: claims.sub,
        email: email.then_some(u.email),
        email_verified: email.then_some(true),
        name: scopes.contains(&"profile").then_some(u.display_name),
    })
    .into_response();
    res.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pct_roundtrip_and_params() {
        assert_eq!(pct("a b/c?d=e&f"), "a%20b%2Fc%3Fd%3De%26f");
        assert_eq!(pct_decode("a%20b%3A+c"), "a b: c");
        assert_eq!(with_params("https://x/cb?a=1", &[("code", Some("z")), ("state", None)]), "https://x/cb?a=1&code=z");
        assert!(factor_fits(Some("any"), Some("totp")));
        assert!(!factor_fits(Some("webauthn"), Some("totp")));
        assert!(!factor_fits(None, None));
    }
}
