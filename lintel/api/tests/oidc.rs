//! OIDC provider end to end: discovery, JWKS, authorize (allow / deny / MFA), token, userinfo.

mod common;

use axum::http::{Method, StatusCode};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use common::*;
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXkdBjftJeZ4CVP";
const REDIRECT: &str = "http://localhost:9000/callback";

fn challenge() -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER.as_bytes()))
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn param(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| {
            let mut out = Vec::new();
            let b = v.as_bytes();
            let mut i = 0;
            while i < b.len() {
                if b[i] == b'%' && i + 2 < b.len() {
                    out.push(u8::from_str_radix(&v[i + 1..i + 3], 16).unwrap_or(b'?'));
                    i += 3;
                } else {
                    out.push(b[i]);
                    i += 1;
                }
            }
            String::from_utf8_lossy(&out).into_owned()
        })
    })
}

struct Client {
    client_id: String,
    secret: String,
}

/// Registers an app (via the API) assigned to `group`, guarded by `policy`.
async fn register(t: &T, admin: &str, name: &str, group: &str, policy: &str) -> Client {
    let g = t.group(group).await;
    let p = t.policy(policy).await;
    let r = t.post("/api/v1/apps", admin, json!({"display_name": name, "redirect_uris": [REDIRECT], "policy_id": p, "group_ids": [g]})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    Client { client_id: r.body["client_id"].as_str().unwrap().into(), secret: r.body["client_secret"].as_str().unwrap().into() }
}

fn authorize_url(client_id: &str) -> String {
    format!(
        "/oidc/authorize?response_type=code&client_id={client_id}&redirect_uri={}&scope=openid%20email%20profile&state=xyz&nonce=n-1&code_challenge={}&code_challenge_method=S256",
        enc(REDIRECT),
        challenge()
    )
}

/// Hosted sign-in for a non-admin, returning their session cookie.
async fn hosted_login(t: &T, email: &str, return_to: &str) -> String {
    let r = t.send(Req::new(Method::POST, "/api/v1/auth/login").json(json!({"email": email, "password": USER_PW, "return_to": return_to}))).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["redirect_to"], return_to);
    r.cookie().unwrap()
}

async fn token(t: &T, c: &Client, code: &str, verifier: &str) -> Resp {
    let basic = STANDARD.encode(format!("{}:{}", c.client_id, c.secret));
    t.send(
        Req::new(Method::POST, "/oidc/token")
            .no_origin()
            .header("authorization", &format!("Basic {basic}"))
            .form(&format!("grant_type=authorization_code&code={}&redirect_uri={}&code_verifier={verifier}", enc(code), enc(REDIRECT))),
    )
    .await
}

