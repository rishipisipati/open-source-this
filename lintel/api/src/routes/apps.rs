//! Registered OIDC apps and network zones.

use crate::auth::AdminUser;
use crate::crypto::{random_base62, random_token, sha256};
use crate::dto::NamedRef;
use crate::error::{name_taken, unique_violation, AppError, AppResult};
use crate::extract::{ApiJson, ApiPath};
use crate::routes::audit_admin;
use crate::state::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::BTreeMap;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct App {
    pub id: Uuid,
    pub display_name: String,
    pub client_id: String,
    pub redirect_uris: Vec<String>,
    pub policy: NamedRef,
    pub group_ids: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AppCreated {
    #[serde(flatten)]
    pub app: App,
    pub client_secret: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AppList {
    pub items: Vec<App>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AppCreate {
    pub display_name: String,
    pub redirect_uris: Vec<String>,
    pub policy_id: Uuid,
    #[serde(default)]
    pub group_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AppPatch {
    pub display_name: Option<String>,
    pub redirect_uris: Option<Vec<String>>,
    pub policy_id: Option<Uuid>,
    pub group_ids: Option<Vec<Uuid>>,
}

/// https:// with a host, or http://localhost / http://127.0.0.1 (any port); no fragment, no whitespace.
pub fn valid_redirect_uri(u: &str) -> bool {
    if u.is_empty() || u.len() > 2000 || u.contains('#') || u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let rest = if let Some(r) = u.strip_prefix("https://") {
        r
    } else if let Some(r) = u.strip_prefix("http://") {
        let host = r.split(['/', '?']).next().unwrap_or("");
        let hostname = host.rsplit_once(':').map(|(h, p)| if p.chars().all(|c| c.is_ascii_digit()) { h } else { host }).unwrap_or(host);
        if hostname != "localhost" && hostname != "127.0.0.1" {
            return false;
        }
        r
    } else {
        return false;
    };
    let host = rest.split(['/', '?']).next().unwrap_or("");
    !host.is_empty() && !host.contains('@')
}

fn check_app_fields(
    errs: &mut BTreeMap<String, String>,
    name: Option<&str>,
    uris: Option<&[String]>,
    group_ids: Option<&[Uuid]>,
) {
    if let Some(n) = name {
        let n = n.trim();
        if n.is_empty() || n.chars().count() > 80 {
            errs.insert("display_name".into(), "Name must be 1-80 characters.".into());
        }
    }
    if let Some(u) = uris {
        if u.is_empty() || u.len() > 10 {
            errs.insert("redirect_uris".into(), "Add 1-10 redirect URIs.".into());
        }
        for (i, uri) in u.iter().enumerate() {
            if !valid_redirect_uri(uri) {
                errs.insert(
                    format!("redirect_uris.{i}"),
                    "Use an https:// URL (http:// only for localhost or 127.0.0.1), without a fragment.".into(),
                );
            }
        }
    }
    if let Some(g) = group_ids {
        if g.len() > 500 {
            errs.insert("group_ids".into(), "At most 500 groups.".into());
        }
    }
}

async fn validate_refs(pool: &PgPool, policy_id: Option<Uuid>, group_ids: Option<&[Uuid]>) -> AppResult<()> {
    let mut errs = BTreeMap::new();
    if let Some(p) = policy_id {
        if sqlx::query_scalar!("SELECT id FROM policies WHERE id = $1", p).fetch_optional(pool).await?.is_none() {
            errs.insert("policy_id".into(), "No policy with that id.".into());
        }
    }
    if let Some(g) = group_ids {
        let n = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM groups WHERE id = ANY($1)"#, g).fetch_one(pool).await?;
        if n as usize != g.len() {
            errs.insert("group_ids".into(), "One or more groups do not exist.".into());
        }
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(AppError::Validation(errs))
    }
}

async fn load_apps(pool: &PgPool, only: Option<Uuid>) -> AppResult<Vec<App>> {
    let rows = sqlx::query!(
        r#"SELECT a.id, a.display_name, a.client_id, a.redirect_uris, a.created_at, a.updated_at,
                  p.id AS policy_id, p.name AS policy_name,
                  COALESCE(array_agg(ag.group_id ORDER BY ag.group_id) FILTER (WHERE ag.group_id IS NOT NULL), '{}') AS "group_ids!"
           FROM apps a JOIN policies p ON p.id = a.policy_id
           LEFT JOIN app_groups ag ON ag.app_id = a.id
           WHERE ($1::uuid IS NULL OR a.id = $1)
           GROUP BY a.id, p.id
           ORDER BY lower(a.display_name), a.id"#,
        only
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| App {
            id: r.id,
            display_name: r.display_name,
            client_id: r.client_id,
            redirect_uris: r.redirect_uris,
            policy: NamedRef { id: r.policy_id, name: r.policy_name },
            group_ids: r.group_ids,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
        .collect())
}

async fn load_app(pool: &PgPool, id: Uuid) -> AppResult<App> {
    load_apps(pool, Some(id)).await?.into_iter().next().ok_or(AppError::NotFound("No app with that id."))
}

#[utoipa::path(get, path = "/api/v1/apps", tag = "apps",
    responses((status = 200, body = AppList), (status = 401, body = crate::error::Problem)))]
pub async fn list_apps(State(st): State<AppState>, _a: AdminUser) -> AppResult<Json<AppList>> {
    Ok(Json(AppList { items: load_apps(&st.pool, None).await? }))
}

fn dedup(v: Option<Vec<Uuid>>) -> Option<Vec<Uuid>> {
    v.map(|mut v| {
        v.sort();
        v.dedup();
        v
    })
}

#[utoipa::path(post, path = "/api/v1/apps", tag = "apps", request_body = AppCreate,
    responses((status = 201, body = AppCreated), (status = 409, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn create_app(
    State(st): State<AppState>,
    AdminUser(admin): AdminUser,
    ApiJson(b): ApiJson<AppCreate>,
) -> AppResult<(StatusCode, Json<AppCreated>)> {
    let group_ids = dedup(b.group_ids).unwrap_or_default();
    let mut errs = BTreeMap::new();
    check_app_fields(&mut errs, Some(&b.display_name), Some(&b.redirect_uris), Some(&group_ids));
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    validate_refs(&st.pool, Some(b.policy_id), Some(&group_ids)).await?;
    let id = Uuid::now_v7();
    let client_id = format!("lnt_{}", random_base62(10));
    let secret = format!("lsec_{}", random_token());
    let mut tx = st.pool.begin().await?;
    let res = sqlx::query!(
        "INSERT INTO apps (id, display_name, client_id, client_secret_hash, redirect_uris, policy_id) VALUES ($1, $2, $3, $4, $5, $6)",
        id,
        b.display_name.trim(),
        client_id,
        sha256(secret.as_bytes()),
        &b.redirect_uris,
        b.policy_id
    )
    .execute(&mut *tx)
    .await;
    if let Err(e) = res {
        return Err(if unique_violation(&e).is_some() { name_taken("app") } else { e.into() });
    }
    sqlx::query!(
        "INSERT INTO app_groups (app_id, group_id) SELECT $1, g FROM UNNEST($2::uuid[]) AS g ON CONFLICT DO NOTHING",
        id,
        &group_ids
    )
    .execute(&mut *tx)
    .await?;
    audit_admin(&mut tx, admin.user_id, "app.created", None, Some(id), Some(b.policy_id), serde_json::json!({})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(AppCreated { app: load_app(&st.pool, id).await?, client_secret: secret })))
}

#[utoipa::path(patch, path = "/api/v1/apps/{appId}", tag = "apps", params(("appId" = Uuid, Path)), request_body = AppPatch,
    responses((status = 200, body = App), (status = 404, body = crate::error::Problem),
              (status = 409, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn update_app(
    State(st): State<AppState>,
    AdminUser(admin): AdminUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(b): ApiJson<AppPatch>,
) -> AppResult<Json<App>> {
    if b.display_name.is_none() && b.redirect_uris.is_none() && b.policy_id.is_none() && b.group_ids.is_none() {
        return Err(AppError::field("body", "Provide at least one field to change."));
    }
    let group_ids = dedup(b.group_ids);
    let mut errs = BTreeMap::new();
    check_app_fields(&mut errs, b.display_name.as_deref(), b.redirect_uris.as_deref(), group_ids.as_deref());
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    load_app(&st.pool, id).await?;
    validate_refs(&st.pool, b.policy_id, group_ids.as_deref()).await?;
    let mut tx = st.pool.begin().await?;
    let res = sqlx::query!(
        r#"UPDATE apps SET display_name = COALESCE($2, display_name), redirect_uris = COALESCE($3, redirect_uris),
                  policy_id = COALESCE($4, policy_id), updated_at = now() WHERE id = $1"#,
        id,
        b.display_name.as_deref().map(str::trim),
        b.redirect_uris.as_deref(),
        b.policy_id
    )
    .execute(&mut *tx)
    .await;
    if let Err(e) = res {
        return Err(if unique_violation(&e).is_some() { name_taken("app") } else { e.into() });
    }
    if let Some(g) = &group_ids {
        sqlx::query!("DELETE FROM app_groups WHERE app_id = $1 AND NOT (group_id = ANY($2))", id, &g[..]).execute(&mut *tx).await?;
        sqlx::query!(
            "INSERT INTO app_groups (app_id, group_id) SELECT $1, g FROM UNNEST($2::uuid[]) AS g ON CONFLICT DO NOTHING",
            id,
            &g[..]
        )
        .execute(&mut *tx)
        .await?;
    }
    audit_admin(&mut tx, admin.user_id, "app.updated", None, Some(id), b.policy_id, serde_json::json!({})).await?;
    tx.commit().await?;
    Ok(Json(load_app(&st.pool, id).await?))
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Zone {
    pub id: Uuid,
    pub name: String,
    pub cidrs: Vec<String>,
    pub is_default: bool,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ZoneList {
    pub items: Vec<Zone>,
}

#[utoipa::path(get, path = "/api/v1/network-zones", tag = "zones",
    responses((status = 200, body = ZoneList), (status = 401, body = crate::error::Problem)))]
pub async fn list_zones(State(st): State<AppState>, _a: AdminUser) -> AppResult<Json<ZoneList>> {
    let rows = sqlx::query!(
        r#"SELECT id, name, cidrs AS "cidrs: Vec<sqlx::types::ipnetwork::IpNetwork>", is_default FROM network_zones
           ORDER BY is_default, lower(name)"#
    )
    .fetch_all(&st.pool)
    .await?;
    Ok(Json(ZoneList {
        items: rows
            .into_iter()
            .map(|r| Zone { id: r.id, name: r.name, cidrs: r.cidrs.iter().map(|c| c.to_string()).collect(), is_default: r.is_default })
            .collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::valid_redirect_uri as v;

    #[test]
    fn redirect_uri_rules() {
        assert!(v("https://app.example.com/cb"));
        assert!(v("http://localhost:3000/cb"));
        assert!(v("http://127.0.0.1/cb"));
        assert!(!v("http://example.com/cb"));
        assert!(!v("http://localhost.evil.com/cb"));
        assert!(!v("https://a.example.com/cb#frag"));
        assert!(!v("https:///nohost"));
        assert!(!v("javascript:alert(1)"));
        assert!(!v("https://user@evil.com/cb"));
    }
}
