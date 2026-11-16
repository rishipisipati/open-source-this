//! Policies + Policy Studio: drafts, publish/revert, history, simulate, impact.

use crate::auth::AdminUser;
use crate::dto::{cursor, limit, EvalContext, Ref};
use crate::error::{name_taken, unique_violation, AppError, AppResult};
use crate::extract::{ApiJson, ApiPath, ApiQuery};
use crate::routes::audit_admin;
use crate::routes::users::PageQuery;
use crate::snapshot::{self, ruleset_from_json};
use crate::state::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use lintel_policy::impact::{ExpandedGroup, GroupRow, ImpactCounters, ImpactGroup};
use lintel_policy::{
    diff, validate, Action, Change, Context, Decision, FactorReq, Outcome, Platform, Risk, Rule, RuleSet, Trace,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::BTreeMap;
use std::time::Instant;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PolicySummary {
    pub id: Uuid,
    pub name: String,
    pub app_count: i64,
    pub published_version: i32,
    pub draft_change_count: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PolicyList {
    pub items: Vec<PolicySummary>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PolicyCreate {
    pub name: String,
    #[serde(default)]
    pub default_action: Option<Action>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct VersionSummary {
    pub version: i32,
    pub published_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_by: Option<Ref>,
    pub summary: String,
    pub change_count: i32,
    #[schema(required = true)]
    pub source_version: Option<i32>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PolicyVersion {
    #[serde(flatten)]
    pub summary: VersionSummary,
    pub rules: Vec<Rule>,
    pub default_action: Action,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct VersionPage {
    pub items: Vec<VersionSummary>,
    #[schema(required = true)]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Draft {
    pub based_on_version: i32,
    pub revision: i32,
    pub has_changes: bool,
    #[schema(required = true)]
    pub updated_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<Ref>,
    pub rules: Vec<Rule>,
    pub default_action: Action,
    pub changes: Vec<Change>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Policy {
    pub id: Uuid,
    pub name: String,
    pub apps: Vec<Ref>,
    pub published: VersionSummary,
    pub draft: Draft,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DraftSave {
    pub revision: i32,
    pub rules: Vec<Rule>,
    pub default_action: Action,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PublishRequest {
    pub based_on_version: i32,
    #[serde(default)]
    pub draft_revision: Option<i32>,
    #[serde(default)]
    pub source_version: Option<i32>,
}

const NOT_FOUND: &str = "No policy with that id.";

pub async fn policy_summaries(pool: &PgPool) -> AppResult<Vec<PolicySummary>> {
    let rows = sqlx::query!(
        r#"SELECT p.id, p.name, p.published_version, GREATEST(p.updated_at, d.updated_at) AS "updated_at!",
                  (SELECT count(*) FROM apps a WHERE a.policy_id = p.id) AS "app_count!",
                  v.rules AS pub_rules, v.default_action AS pub_default,
                  d.rules AS "draft_rules?", d.default_action AS "draft_default?"
           FROM policies p
           JOIN policy_versions v ON v.policy_id = p.id AND v.version = p.published_version
           LEFT JOIN policy_drafts d ON d.policy_id = p.id
           ORDER BY lower(p.name), p.id"#
    )
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let changes = match (r.draft_rules, r.draft_default) {
            (Some(dr), Some(dd)) => {
                let p = ruleset_from_json(r.pub_rules, r.pub_default)?;
                let d = ruleset_from_json(dr, dd)?;
                diff(&p, &d).len() as i64
            }
            _ => 0,
        };
        out.push(PolicySummary {
            id: r.id,
            name: r.name,
            app_count: r.app_count,
            published_version: r.published_version,
            draft_change_count: changes,
            updated_at: r.updated_at,
        });
    }
    Ok(out)
}

#[utoipa::path(get, path = "/api/v1/policies", tag = "policies",
    responses((status = 200, body = PolicyList), (status = 401, body = crate::error::Problem)))]
pub async fn list_policies(State(st): State<AppState>, _a: AdminUser) -> AppResult<Json<PolicyList>> {
    Ok(Json(PolicyList { items: policy_summaries(&st.pool).await? }))
}

async fn version_summaries(pool: &PgPool, policy_id: Uuid, before: Option<i32>, only: Option<i32>, lim: i64) -> AppResult<Vec<VersionSummary>> {
    let rows = sqlx::query!(
        r#"SELECT v.version, v.published_at, v.summary, v.change_count, v.source_version, v.published_by,
                  u.display_name AS "published_by_name?"
           FROM policy_versions v LEFT JOIN users u ON u.id = v.published_by
           WHERE v.policy_id = $1 AND ($2::int IS NULL OR v.version < $2) AND ($3::int IS NULL OR v.version = $3)
           ORDER BY v.version DESC LIMIT $4"#,
        policy_id,
        before,
        only,
        lim
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| VersionSummary {
            version: r.version,
            published_at: r.published_at,
            published_by: match (r.published_by, r.published_by_name) {
                (Some(id), Some(n)) => Some(Ref { id, display_name: n }),
                _ => None,
            },
            summary: r.summary,
            change_count: r.change_count,
            source_version: r.source_version,
        })
        .collect())
}

async fn load_draft(pool: &PgPool, policy_id: Uuid) -> AppResult<Draft> {
    let p = snapshot::published(pool, policy_id).await?;
    let d = sqlx::query!(
        r#"SELECT d.based_on_version, d.revision, d.rules, d.default_action, d.updated_at, d.updated_by,
                  u.display_name AS "updated_by_name?"
           FROM policy_drafts d LEFT JOIN users u ON u.id = d.updated_by WHERE d.policy_id = $1"#,
        policy_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(match d {
        None => Draft {
            based_on_version: p.version,
            revision: 0,
            has_changes: false,
            updated_at: None,
            updated_by: None,
            rules: p.set.rules,
            default_action: p.set.default_action,
            changes: vec![],
        },
        Some(d) => {
            let set = ruleset_from_json(d.rules, d.default_action)?;
            let changes = diff(&p.set, &set);
            Draft {
                based_on_version: d.based_on_version,
                revision: d.revision,
                has_changes: !changes.is_empty(),
                updated_at: Some(d.updated_at),
                updated_by: match (d.updated_by, d.updated_by_name) {
                    (Some(id), Some(n)) => Some(Ref { id, display_name: n }),
                    _ => None,
                },
                rules: set.rules,
                default_action: set.default_action,
                changes,
            }
        }
    })
}

async fn load_policy(pool: &PgPool, id: Uuid) -> AppResult<Policy> {
    let p = sqlx::query!("SELECT id, name, published_version, created_at, updated_at FROM policies WHERE id = $1", id)
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::NotFound(NOT_FOUND))?;
    let apps = sqlx::query_as!(Ref, "SELECT id, display_name FROM apps WHERE policy_id = $1 ORDER BY lower(display_name)", id)
        .fetch_all(pool)
        .await?;
    let published = version_summaries(pool, id, None, Some(p.published_version), 1)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Internal("published version row missing".into()))?;
    let draft = load_draft(pool, id).await?;
    let updated_at = match draft.updated_at {
        Some(d) if d > p.updated_at => d,
        _ => p.updated_at,
    };
    Ok(Policy { id: p.id, name: p.name, apps, published, draft, created_at: p.created_at, updated_at })
}

fn check_ruleset(set: &RuleSet, known: &lintel_policy::Known) -> AppResult<RuleSet> {
    validate(set, known).map_err(AppError::Validation)?;
    Ok(set.normalized())
}

#[utoipa::path(post, path = "/api/v1/policies", tag = "policies", request_body = PolicyCreate,
    responses((status = 201, body = Policy), (status = 409, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn create_policy(
    State(st): State<AppState>,
    AdminUser(admin): AdminUser,
    ApiJson(b): ApiJson<PolicyCreate>,
) -> AppResult<(StatusCode, Json<Policy>)> {
    let name = b.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::field("name", "Name must be 1-80 characters."));
    }
    let default_action = b.default_action.unwrap_or_else(Action::allow);
    lintel_policy::validate_action(&default_action).map_err(|m| AppError::field("default_action", m))?;
    let id = Uuid::now_v7();
    let mut tx = st.pool.begin().await?;
    let res = sqlx::query!("INSERT INTO policies (id, name, published_version) VALUES ($1, $2, 1)", id, name)
        .execute(&mut *tx)
        .await;
    if let Err(e) = res {
        return Err(if unique_violation(&e).is_some() { name_taken("policy") } else { e.into() });
    }
    sqlx::query!(
        r#"INSERT INTO policy_versions (policy_id, version, rules, default_action, summary, change_count, published_by)
           VALUES ($1, 1, '[]'::jsonb, $2, 'Policy created', 0, $3)"#,
        id,
        serde_json::to_value(default_action.normalized())?,
        admin.user_id
    )
    .execute(&mut *tx)
    .await?;
    audit_admin(&mut tx, admin.user_id, "policy.created", None, None, Some(id), serde_json::json!({ "name": name })).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(load_policy(&st.pool, id).await?)))
}

#[utoipa::path(get, path = "/api/v1/policies/{policyId}", tag = "policies", params(("policyId" = Uuid, Path)),
    responses((status = 200, body = Policy), (status = 404, body = crate::error::Problem)))]
