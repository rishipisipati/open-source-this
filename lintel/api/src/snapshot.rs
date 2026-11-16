//! Loads engine inputs (subjects, apps, zones, rule sets) from Postgres. No evaluation here.

use crate::error::{AppError, AppResult};
use lintel_policy::{Action, AppRef, Cidr, Known, Names, Rule, RuleSet, Subject, ZoneNets};
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

pub fn ruleset_from_json(rules: serde_json::Value, default_action: serde_json::Value) -> AppResult<RuleSet> {
    let rules: Vec<Rule> = serde_json::from_value(rules)?;
    let default_action: Action = serde_json::from_value(default_action)?;
    Ok(RuleSet { rules, default_action })
}

pub async fn load_names(pool: &PgPool) -> AppResult<Names> {
    let mut n = Names::default();
    for r in sqlx::query!("SELECT id, name FROM groups").fetch_all(pool).await? {
        n.groups.insert(r.id, r.name);
    }
    for r in sqlx::query!("SELECT id, display_name FROM apps").fetch_all(pool).await? {
        n.apps.insert(r.id, r.display_name);
    }
    for r in sqlx::query!("SELECT id, name FROM network_zones").fetch_all(pool).await? {
        n.zones.insert(r.id, r.name);
    }
    Ok(n)
}

pub async fn load_known(pool: &PgPool) -> AppResult<Known> {
    let n = load_names(pool).await?;
    Ok(Known {
        groups: n.groups.keys().copied().collect(),
        apps: n.apps.keys().copied().collect(),
        zones: n.zones.keys().copied().collect(),
    })
}

pub struct Zones {
    pub nets: Vec<ZoneNets>,
    pub default_id: Uuid,
    pub names: HashMap<Uuid, String>,
}

pub async fn load_zones(pool: &PgPool) -> AppResult<Zones> {
    let rows = sqlx::query!(r#"SELECT id, name, cidrs AS "cidrs: Vec<sqlx::types::ipnetwork::IpNetwork>", is_default FROM network_zones"#)
        .fetch_all(pool)
        .await?;
    let default_id = rows.iter().find(|r| r.is_default).map(|r| r.id).unwrap_or(Uuid::nil());
    Ok(Zones {
        default_id,
        names: rows.iter().map(|r| (r.id, r.name.clone())).collect(),
        nets: rows
            .into_iter()
            .map(|r| ZoneNets {
                zone_id: r.id,
                cidrs: r.cidrs.iter().map(|c| Cidr { addr: c.network(), prefix: c.prefix() }).collect(),
            })
            .collect(),
    })
}

pub async fn default_zone(pool: &PgPool) -> AppResult<Uuid> {
    let z = sqlx::query_scalar!("SELECT id FROM network_zones WHERE is_default").fetch_optional(pool).await?;
    Ok(z.unwrap_or(Uuid::nil()))
}

pub async fn load_subject(pool: &PgPool, user_id: Uuid) -> AppResult<Option<Subject>> {
    let r = sqlx::query!(
        r#"SELECT u.id, u.display_name, u.status, u.country, u.totp_enrolled_at IS NOT NULL AS "totp!",
                  u.webauthn_enrolled_at IS NOT NULL AS "webauthn!",
                  COALESCE(array_agg(m.group_id) FILTER (WHERE m.group_id IS NOT NULL), '{}') AS "groups!"
           FROM users u LEFT JOIN memberships m ON m.user_id = u.id
           WHERE u.id = $1 GROUP BY u.id"#,
        user_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(r.map(|r| Subject {
        id: r.id,
        display_name: r.display_name,
        active: r.status == "active",
        country: r.country,
        group_ids: r.groups,
        totp: r.totp,
        webauthn: r.webauthn,
    }))
}

pub async fn load_all_subjects(pool: &PgPool) -> AppResult<Vec<Subject>> {
    let rows = sqlx::query!(
        r#"SELECT u.id, u.display_name, u.status, u.country, u.totp_enrolled_at IS NOT NULL AS "totp!",
                  u.webauthn_enrolled_at IS NOT NULL AS "webauthn!",
                  COALESCE(array_agg(m.group_id) FILTER (WHERE m.group_id IS NOT NULL), '{}') AS "groups!"
           FROM users u LEFT JOIN memberships m ON m.user_id = u.id
           GROUP BY u.id"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Subject {
            id: r.id,
            display_name: r.display_name,
            active: r.status == "active",
            country: r.country,
            group_ids: r.groups,
            totp: r.totp,
            webauthn: r.webauthn,
        })
        .collect())
}

pub struct AppInfo {
    pub app: AppRef,
    pub name: String,
    pub policy_id: Uuid,
}

pub async fn load_apps(pool: &PgPool) -> AppResult<Vec<AppInfo>> {
    let rows = sqlx::query!(
        r#"SELECT a.id, a.display_name, a.policy_id,
                  COALESCE(array_agg(ag.group_id) FILTER (WHERE ag.group_id IS NOT NULL), '{}') AS "groups!"
           FROM apps a LEFT JOIN app_groups ag ON ag.app_id = a.id
           GROUP BY a.id ORDER BY lower(a.display_name), a.id"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| AppInfo { app: AppRef { id: r.id, group_ids: r.groups }, name: r.display_name, policy_id: r.policy_id })
        .collect())
}

pub async fn load_app(pool: &PgPool, app_id: Uuid) -> AppResult<Option<AppInfo>> {
    Ok(load_apps(pool).await?.into_iter().find(|a| a.app.id == app_id))
}

pub struct Published {
    pub version: i32,
    pub set: RuleSet,
}

pub async fn published(pool: &PgPool, policy_id: Uuid) -> AppResult<Published> {
    let r = sqlx::query!(
        r#"SELECT v.version, v.rules, v.default_action FROM policies p
           JOIN policy_versions v ON v.policy_id = p.id AND v.version = p.published_version
           WHERE p.id = $1"#,
        policy_id
    )
    .fetch_optional(pool)
    .await?
    .ok_or(AppError::NotFound("No policy with that id."))?;
    Ok(Published { version: r.version, set: ruleset_from_json(r.rules, r.default_action)? })
}

/// Stored draft rule set, or the published one when no draft row exists.
pub async fn draft_or_published(pool: &PgPool, policy_id: Uuid) -> AppResult<RuleSet> {
    let d = sqlx::query!("SELECT rules, default_action FROM policy_drafts WHERE policy_id = $1", policy_id)
        .fetch_optional(pool)
        .await?;
    match d {
        Some(d) => ruleset_from_json(d.rules, d.default_action),
        None => Ok(published(pool, policy_id).await?.set),
    }
}
