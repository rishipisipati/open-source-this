//! Policies and their versioned criteria trees.

use chrono::{DateTime, Utc};
use sqlx::types::Json;
use sqlx::PgExecutor;

use crate::domain::types::*;
use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct PolicyRow {
    pub id: i64,
    pub name: String,
    pub disclaimer: String,
    pub cpt_prefixes: Vec<String>,
    pub published_version: i32,
    pub has_draft: bool,
    pub open_case_count: i64,
}

pub async fn list(db: impl PgExecutor<'_>) -> AppResult<Vec<PolicyRow>> {
    Ok(sqlx::query_as!(
        PolicyRow,
        r#"SELECT p.id, p.name, p.disclaimer, p.cpt_prefixes, pv.version AS published_version,
                  EXISTS (SELECT 1 FROM policy_versions d WHERE d.policy_id = p.id AND d.state = 'draft') AS "has_draft!",
                  (SELECT COUNT(*) FROM cases c WHERE c.policy_id = p.id AND c.decided_at IS NULL) AS "open_case_count!"
           FROM policies p
           JOIN policy_versions pv ON pv.policy_id = p.id AND pv.state = 'published'
           ORDER BY p.name, p.id"#
    )
    .fetch_all(db)
    .await?)
}

pub async fn get(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<PolicyRow>> {
    Ok(sqlx::query_as!(
        PolicyRow,
        r#"SELECT p.id, p.name, p.disclaimer, p.cpt_prefixes, pv.version AS published_version,
                  EXISTS (SELECT 1 FROM policy_versions d WHERE d.policy_id = p.id AND d.state = 'draft') AS "has_draft!",
                  (SELECT COUNT(*) FROM cases c WHERE c.policy_id = p.id AND c.decided_at IS NULL) AS "open_case_count!"
           FROM policies p
           JOIN policy_versions pv ON pv.policy_id = p.id AND pv.state = 'published'
           WHERE p.id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?)
}

/// Lock the policy row: serializes draft creation and publish per policy. NO KEY UPDATE so that
/// concurrent case writes (audit rows reference the policy -> KEY SHARE) never deadlock with publish.
pub async fn lock(db: impl PgExecutor<'_>, id: i64) -> AppResult<bool> {
    Ok(sqlx::query_scalar!("SELECT id FROM policies WHERE id = $1 FOR NO KEY UPDATE", id)
        .fetch_optional(db)
        .await?
        .is_some())
}

#[derive(Debug, Clone)]
pub struct VersionRow {
    pub id: i64,
    pub policy_id: i64,
    pub version: i32,
    pub state: PolicyState,
    pub revision: i32,
    pub tree: Json<Tree>,
    pub updated_at: DateTime<Utc>,
    pub updated_by: i64,
    pub updated_by_name: String,
    pub updated_by_role: Role,
    pub published_at: Option<DateTime<Utc>>,
}

impl VersionRow {
    pub fn updated_by_ref(&self) -> UserRef {
        UserRef { id: self.updated_by, name: self.updated_by_name.clone(), role: self.updated_by_role }
    }
}

/// The published or draft version of a policy.
pub async fn version_in_state(db: impl PgExecutor<'_>, policy_id: i64, state: PolicyState) -> AppResult<Option<VersionRow>> {
    Ok(sqlx::query_as!(
        VersionRow,
        r#"SELECT v.id, v.policy_id, v.version, v.state AS "state: PolicyState", v.revision, v.tree AS "tree: Json<Tree>",
                  v.updated_at, v.updated_by, u.name AS updated_by_name, u.role AS "updated_by_role: Role", v.published_at
           FROM policy_versions v JOIN users u ON u.id = v.updated_by
           WHERE v.policy_id = $1 AND v.state = $2"#,
        policy_id,
        state as PolicyState
    )
    .fetch_optional(db)
    .await?)
}

/// Every version's tree of a policy (replay looks up each case's pinned tree).
pub async fn trees(db: impl PgExecutor<'_>, policy_id: i64) -> AppResult<Vec<(i64, Tree)>> {
    let rows = sqlx::query!(
        r#"SELECT id, tree AS "tree: Json<Tree>" FROM policy_versions WHERE policy_id = $1"#,
        policy_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.tree.0)).collect())
}

/// Auto-match a new request: first policy (by id) with a CPT prefix of any request code.
pub async fn match_by_cpt(db: impl PgExecutor<'_>, codes: &[String]) -> AppResult<Option<i64>> {
    Ok(sqlx::query_scalar!(
        "SELECT p.id FROM policies p
         WHERE EXISTS (SELECT 1 FROM unnest(p.cpt_prefixes) pre, unnest($1::text[]) code WHERE starts_with(code, pre))
         ORDER BY p.id LIMIT 1",
        codes
    )
    .fetch_optional(db)
    .await?)
}

/// New draft copied from the published tree, numbered max(version) + 1.
pub async fn create_draft(db: impl PgExecutor<'_>, policy_id: i64, by: i64) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO policy_versions (policy_id, version, state, tree, revision, updated_by)
         SELECT $1, (SELECT MAX(version) + 1 FROM policy_versions WHERE policy_id = $1), 'draft', tree, 1, $2
         FROM policy_versions WHERE policy_id = $1 AND state = 'published'
         RETURNING id",
        policy_id,
        by
    )
    .fetch_one(db)
    .await?)
}

/// Save the draft when `revision` matches; returns false on a stale revision (or no draft).
pub async fn save_draft(db: impl PgExecutor<'_>, policy_id: i64, revision: i32, tree: &Tree, by: i64) -> AppResult<bool> {
    let r = sqlx::query!(
        "UPDATE policy_versions SET tree = $3, revision = revision + 1, updated_by = $4, updated_at = now()
         WHERE policy_id = $1 AND state = 'draft' AND revision = $2",
        policy_id,
        revision,
        Json(tree) as _,
        by
    )
    .execute(db)
    .await?;
    Ok(r.rows_affected() == 1)
}

pub async fn delete_draft(db: impl PgExecutor<'_>, policy_id: i64) -> AppResult<bool> {
    let r = sqlx::query!("DELETE FROM policy_versions WHERE policy_id = $1 AND state = 'draft'", policy_id)
        .execute(db)
        .await?;
    Ok(r.rows_affected() == 1)
}

/// Supersede the published version and publish the draft `draft_id`.
pub async fn publish(db: &mut sqlx::PgConnection, policy_id: i64, draft_id: i64) -> AppResult<()> {
    sqlx::query!(
        "UPDATE policy_versions SET state = 'superseded' WHERE policy_id = $1 AND state = 'published'",
        policy_id
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!(
        "UPDATE policy_versions SET state = 'published', published_at = now() WHERE id = $1",
        draft_id
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}
