//! Search (global and agent pipeline), agents, receipts.

use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::IntoParams;
use uuid::Uuid;

use super::meta::principal_ref;
use super::*;
use crate::audit;
use crate::auth::Ctx;
use crate::dto::{
    Agent, AgentCreated, AgentList, AgentSearchRequest, AgentSearchResponse, CreateAgentRequest, ItemRefKind, PrincipalRef, Receipt,
    ReceiptDetail, ReceiptPage, SearchHit, SearchResponse, SnippetPart, WithheldCounts,
};
use crate::engine::SearchClasses;
use crate::error::{is_unique_violation, Problem};
use crate::extract::{Json, Path, Query};
use crate::util::{child_path, decode_cursor, display_id, encode_cursor, new_agent_token, sha256};

const START: char = '\u{1}';
const STOP: char = '\u{2}';

/// Splits a ts_headline result (markers \x01 .. \x02) into plain text and runs.
pub fn snippet_parts(h: &str) -> (String, Vec<SnippetPart>) {
    let clean: String = h.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut parts: Vec<SnippetPart> = Vec::new();
    let mut plain = String::new();
    let mut cur = String::new();
    let mut in_match = false;
    for c in clean.chars() {
        if c == START || c == STOP {
            if !cur.is_empty() {
                parts.push(SnippetPart { text: std::mem::take(&mut cur), is_match: in_match });
            }
            in_match = c == START;
            continue;
        }
        cur.push(c);
        plain.push(c);
    }
    if !cur.is_empty() {
        parts.push(SnippetPart { text: cur, is_match: in_match });
    }
    (plain, parts)
}

fn file_path(snap: &Snapshot, parent: Option<Uuid>, name: &str) -> String {
    match parent.and_then(|p| snap.folder_idx.get(&p)) {
        Some(&f) => child_path(&snap.folders[f as usize].path, name),
        None => format!("/{name}"),
    }
}

struct FileHit {
    id: Uuid,
    name: String,
    parent_id: Option<Uuid>,
    label: Option<Label>,
    rank: f32,
    headline: String,
}

async fn ranked_files(tx: &mut sqlx::PgConnection, q: &str, c: &SearchClasses, limit: i64) -> ApiResult<Vec<FileHit>> {
    Ok(sqlx::query_as!(
        FileHit,
        r#"WITH q AS (SELECT websearch_to_tsquery('english', $1) AS q),
           m AS (
             SELECT i.id, i.name, i.parent_id, i.label, i.text_content, ts_rank_cd(i.search, q.q) AS rank
             FROM items i CROSS JOIN q
             LEFT JOIN unnest($2::uuid[], $3::int4[]) AS fo(id, cls) ON fo.id = i.id
             LEFT JOIN unnest($4::uuid[], $5::text[], $6::int4[]) AS b(fid, own, cls)
                    ON b.fid = i.parent_id AND b.own = coalesce(i.label::text, '')
             WHERE i.deleted_at IS NULL AND i.kind = 'file' AND i.search @@ q.q AND coalesce(fo.cls, b.cls, 1) = 0
             ORDER BY rank DESC, i.id
             LIMIT $7)
           SELECT m.id AS "id!", m.name AS "name!", m.parent_id, m.label AS "label: Label", m.rank AS "rank!",
                  ts_headline('english', translate(coalesce(m.text_content, m.name), chr(1) || chr(2), ''), q.q,
                              'StartSel=' || chr(1) || ', StopSel=' || chr(2) || ', MaxWords=24, MinWords=8, MaxFragments=1') AS "headline!"
           FROM m CROSS JOIN q
           ORDER BY m.rank DESC, m.id"#,
        q,
        &c.file_id,
        &c.file_class,
        &c.bucket_folder,
        &c.bucket_own,
        &c.bucket_class,
        limit
    )
    .fetch_all(&mut *tx)
    .await?)
}