pub async fn get_policy(State(st): State<AppState>, _a: AdminUser, ApiPath(id): ApiPath<Uuid>) -> AppResult<Json<Policy>> {
    Ok(Json(load_policy(&st.pool, id).await?))
}

fn draft_conflict(rev: i32) -> AppError {
    AppError::Conflict {
        code: "draft-conflict",
        title: "Draft was changed by someone else",
        detail: format!("The draft is at revision {rev}. Reload to see the latest changes."),
    }
}

#[utoipa::path(put, path = "/api/v1/policies/{policyId}/draft", tag = "policies", params(("policyId" = Uuid, Path)), request_body = DraftSave,
    responses((status = 200, body = Draft), (status = 404, body = crate::error::Problem),
              (status = 409, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn save_draft(
    State(st): State<AppState>,
    AdminUser(admin): AdminUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(b): ApiJson<DraftSave>,
) -> AppResult<Json<Draft>> {
    if b.revision < 0 {
        return Err(AppError::field("revision", "Revision must be 0 or more."));
    }
    let known = snapshot::load_known(&st.pool).await?;
    let set = check_ruleset(&RuleSet { rules: b.rules, default_action: b.default_action }, &known)?;
    let mut tx = st.pool.begin().await?;
    let pv = sqlx::query_scalar!("SELECT published_version FROM policies WHERE id = $1 FOR UPDATE", id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound(NOT_FOUND))?;
    let cur = sqlx::query_scalar!("SELECT revision FROM policy_drafts WHERE policy_id = $1", id).fetch_optional(&mut *tx).await?;
    let cur_rev = cur.unwrap_or(0);
    if b.revision != cur_rev {
        return Err(draft_conflict(cur_rev));
    }
    let rules = serde_json::to_value(&set.rules)?;
    let default_action = serde_json::to_value(&set.default_action)?;
    sqlx::query!(
        r#"INSERT INTO policy_drafts (policy_id, based_on_version, revision, rules, default_action, updated_by, updated_at)
           VALUES ($1, $2, 1, $3, $4, $5, now())
           ON CONFLICT (policy_id) DO UPDATE SET revision = policy_drafts.revision + 1, rules = EXCLUDED.rules,
               default_action = EXCLUDED.default_action, updated_by = EXCLUDED.updated_by, updated_at = now()"#,
        id,
        pv,
        rules,
        default_action,
        admin.user_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(load_draft(&st.pool, id).await?))
}

#[utoipa::path(delete, path = "/api/v1/policies/{policyId}/draft", tag = "policies", params(("policyId" = Uuid, Path)),
    responses((status = 200, body = Draft), (status = 404, body = crate::error::Problem)))]