fn verify_jwt(jwks: &Value, jwt: &str) -> Value {
    let parts: Vec<&str> = jwt.split('.').collect();
    let header: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
    let key = jwks["keys"].as_array().unwrap().iter().find(|k| k["kid"] == header["kid"]).expect("kid in jwks");
    let x: [u8; 32] = URL_SAFE_NO_PAD.decode(key["x"].as_str().unwrap()).unwrap().try_into().unwrap();
    let vk = VerifyingKey::from_bytes(&x).unwrap();
    let sig: [u8; 64] = URL_SAFE_NO_PAD.decode(parts[2]).unwrap().try_into().unwrap();
    vk.verify_strict(format!("{}.{}", parts[0], parts[1]).as_bytes(), &Signature::from_bytes(&sig)).expect("valid signature");
    assert_eq!(header["alg"], "EdDSA");
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn discovery_and_jwks(pool: PgPool) {
    let t = T::seeded(pool).await;
    let r = t.send(Req::new(Method::GET, "/oidc/.well-known/openid-configuration")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["issuer"], "http://localhost:8080/oidc");
    assert_eq!(r.body["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(r.body["id_token_signing_alg_values_supported"], json!(["EdDSA"]));
    let r = t.send(Req::new(Method::GET, "/oidc/jwks")).await;
    let k = &r.body["keys"][0];
    assert_eq!((k["kty"].as_str(), k["crv"].as_str(), k["alg"].as_str(), k["use"].as_str()), (Some("OKP"), Some("Ed25519"), Some("EdDSA"), Some("sig")));
    // private key sealed at rest; a second boot reuses the same key
    let sealed: Vec<u8> = sqlx::query_scalar("SELECT private_key_sealed FROM signing_keys").fetch_one(&t.pool).await.unwrap();
    assert!(sealed.len() > 32 + 24);
    let t2 = T::new(t.pool.clone()).await;
    assert_eq!(t2.st.keys.kid, t.st.keys.kid);
    // error path: unknown OIDC path
    assert_eq!(t.send(Req::new(Method::GET, "/oidc/nope")).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "./migrations")]
async fn authorize_rejects_bad_clients_without_redirect(pool: PgPool) {
    let t = T::seeded(pool).await;
    let admin = t.admin().await;
    let c = register(&t, &admin, "RP", "Engineering", "Standard access").await;
    let r = t.send(Req::new(Method::GET, &authorize_url("lnt_unknown"))).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::BAD_REQUEST, "invalid-client"));
    let bad_uri = authorize_url(&c.client_id).replace(&enc(REDIRECT), &enc("http://localhost:9000/callback/extra"));
    let r = t.send(Req::new(Method::GET, &bad_uri)).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "redirect_uri must match exactly");
    // PKCE required: error goes back to the client
    let no_pkce = authorize_url(&c.client_id).replace("&code_challenge_method=S256", "&code_challenge_method=plain");
    let r = t.send(Req::new(Method::GET, &no_pkce)).await;
    assert_eq!(r.status, StatusCode::FOUND);
    assert!(r.location().starts_with(REDIRECT));
    assert_eq!(param(&r.location(), "error").as_deref(), Some("invalid_request"));
    assert_eq!(param(&r.location(), "state").as_deref(), Some("xyz"));
    let no_openid = authorize_url(&c.client_id).replace("scope=openid%20email%20profile", "scope=email");
    assert_eq!(param(&t.send(Req::new(Method::GET, &no_openid)).await.location(), "error").as_deref(), Some("invalid_scope"));
    // no session -> hosted sign-in
    let r = t.send(Req::new(Method::GET, &authorize_url(&c.client_id))).await;
    assert_eq!(r.status, StatusCode::FOUND);
    assert!(r.location().starts_with("/signin?return_to=%2Foidc%2Fauthorize%3F"), "{}", r.location());
}