async fn withheld(tx: &mut sqlx::PgConnection, q: &str, c: &SearchClasses) -> ApiResult<WithheldCounts> {
    let rows = sqlx::query!(
        r#"SELECT coalesce(fo.cls, b.cls, 1) AS "cls!", count(*) AS "n!"
           FROM items i
           LEFT JOIN unnest($2::uuid[], $3::int4[]) AS fo(id, cls) ON fo.id = i.id
           LEFT JOIN unnest($4::uuid[], $5::text[], $6::int4[]) AS b(fid, own, cls)
                  ON b.fid = i.parent_id AND b.own = coalesce(i.label::text, '')
           WHERE i.deleted_at IS NULL AND i.kind = 'file' AND i.search @@ websearch_to_tsquery('english', $1)
             AND coalesce(fo.cls, b.cls, 1) <> 0
           GROUP BY 1"#,
        q,
        &c.file_id,
        &c.file_class,
        &c.bucket_folder,
        &c.bucket_own,
        &c.bucket_class
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut w = WithheldCounts::default();
    for r in rows {
        match r.cls {
            2 => w.outside_agent_scope += r.n,
            3 => w.label_blocks_agents += r.n,
            _ => w.owner_lacks_access += r.n,
        }
    }
    w.total = w.label_blocks_agents + w.outside_agent_scope + w.owner_lacks_access;
    Ok(w)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SearchQuery {
    pub q: String,
}

#[utoipa::path(get, path = "/search", operation_id = "search", params(SearchQuery),
    responses((status = 200, body = SearchResponse), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn search(State(state): State<AppState>, ctx: Ctx, Query(p): Query<SearchQuery>) -> ApiResult<axum::Json<SearchResponse>> {
    let q = p.q.trim().to_string();
    if q.is_empty() || q.chars().count() > 200 {
        return Err(ApiError::validation("q must be 1 to 200 characters."));
    }
    let snap = Snapshot::load(&state.db, &[]).await?;
    let s = subject(&snap, ctx.subject_id())?;
    let ev = snap.evaluate(&s);
    let classes = snap.classify(&s, &ev);
    let reachable_folders: Vec<Uuid> =
        classes.folder_id.iter().zip(&classes.folder_class).filter(|(_, c)| **c == 0).map(|(id, _)| *id).collect();
    let mut tx = state.db.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '3s'").execute(&mut *tx).await?;
    let files = ranked_files(&mut tx, &q, &classes, 8)
        .await?
        .into_iter()
        .map(|h| {
            let (snippet, snippet_parts) = snippet_parts(&h.headline);
            let label = h.label.or_else(|| h.parent_id.and_then(|p| snap.folder_idx.get(&p)).and_then(|&f| snap.folders[f as usize].eff_label));
            SearchHit { id: h.id, kind: ItemKind::File, path: file_path(&snap, h.parent_id, &h.name), name: h.name, label, rank: None, snippet, snippet_parts }
        })
        .collect();
    let folders = sqlx::query!(
        r#"SELECT i.id, ts_headline('english', i.name, websearch_to_tsquery('english', $1),
                      'StartSel=' || chr(1) || ', StopSel=' || chr(2)) AS "headline!"
           FROM items i
           WHERE i.deleted_at IS NULL AND i.kind = 'folder' AND i.id = ANY($2)
             AND i.search @@ websearch_to_tsquery('english', $1)
           ORDER BY ts_rank_cd(i.search, websearch_to_tsquery('english', $1)) DESC, i.id LIMIT 8"#,
        q,
        &reachable_folders
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .filter_map(|r| {
        let &f = snap.folder_idx.get(&r.id)?;
        let fo = &snap.folders[f as usize];
        let (_, parts) = snippet_parts(&r.headline);
        Some(SearchHit {
            id: r.id,
            kind: ItemKind::Folder,
            name: fo.name.clone(),
            path: fo.path.clone(),
            label: fo.eff_label,
            rank: None,
            snippet: fo.path.clone(),
            snippet_parts: parts,
        })
    })
    .collect();
    tx.commit().await?;
    Ok(axum::Json(SearchResponse { query: q, files, folders }))
}

/// The shared agent pipeline: engine classification, ranked reachable matches, withheld counts by
/// reason, and the receipt in the same transaction.
pub async fn run_agent_query(
    state: &AppState,
    agent_id: Uuid,
    req: &AgentSearchRequest,
    via: ReceiptVia,
    invoked_by: Option<(Uuid, String)>,
) -> ApiResult<AgentSearchResponse> {
    let q = req.query.trim().to_string();
    if q.is_empty() || q.chars().count() > 500 {
        return Err(ApiError::validation("query must be 1 to 500 characters."));
    }
    let limit = req.limit.unwrap_or(10);
    if !(1..=50).contains(&limit) {
        return Err(ApiError::validation("limit must be between 1 and 50."));
    }
    let snap = Snapshot::load(&state.db, &[]).await?;
    let s = subject(&snap, agent_id)?;
    let agent_name = snap.display(agent_id);
    let ev = snap.evaluate(&s);
    let classes = snap.classify(&s, &ev);
    let mut tx = state.db.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '3s'").execute(&mut *tx).await?;
    let hits = ranked_files(&mut tx, &q, &classes, limit).await?;
    let withheld = withheld(&mut tx, &q, &classes).await?;
    let mut results = Vec::new();
    let mut returned = Vec::new();
    for h in hits {
        let (snippet, parts) = snippet_parts(&h.headline);
        let label = h.label.or_else(|| h.parent_id.and_then(|p| snap.folder_idx.get(&p)).and_then(|&f| snap.folders[f as usize].eff_label));
        let path = file_path(&snap, h.parent_id, &h.name);
        returned.push(serde_json::json!({"id": h.id, "path": path, "kind": "file", "label": label}));
        results.push(SearchHit { id: h.id, kind: ItemKind::File, name: h.name, path, label, rank: Some(h.rank), snippet, snippet_parts: parts });
    }
    let via_text = match via {
        ReceiptVia::Api => "api",
        ReceiptVia::Console => "console",
    };
    let r = sqlx::query!(
        "INSERT INTO receipts (agent_id, query, via, invoked_by, returned, withheld_label_blocks_agents,
                               withheld_outside_agent_scope, withheld_owner_lacks_access, policy_version)
         VALUES ($1, $2, $3::text::receipt_via, $4, $5, $6, $7, $8, $9) RETURNING id",
        agent_id,
        q,
        via_text,
        invoked_by.as_ref().map(|i| i.0),
        serde_json::Value::Array(returned),
        withheld.label_blocks_agents as i32,
        withheld.outside_agent_scope as i32,
        withheld.owner_lacks_access as i32,
        snap.policy_version
    )
    .fetch_one(&mut *tx)
    .await?;
    let (actor_id, actor_name) = match &invoked_by {
        Some((id, n)) => (*id, n.clone()),
        None => (agent_id, agent_name.clone()),
    };
    audit::record(
        &mut *tx,
        audit::Event {
            actor_id: Some(actor_id),
            actor_display: Some(&actor_name),
            action: "agent.query",
            target_kind: "agent",
            target_id: Some(agent_id),
            target_display: &agent_name,
            summary: format!("{agent_name} searched \"{q}\": {} returned, {} withheld", results.len(), withheld.total),
            detail: serde_json::json!({"receipt_id": r.id, "via": via_text, "returned": results.len(), "withheld": withheld.total}),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(AgentSearchResponse {
        receipt_id: r.id,
        receipt_display_id: display_id(&r.id),
        query: q,
        returned: results.len() as i64,
        results,
        withheld,
    })
}

async fn agents_dto(state: &AppState, snap: &Snapshot, owner: Option<Uuid>) -> ApiResult<Vec<Agent>> {
    let rows = sqlx::query!(
        r#"SELECT a.principal_id, a.owner_id, a.token_prefix,
                  (SELECT count(*) FROM receipts r WHERE r.agent_id = a.principal_id AND r.created_at > now() - interval '7 days') AS "q7!"
           FROM agents a JOIN principals p ON p.id = a.principal_id
           WHERE ($1::uuid IS NULL OR a.owner_id = $1)
           ORDER BY lower(p.name), a.principal_id"#,
        owner
    )
    .fetch_all(&state.db)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let scope = snap.agent_scopes.get(&r.principal_id).into_iter().flatten().filter(|&f| snap.folder_idx.contains_key(f)).map(|f| snap.item_ref(*f)).collect();
            Some(Agent {
                id: r.principal_id,
                name: snap.display(r.principal_id),
                owner: principal_ref(snap, r.owner_id)?,
                scope,
                token_prefix: r.token_prefix,
                queries_7d: r.q7,
            })
        })
        .collect())
}

#[utoipa::path(get, path = "/agents", operation_id = "listAgents",
    responses((status = 200, body = AgentList), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn list_agents(State(state): State<AppState>, ctx: Ctx) -> ApiResult<axum::Json<AgentList>> {
    let snap = Snapshot::load(&state.db, &[]).await?;
    let owner = if ctx.is_admin() { None } else { Some(ctx.subject_id()) };
    Ok(axum::Json(AgentList { agents: agents_dto(&state, &snap, owner).await? }))
}

#[utoipa::path(post, path = "/agents", operation_id = "createAgent", request_body = CreateAgentRequest,
    responses((status = 201, body = AgentCreated),
        (status = 409, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn create_agent(State(state): State<AppState>, ctx: Ctx, Json(body): Json<CreateAgentRequest>) -> ApiResult<Response> {
    ctx.require_write()?;
    let name = body.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err(ApiError::validation("Agent names are 1 to 80 characters."));
    }
    if body.scope_folder_ids.is_empty() || body.scope_folder_ids.len() > 50 {
        return Err(ApiError::validation("Pick 1 to 50 scope folders."));
    }
    if !ctx.is_admin() && (body.owner_id != ctx.user.id || ctx.user.is_external) {
        return Err(ApiError::Forbidden("You can create agents only for yourself.".into()));
    }
    let snap = Snapshot::load(&state.db, &[]).await?;
    let owner = snap.principals.get(&body.owner_id).ok_or_else(|| ApiError::validation("Unknown owner."))?;
    if owner.kind != PrincipalKind::User || owner.external {
        return Err(ApiError::validation("Agent owners must be internal users."));
    }
    let me = subject(&snap, ctx.user.id)?;
    let mut scope: Vec<Uuid> = Vec::new();
    for f in &body.scope_folder_ids {
        let &idx = snap.folder_idx.get(f).ok_or_else(|| ApiError::validation("Scope entries must be folders."))?;
        if !ctx.is_admin() && !snap.item_dec(&me, Target { folder: idx, file: None }).reached {
            return Err(ApiError::NotFound);
        }
        if !scope.contains(f) {
            scope.push(*f);
        }
    }
    let dup = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM agents a JOIN principals p ON p.id = a.principal_id
                          WHERE a.owner_id = $1 AND lower(p.name) = lower($2)) AS "e!""#,
        body.owner_id,
        name
    )
    .fetch_one(&state.db)
    .await?;
    if dup {
        return Err(ApiError::NameTaken(format!("{} already has an agent named {name}.", owner.name)));
    }
    let (token, prefix) = new_agent_token();
    let mut tx = state.db.begin().await?;
    let id = sqlx::query_scalar!("INSERT INTO principals (kind, name) VALUES ('agent', $1) RETURNING id", name)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query!(
        "INSERT INTO agents (principal_id, owner_id, token_hash, token_prefix, created_by) VALUES ($1, $2, $3, $4, $5)",
        id,
        body.owner_id,
        sha256(token.as_bytes()),
        prefix,
        ctx.user.id
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| if is_unique_violation(&e, None) { ApiError::Internal("token collision".into()) } else { e.into() })?;
    sqlx::query!("INSERT INTO agent_scopes (agent_id, folder_id) SELECT $1, unnest($2::uuid[])", id, &scope)
        .execute(&mut *tx)
        .await?;
    let scope_paths: Vec<String> = scope.iter().filter_map(|f| snap.item_path(*f)).collect();
    audit::record(
        &mut *tx,
        audit::Event {
            actor_id: Some(ctx.user.id),
            actor_display: Some(&ctx.user.name),
            action: "agent.create",
            target_kind: "agent",
            target_id: Some(id),
            target_display: &name,
            summary: format!("{} created agent {name} for {} (scope {})", ctx.user.name, owner.name, scope_paths.join(", ")),
            detail: serde_json::json!({"owner_id": body.owner_id, "scope": scope_paths, "token_prefix": prefix}),
        },
    )
    .await?;
    tx.commit().await?;
    let agent = Agent {
        id,
        name,
        owner: principal_ref(&snap, body.owner_id).ok_or(ApiError::NotFound)?,
        scope: scope.iter().map(|f| snap.item_ref(*f)).collect(),
        token_prefix: prefix,
        queries_7d: 0,
    };
    Ok((StatusCode::CREATED, axum::Json(AgentCreated { agent, token })).into_response())
}

async fn agent_owner(state: &AppState, agent_id: Uuid) -> ApiResult<Option<Uuid>> {
    Ok(sqlx::query_scalar!("SELECT owner_id FROM agents WHERE principal_id = $1", agent_id).fetch_optional(&state.db).await?)
}

#[utoipa::path(post, path = "/agents/{agent_id}/query", operation_id = "queryAsAgent", params(("agent_id" = Uuid, Path)),
    request_body = AgentSearchRequest,
    responses((status = 200, body = AgentSearchResponse), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn query_as_agent(
    State(state): State<AppState>,
    ctx: Ctx,
    Path(agent_id): Path<Uuid>,
    Json(body): Json<AgentSearchRequest>,
) -> ApiResult<axum::Json<AgentSearchResponse>> {
    ctx.require_write()?;
    let owner = agent_owner(&state, agent_id).await?.ok_or(ApiError::NotFound)?;
    if !ctx.is_admin() && owner != ctx.user.id {
        return Err(ApiError::NotFound);
    }
    Ok(axum::Json(run_agent_query(&state, agent_id, &body, ReceiptVia::Console, Some((ctx.user.id, ctx.user.name.clone()))).await?))
}

#[utoipa::path(post, path = "/agent-api/search", operation_id = "agentSearch", security(("agentToken" = [])),
    request_body = AgentSearchRequest,
    responses((status = 200, body = AgentSearchResponse),
        (status = 429, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn agent_search(State(state): State<AppState>, headers: HeaderMap, Json(body): Json<AgentSearchRequest>) -> ApiResult<axum::Json<AgentSearchResponse>> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|t| t.starts_with("cfr_") && t.len() <= 64)
        .ok_or(ApiError::Unauthenticated)?;
    let agent_id = sqlx::query_scalar!(
        "SELECT a.principal_id FROM agents a JOIN users u ON u.principal_id = a.owner_id
         WHERE a.token_hash = $1 AND u.disabled_at IS NULL",
        sha256(token.as_bytes())
    )
        .fetch_optional(&state.db)
        .await?
        .ok_or(ApiError::Unauthenticated)?;
    if let Err(wait) = state.take_agent_token(agent_id) {
        return Err(ApiError::RateLimited { retry_after: wait, detail: "This agent token is limited to 60 requests per minute.".into() });
    }
    Ok(axum::Json(run_agent_query(&state, agent_id, &body, ReceiptVia::Api, None).await?))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReceiptQuery {
    pub agent_id: Option<Uuid>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Serialize, Deserialize)]
struct TimeCursor {
    t: DateTime<Utc>,
    i: Uuid,
}

fn agent_ref(id: Uuid, name: String) -> PrincipalRef {
    PrincipalRef { id, kind: PrincipalKind::Agent, name, external: false }
}

#[utoipa::path(get, path = "/receipts", operation_id = "listReceipts", params(ReceiptQuery),
    responses((status = 200, body = ReceiptPage), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn list_receipts(State(state): State<AppState>, ctx: Ctx, Query(q): Query<ReceiptQuery>) -> ApiResult<axum::Json<ReceiptPage>> {
    let limit = q.limit.unwrap_or(100);
    if !(1..=200).contains(&limit) {
        return Err(ApiError::validation("limit must be between 1 and 200."));
    }
    let cur: Option<TimeCursor> = q.cursor.as_deref().map(decode_cursor).transpose()?;
    let owner = if ctx.is_admin() { None } else { Some(ctx.subject_id()) };
    let rows = sqlx::query!(
        r#"SELECT r.id, r.agent_id, p.name, r.query, r.via AS "via: ReceiptVia", r.returned_count AS "returned_count!",
                  r.withheld_label_blocks_agents, r.withheld_outside_agent_scope, r.withheld_owner_lacks_access, r.created_at
           FROM receipts r JOIN agents a ON a.principal_id = r.agent_id JOIN principals p ON p.id = r.agent_id
           WHERE ($1::uuid IS NULL OR r.agent_id = $1) AND ($2::uuid IS NULL OR a.owner_id = $2)
             AND ($3::timestamptz IS NULL OR (r.created_at, r.id) < ($3, $4))
           ORDER BY r.created_at DESC, r.id DESC LIMIT $5"#,
        q.agent_id,
        owner,
        cur.as_ref().map(|c| c.t),
        cur.as_ref().map(|c| c.i).unwrap_or_default(),
        limit + 1
    )
    .fetch_all(&state.db)
    .await?;
    let more = rows.len() as i64 > limit;
    let receipts: Vec<Receipt> = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| Receipt {
            id: r.id,
            display_id: display_id(&r.id),
            agent: agent_ref(r.agent_id, r.name),
            query: r.query,
            via: r.via,
            returned: r.returned_count as i64,
            withheld: withheld_dto(r.withheld_label_blocks_agents, r.withheld_outside_agent_scope, r.withheld_owner_lacks_access),
            created_at: r.created_at,
        })
        .collect();
    let next_cursor = if more { receipts.last().map(|r| encode_cursor(&TimeCursor { t: r.created_at, i: r.id })) } else { None };
    Ok(axum::Json(ReceiptPage { receipts, next_cursor }))
}

fn withheld_dto(a: i32, b: i32, c: i32) -> WithheldCounts {
    WithheldCounts { label_blocks_agents: a as i64, outside_agent_scope: b as i64, owner_lacks_access: c as i64, total: (a + b + c) as i64 }
}

#[derive(Deserialize)]
struct ReturnedItem {
    id: Uuid,
    path: String,
    kind: ItemKind,
    label: Option<Label>,
}

#[utoipa::path(get, path = "/receipts/{receipt_id}", operation_id = "getReceipt", params(("receipt_id" = Uuid, Path)),
    responses((status = 200, body = ReceiptDetail), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn get_receipt(State(state): State<AppState>, ctx: Ctx, Path(receipt_id): Path<Uuid>) -> ApiResult<axum::Json<ReceiptDetail>> {
    let r = sqlx::query!(
        r#"SELECT r.id, r.agent_id, p.name, a.owner_id, r.query, r.via AS "via: ReceiptVia", r.returned, r.returned_count AS "returned_count!",
                  r.withheld_label_blocks_agents, r.withheld_outside_agent_scope, r.withheld_owner_lacks_access, r.created_at,
                  r.policy_version, r.invoked_by, ip.name AS "invoker_name?", u.is_external AS "invoker_external?"
           FROM receipts r JOIN agents a ON a.principal_id = r.agent_id JOIN principals p ON p.id = r.agent_id
           LEFT JOIN principals ip ON ip.id = r.invoked_by LEFT JOIN users u ON u.principal_id = r.invoked_by
           WHERE r.id = $1"#,
        receipt_id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or(ApiError::NotFound)?;
    if !ctx.is_admin() && r.owner_id != ctx.subject_id() {
        return Err(ApiError::NotFound);
    }
    let items: Vec<ReturnedItem> = serde_json::from_value(r.returned).map_err(|e| ApiError::Internal(format!("receipt json: {e}")))?;
    let invoked_by = match (r.invoked_by, r.invoker_name) {
        (Some(id), Some(name)) => Some(PrincipalRef { id, kind: PrincipalKind::User, name, external: r.invoker_external.unwrap_or(false) }),
        _ => None,
    };
    Ok(axum::Json(ReceiptDetail {
        receipt: Receipt {
            id: r.id,
            display_id: display_id(&r.id),
            agent: agent_ref(r.agent_id, r.name),
            query: r.query,
            via: r.via,
            returned: r.returned_count as i64,
            withheld: withheld_dto(r.withheld_label_blocks_agents, r.withheld_outside_agent_scope, r.withheld_owner_lacks_access),
            created_at: r.created_at,
        },
        invoked_by,
        policy_version: r.policy_version,
        returned_items: items.into_iter().map(|i| ItemRefKind { id: i.id, path: i.path, kind: i.kind, label: i.label }).collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_headline_markers() {
        let (plain, parts) = snippet_parts("Our \u{1}refund\u{2}  \u{1}policy\u{2} covers\nannual plans");
        assert_eq!(plain, "Our refund policy covers annual plans");
        let m: Vec<(&str, bool)> = parts.iter().map(|p| (p.text.as_str(), p.is_match)).collect();
        assert_eq!(m, vec![("Our ", false), ("refund", true), (" ", false), ("policy", true), (" covers annual plans", false)]);
    }
}