pub async fn discard_draft(State(st): State<AppState>, _a: AdminUser, ApiPath(id): ApiPath<Uuid>) -> AppResult<Json<Draft>> {
    sqlx::query_scalar!("SELECT id FROM policies WHERE id = $1", id).fetch_optional(&st.pool).await?.ok_or(AppError::NotFound(NOT_FOUND))?;
    sqlx::query!("DELETE FROM policy_drafts WHERE policy_id = $1", id).execute(&st.pool).await?;
    Ok(Json(load_draft(&st.pool, id).await?))
}

#[derive(Serialize, Deserialize)]
struct VersionCursor {
    v: i32,
}

#[utoipa::path(get, path = "/api/v1/policies/{policyId}/versions", tag = "policies",
    params(("policyId" = Uuid, Path), ("limit" = Option<i64>, Query), ("cursor" = Option<String>, Query)),
    responses((status = 200, body = VersionPage), (status = 404, body = crate::error::Problem)))]
pub async fn list_versions(
    State(st): State<AppState>,
    _a: AdminUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<VersionPage>> {
    let lim = limit(q.limit)?;
    let c: Option<VersionCursor> = cursor::decode(q.cursor.as_deref())?;
    sqlx::query_scalar!("SELECT id FROM policies WHERE id = $1", id).fetch_optional(&st.pool).await?.ok_or(AppError::NotFound(NOT_FOUND))?;
    let mut items = version_summaries(&st.pool, id, c.map(|c| c.v), None, lim + 1).await?;
    let next_cursor = if items.len() as i64 > lim {
        items.truncate(lim as usize);
        items.last().map(|v| cursor::encode(&VersionCursor { v: v.version }))
    } else {
        None
    };
    Ok(Json(VersionPage { items, next_cursor }))
}

async fn load_version(pool: &PgPool, id: Uuid, version: i32) -> AppResult<Option<PolicyVersion>> {
    let Some(summary) = version_summaries(pool, id, None, Some(version), 1).await?.into_iter().next() else {
        return Ok(None);
    };
    let r = sqlx::query!("SELECT rules, default_action FROM policy_versions WHERE policy_id = $1 AND version = $2", id, version)
        .fetch_one(pool)
        .await?;
    let set = ruleset_from_json(r.rules, r.default_action)?;
    Ok(Some(PolicyVersion { summary, rules: set.rules, default_action: set.default_action }))
}

#[utoipa::path(get, path = "/api/v1/policies/{policyId}/versions/{version}", tag = "policies",
    params(("policyId" = Uuid, Path), ("version" = i32, Path)),
    responses((status = 200, body = PolicyVersion), (status = 404, body = crate::error::Problem)))]