#[sqlx::test(migrations = "./migrations")]
async fn allow_flow_code_token_userinfo(pool: PgPool) {
    let t = T::seeded(pool).await;
    let admin = t.admin().await;
    let c = register(&t, &admin, "RP", "Engineering", "Standard access").await;
    let (uid, email) = t.member_only_of("Engineering", true).await;
    let url = authorize_url(&c.client_id);
    let sess = hosted_login(&t, &email, &url).await;
    let r = t.send(Req::new(Method::GET, &url).cookie(&sess).header("user-agent", "Mozilla/5.0 (Windows NT 10.0)")).await;
    assert_eq!(r.status, StatusCode::FOUND);
    let loc = r.location();
    assert!(loc.starts_with(REDIRECT), "{loc}");
    assert_eq!(param(&loc, "state").as_deref(), Some("xyz"));
    let code = param(&loc, "code").expect("code");
    // audit event with trace
    let (outcome, trace): (String, Value) = sqlx::query_as("SELECT outcome, trace FROM audit_events WHERE type = 'signin' AND user_id = $1 ORDER BY occurred_at DESC LIMIT 1")
        .bind(uid).fetch_one(&t.pool).await.unwrap();
    assert_eq!(outcome, "allow");
    assert_eq!(trace["pre_checks"][1]["check"], "app_assigned");
    // the code itself is stored hashed
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM oidc_authorizations WHERE code_hash = convert_to($1, 'UTF8')").bind(&code).fetch_one(&t.pool).await.unwrap();
    assert_eq!(n, 0);

    // wrong verifier fails (and burns the code)
    let jwks = t.send(Req::new(Method::GET, "/oidc/jwks")).await.body;
    let r = token(&t, &c, &code, &"x".repeat(43)).await;
    assert_eq!((r.status, r.body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_grant")));
    let r = token(&t, &c, &code, VERIFIER).await;
    assert_eq!(r.body["error"], "invalid_grant", "single use even after a failed attempt");

    // fresh code, correct exchange
    let r = t.send(Req::new(Method::GET, &url).cookie(&sess)).await;
    let code = param(&r.location(), "code").unwrap();
    let r = token(&t, &c, &code, VERIFIER).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.headers.get("cache-control").and_then(|v| v.to_str().ok()), Some("no-store"));
    assert_eq!((r.body["token_type"].as_str(), r.body["expires_in"].as_i64()), (Some("Bearer"), Some(600)));
    let claims = verify_jwt(&jwks, r.body["id_token"].as_str().unwrap());
    assert_eq!(claims["sub"], uid.to_string());
    assert_eq!(claims["aud"], c.client_id);
    assert_eq!(claims["iss"], "http://localhost:8080/oidc");
    assert_eq!(claims["nonce"], "n-1");
    assert_eq!(claims["email"], email);
    assert_eq!(claims["amr"], json!(["pwd"]));
    let at = r.body["access_token"].as_str().unwrap().to_string();
    // replay
    let r = token(&t, &c, &code, VERIFIER).await;
    assert_eq!(r.body["error"], "invalid_grant");
    // userinfo
    let r = t.send(Req::new(Method::GET, "/oidc/userinfo").header("authorization", &format!("Bearer {at}"))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!((r.body["sub"].as_str(), r.body["email"].as_str(), r.body["email_verified"].as_bool()), (Some(uid.to_string().as_str()), Some(email.as_str()), Some(true)));
    // an ID token is not an access token
    let r = t.send(Req::new(Method::GET, "/oidc/userinfo").header("authorization", "Bearer abc.def.ghi")).await;
    assert_eq!((r.status, r.body["error"].as_str()), (StatusCode::UNAUTHORIZED, Some("invalid_token")));
    assert!(r.headers.get("www-authenticate").is_some());
    let r = t.send(Req::new(Method::GET, "/oidc/userinfo")).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn token_errors(pool: PgPool) {
    let t = T::seeded(pool).await;
    let admin = t.admin().await;
    let c = register(&t, &admin, "RP", "Engineering", "Standard access").await;
    let bad = Client { client_id: c.client_id.clone(), secret: "lsec_wrong".into() };
    let r = token(&t, &bad, "code", VERIFIER).await;
    assert_eq!((r.status, r.body["error"].as_str()), (StatusCode::UNAUTHORIZED, Some("invalid_client")));
    let r = t.send(Req::new(Method::POST, "/oidc/token").no_origin().form("grant_type=authorization_code&code=x")).await;
    assert_eq!(r.body["error"], "invalid_client");
    // client_secret_post + wrong grant type
    let f = format!("grant_type=password&client_id={}&client_secret={}", c.client_id, c.secret);
    let r = t.send(Req::new(Method::POST, "/oidc/token").no_origin().form(&f)).await;
    assert_eq!((r.status, r.body["error"].as_str()), (StatusCode::BAD_REQUEST, Some("unsupported_grant_type")));
    let f = format!("grant_type=authorization_code&client_id={}&client_secret={}&code=nope&redirect_uri={}&code_verifier={VERIFIER}", c.client_id, c.secret, enc(REDIRECT));
    let r = t.send(Req::new(Method::POST, "/oidc/token").no_origin().form(&f)).await;
    assert_eq!(r.body["error"], "invalid_grant");
    // expired code
    let (_, email) = t.member_only_of("Engineering", true).await;
    let url = authorize_url(&c.client_id);
    let sess = hosted_login(&t, &email, &url).await;
    let code = param(&t.send(Req::new(Method::GET, &url).cookie(&sess)).await.location(), "code").unwrap();
    sqlx::query("UPDATE oidc_authorizations SET expires_at = now() - interval '1 second'").execute(&t.pool).await.unwrap();
    assert_eq!(token(&t, &c, &code, VERIFIER).await.body["error"], "invalid_grant");
}

#[sqlx::test(migrations = "./migrations")]
async fn deny_flow_redirects_access_denied(pool: PgPool) {
    let t = T::seeded(pool).await;
    let admin = t.admin().await;
    let c = register(&t, &admin, "RP", "Engineering", "Standard access").await;
    let (uid, email) = t.member_only_of("Engineering", true).await;
    let url = authorize_url(&c.client_id);
    let sess = hosted_login(&t, &email, &url).await;
    let r = t.send(Req::new(Method::GET, &url).cookie(&sess).header("x-test-risk", "high")).await;
    assert_eq!(param(&r.location(), "error").as_deref(), Some("access_denied"));
    let (reason, rule): (String, String) = sqlx::query_as("SELECT reason, matched_rule_name FROM audit_events WHERE type = 'signin' AND user_id = $1 ORDER BY occurred_at DESC LIMIT 1")
        .bind(uid).fetch_one(&t.pool).await.unwrap();
    assert_eq!((reason.as_str(), rule.as_str()), ("rule", "Block high-risk sign-ins"));
    // not assigned: a Sales member on an Engineering-only app
    let (_, sales) = t.member_only_of("Sales", true).await;
    let sess = hosted_login(&t, &sales, &url).await;
    let r = t.send(Req::new(Method::GET, &url).cookie(&sess)).await;
    assert_eq!(param(&r.location(), "error").as_deref(), Some("access_denied"));
}

#[sqlx::test(migrations = "./migrations")]
async fn mfa_flow_with_simulated_approval(pool: PgPool) {
    let t = T::seeded(pool).await;
    let admin = t.admin().await;
    let c = register(&t, &admin, "RP", "Contractors", "Standard access").await;
    let (uid, email) = t.member_only_of("Contractors", true).await;
    let url = authorize_url(&c.client_id);
    let sess = hosted_login(&t, &email, &url).await;
    // Anywhere zone (no matching CIDR) -> "Contractors off-network need MFA"
    let r = t.send(Req::new(Method::GET, &url).cookie(&sess).ip([192, 0, 2, 10])).await;
    let loc = r.location();
    assert!(loc.starts_with("/signin/mfa?interaction="), "{loc}");
    assert_eq!(param(&loc, "factor").as_deref(), Some("any"));
    assert_eq!(param(&loc, "app").as_deref(), Some("RP"));
    let interaction = param(&loc, "interaction").unwrap();
    // resuming before approval goes back to the MFA page
    let r = t.send(Req::new(Method::GET, &format!("/oidc/authorize?interaction={interaction}")).cookie(&sess)).await;
    assert!(r.location().starts_with("/signin/mfa"));
    // another user cannot approve it
    let other = t.member_only_of("Contractors", false).await;
    let _ = other;
    let r = t.post("/api/v1/auth/mfa", &admin, json!({"interaction_id": interaction})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // approve
    let r = t.post("/api/v1/auth/mfa", &sess, json!({"interaction_id": interaction})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let resume = r.body["redirect_to"].as_str().unwrap().to_string();
    assert_eq!(resume, format!("/oidc/authorize?interaction={interaction}"));
    let r = t.send(Req::new(Method::GET, &resume).cookie(&sess)).await;
    let loc = r.location();
    assert!(loc.starts_with(REDIRECT), "{loc}");
    let code = param(&loc, "code").unwrap();
    let r = token(&t, &c, &code, VERIFIER).await;
    let jwks = t.send(Req::new(Method::GET, "/oidc/jwks")).await.body;
    let claims = verify_jwt(&jwks, r.body["id_token"].as_str().unwrap());
    assert_eq!(claims["amr"], json!(["pwd", "mfa"]));
    assert_eq!(claims["sub"], uid.to_string());
    // interaction is single use
    let r = t.send(Req::new(Method::GET, &resume).cookie(&sess)).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE type = 'signin' AND user_id = $1 AND outcome = 'mfa' AND occurred_at > now() - interval '1 minute'")
        .bind(uid).fetch_one(&t.pool).await.unwrap();
    assert_eq!(n, 1);
    let _ = Uuid::nil();
}

#[sqlx::test(migrations = "./migrations")]
async fn suspended_user_blocked_everywhere(pool: PgPool) {
    let t = T::seeded(pool).await;
    let admin = t.admin().await;
    let c = register(&t, &admin, "RP", "Engineering", "Standard access").await;
    let (uid, email) = t.member_only_of("Engineering", true).await;
    let url = authorize_url(&c.client_id);
    let sess = hosted_login(&t, &email, &url).await;
    let code = param(&t.send(Req::new(Method::GET, &url).cookie(&sess)).await.location(), "code").unwrap();
    let r = t.patch(&format!("/api/v1/users/{uid}"), &admin, json!({"status": "suspended"})).await;
    assert_eq!(r.status, StatusCode::OK);
    // session gone, outstanding code refused
    assert_eq!(t.get("/api/v1/auth/me", &sess).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(token(&t, &c, &code, VERIFIER).await.body["error"], "invalid_grant");
    let r = t.send(Req::new(Method::POST, "/api/v1/auth/login").json(json!({"email": email, "password": USER_PW, "return_to": url}))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}