pub async fn get_version(
    State(st): State<AppState>,
    _a: AdminUser,
    ApiPath((id, version)): ApiPath<(Uuid, i32)>,
) -> AppResult<Json<PolicyVersion>> {
    load_version(&st.pool, id, version).await?.map(Json).ok_or(AppError::NotFound("No such version of this policy."))
}

fn summarize(prefix: Option<String>, changes: &[Change]) -> String {
    let mut s: String = changes.iter().map(|c| c.summary.as_str()).collect::<Vec<_>>().join("; ");
    if let Some(p) = prefix {
        s = if s.is_empty() { p } else { format!("{p}: {s}") };
    }
    if s.chars().count() > 1000 {
        s = s.chars().take(997).collect::<String>() + "...";
    }
    s
}

#[utoipa::path(post, path = "/api/v1/policies/{policyId}/versions", tag = "policies", params(("policyId" = Uuid, Path)),
    request_body = PublishRequest,
    responses((status = 201, body = PolicyVersion), (status = 404, body = crate::error::Problem),
              (status = 409, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn publish(
    State(st): State<AppState>,
    AdminUser(admin): AdminUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(b): ApiJson<PublishRequest>,
) -> AppResult<(StatusCode, Json<PolicyVersion>)> {
    let mut tx = st.pool.begin().await?;
    let pv = sqlx::query_scalar!("SELECT published_version FROM policies WHERE id = $1 FOR UPDATE", id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound(NOT_FOUND))?;
    if b.based_on_version != pv {
        return Err(AppError::Conflict {
            code: "version-conflict",
            title: "Policy was published by someone else",
            detail: format!("Version {pv} was published after your draft was based on v{}.", b.based_on_version),
        });
    }
    let cur = sqlx::query!("SELECT rules, default_action FROM policy_versions WHERE policy_id = $1 AND version = $2", id, pv)
        .fetch_one(&mut *tx)
        .await?;
    let current = ruleset_from_json(cur.rules, cur.default_action)?;
    let (next, prefix) = match b.source_version {
        Some(sv) => {
            let src = sqlx::query!("SELECT rules, default_action FROM policy_versions WHERE policy_id = $1 AND version = $2", id, sv)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| AppError::field("source_version", "No such version of this policy."))?;
            (ruleset_from_json(src.rules, src.default_action)?, Some(format!("Reverted to v{sv}")))
        }
        None => {
            let rev = b.draft_revision.ok_or_else(|| AppError::field("draft_revision", "Required when publishing the draft."))?;
            let d = sqlx::query!("SELECT revision, rules, default_action FROM policy_drafts WHERE policy_id = $1", id)
                .fetch_optional(&mut *tx)
                .await?;
            match d {
                None if rev == 0 => return Err(AppError::NoChanges),
                None => return Err(draft_conflict(0)),
                Some(d) if d.revision != rev => return Err(draft_conflict(d.revision)),
                Some(d) => (ruleset_from_json(d.rules, d.default_action)?, None),
            }
        }
    };
    let changes = diff(&current, &next);
    if changes.is_empty() {
        return Err(AppError::NoChanges);
    }
    let new_version = pv + 1;
    let summary = summarize(prefix, &changes);
    sqlx::query!(
        r#"INSERT INTO policy_versions (policy_id, version, rules, default_action, summary, change_count, source_version, published_by)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
        id,
        new_version,
        serde_json::to_value(&next.rules)?,
        serde_json::to_value(&next.default_action)?,
        summary,
        changes.len() as i32,
        b.source_version,
        admin.user_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("UPDATE policies SET published_version = $2, updated_at = now() WHERE id = $1", id, new_version)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM policy_drafts WHERE policy_id = $1", id).execute(&mut *tx).await?;
    audit_admin(
        &mut tx,
        admin.user_id,
        "policy.published",
        None,
        None,
        Some(id),
        serde_json::json!({ "version": new_version, "source_version": b.source_version, "changes": changes.len() }),
    )
    .await?;
    tx.commit().await?;
    let v = load_version(&st.pool, id, new_version).await?.ok_or_else(|| AppError::Internal("published version vanished".into()))?;
    Ok((StatusCode::CREATED, Json(v)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Against {
    Draft,
    Published,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SimulateContext {
    pub user_id: Uuid,
    pub app_id: Uuid,
    pub zone_id: Uuid,
    pub country: String,
    pub platform: Platform,
    pub risk: Risk,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SimulateRequest {
    #[serde(default)]
    pub against: Option<Against>,
    #[serde(default)]
    pub rules: Option<Vec<Rule>>,
    #[serde(default)]
    pub default_action: Option<Action>,
    pub context: SimulateContext,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PublishedOutcome {
    pub version: i32,
    pub outcome: Outcome,
    pub factor: Option<FactorReq>,
    #[schema(required = true)]
    pub matched_rule_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SimulateResponse {
    /// `request`, `draft` or `published`.
    pub evaluated: String,
    pub app_uses_policy: bool,
    pub decision: Decision,
    pub trace: Trace,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<PublishedOutcome>,
}

fn is_country(s: &str) -> bool {
    s.len() == 2 && s.bytes().all(|b| b.is_ascii_uppercase())
}

/// Rule source for simulate/impact: request body (unsaved edits), else the stored draft.
async fn request_or_draft(
    pool: &PgPool,
    id: Uuid,
    rules: Option<Vec<Rule>>,
    default_action: Option<Action>,
) -> AppResult<Option<RuleSet>> {
    if rules.is_none() && default_action.is_none() {
        return Ok(None);
    }
    let stored = snapshot::draft_or_published(pool, id).await?;
    let set = RuleSet { rules: rules.unwrap_or(stored.rules), default_action: default_action.unwrap_or(stored.default_action) };
    let known = snapshot::load_known(pool).await?;
    Ok(Some(check_ruleset(&set, &known)?))
}

#[utoipa::path(post, path = "/api/v1/policies/{policyId}/simulate", tag = "policies", params(("policyId" = Uuid, Path)),
    request_body = SimulateRequest,
    responses((status = 200, body = SimulateResponse), (status = 404, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn simulate(
    State(st): State<AppState>,
    _a: AdminUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(b): ApiJson<SimulateRequest>,
) -> AppResult<Json<SimulateResponse>> {
    let published = snapshot::published(&st.pool, id).await?;
    let c = &b.context;
    let mut errs = BTreeMap::new();
    let subj = snapshot::load_subject(&st.pool, c.user_id).await?;
    if subj.is_none() {
        errs.insert("context.user_id".to_string(), "No user with that id.".to_string());
    }
    let app = snapshot::load_app(&st.pool, c.app_id).await?;
    if app.is_none() {
        errs.insert("context.app_id".into(), "No app with that id.".into());
    }
    let names = snapshot::load_names(&st.pool).await?;
    if !names.zones.contains_key(&c.zone_id) {
        errs.insert("context.zone_id".into(), "No zone with that id.".into());
    }
    if !is_country(&c.country) {
        errs.insert("context.country".into(), "Use a two-letter country code like US.".into());
    }
    let (Some(subj), Some(app)) = (subj, app) else { return Err(AppError::Validation(errs)) };
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    let (evaluated, set) = match request_or_draft(&st.pool, id, b.rules, b.default_action).await? {
        Some(set) => ("request", set),
        None => match b.against.unwrap_or(Against::Draft) {
            Against::Draft => ("draft", snapshot::draft_or_published(&st.pool, id).await?),
            Against::Published => ("published", published.set.clone()),
        },
    };
    let ctx = Context { zone_id: c.zone_id, country: c.country.clone(), platform: c.platform, risk: c.risk };
    let (decision, trace) = lintel_policy::evaluate(&set, &subj, &app.app, &ctx, &names);
    let published_outcome = (evaluated != "published").then(|| {
        let d = lintel_policy::decide(&published.set, &subj, &app.app, &ctx);
        PublishedOutcome { version: published.version, outcome: d.outcome, factor: d.factor, matched_rule_name: d.matched_rule_name }
    });
    Ok(Json(SimulateResponse {
        evaluated: evaluated.into(),
        app_uses_policy: app.policy_id == id,
        decision,
        trace,
        published: published_outcome,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ImpactRequest {
    #[serde(default)]
    pub rules: Option<Vec<Rule>>,
    #[serde(default)]
    pub default_action: Option<Action>,
    #[serde(default)]
    pub context: Option<EvalContext>,
    #[serde(default)]
    pub expand_group_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ImpactResponse {
    pub baseline_version: i32,
    pub context: EvalContext,
    pub apps: Vec<Ref>,
    pub groups: Vec<ImpactGroup>,
    pub counters: ImpactCounters,
    pub expanded: Vec<ExpandedGroup>,
    pub computed_ms: i64,
}

#[utoipa::path(post, path = "/api/v1/policies/{policyId}/impact", tag = "policies", params(("policyId" = Uuid, Path)),
    request_body = ImpactRequest,
    responses((status = 200, body = ImpactResponse), (status = 404, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn impact(
    State(st): State<AppState>,
    _a: AdminUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(b): ApiJson<ImpactRequest>,
) -> AppResult<Json<ImpactResponse>> {
    let published = snapshot::published(&st.pool, id).await?;
    let ctx = b.context.unwrap_or_default();
    let names = snapshot::load_names(&st.pool).await?;
    let mut errs = BTreeMap::new();
    let zone_id = match ctx.zone_id {
        Some(z) if names.zones.contains_key(&z) => z,
        Some(_) => {
            errs.insert("context.zone_id".to_string(), "No zone with that id.".to_string());
            Uuid::nil()
        }
        None => snapshot::default_zone(&st.pool).await?,
    };
    if ctx.country.as_deref().is_some_and(|c| !is_country(c)) {
        errs.insert("context.country".into(), "Use a two-letter country code like US.".into());
    }
    let expand = b.expand_group_ids.unwrap_or_default();
    if expand.len() > 10 {
        errs.insert("expand_group_ids".into(), "Expand at most 10 groups.".into());
    } else if expand.iter().any(|g| !names.groups.contains_key(g)) {
        errs.insert("expand_group_ids".into(), "One or more groups do not exist.".into());
    }
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    let draft = match request_or_draft(&st.pool, id, b.rules, b.default_action).await? {
        Some(s) => s,
        None => snapshot::draft_or_published(&st.pool, id).await?,
    };
    let all_apps = snapshot::load_apps(&st.pool).await?;
    let guarded: Vec<_> = all_apps.iter().filter(|a| a.policy_id == id).collect();
    let cols: Vec<&snapshot::AppInfo> = if guarded.is_empty() { all_apps.iter().collect() } else { guarded };
    let apps_ref: Vec<Ref> = cols.iter().map(|a| Ref { id: a.app.id, display_name: a.name.clone() }).collect();
    let app_refs: Vec<lintel_policy::AppRef> = cols.iter().map(|a| a.app.clone()).collect();
    let groups: Vec<GroupRow> = sqlx::query!(
        r#"SELECT g.id, g.name, COALESCE(array_agg(m.user_id) FILTER (WHERE m.user_id IS NOT NULL), '{}') AS "members!"
           FROM groups g LEFT JOIN memberships m ON m.group_id = g.id GROUP BY g.id ORDER BY lower(g.name), g.id"#
    )
    .fetch_all(&st.pool)
    .await?
    .into_iter()
    .map(|r| GroupRow { id: r.id, name: r.name, member_ids: r.members })
    .collect();
    let users = snapshot::load_all_subjects(&st.pool).await?;
    let platform = ctx.platform.unwrap_or(Platform::Windows);
    let risk = ctx.risk.unwrap_or(Risk::Low);
    let country = ctx.country.clone();
    let pub_set = published.set;

    let _permit = st.impact_sem.acquire().await.map_err(|e| AppError::Internal(e.to_string()))?;
    let started = Instant::now();
    let result = tokio::task::spawn_blocking(move || {
        lintel_policy::impact(&lintel_policy::ImpactInput {
            users: &users,
            apps: &app_refs,
            groups: &groups,
            draft: &draft,
            published: &pub_set,
            zone_id,
            platform,
            risk,
            country,
            expand: &expand,
        })
    })
    .await?;
    let computed_ms = started.elapsed().as_millis() as i64;
    tracing::debug!(policy = %id, computed_ms, pairs = result.counters.evaluated_pairs, "impact computed");
    Ok(Json(ImpactResponse {
        baseline_version: published.version,
        context: EvalContext { zone_id: Some(zone_id), platform: Some(platform), risk: Some(risk), country: ctx.country },
        apps: apps_ref,
        groups: result.groups,
        counters: result.counters,
        expanded: result.expanded,
        computed_ms,
    }))
}
