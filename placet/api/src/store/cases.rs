//! Cases, documents, reviewer evidence, overrides, decisions. SQL only; rules live in `domain`.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::types::Json;
use sqlx::PgExecutor;

use crate::domain::types::*;
use crate::error::AppResult;

/// A case with its pinned policy version (case detail, every write path).
#[derive(Debug, Clone)]
pub struct CaseRow {
    pub id: i64,
    pub member_id: String,
    pub member_age: i16,
    pub member_sex: Sex,
    pub urgency: Urgency,
    pub status: CaseStatus,
    pub cpt_codes: Vec<String>,
    pub icd10_codes: Vec<String>,
    pub service_name: String,
    pub provider_name: Option<String>,
    pub policy_id: i64,
    pub policy_name: String,
    pub policy_disclaimer: String,
    pub policy_version_id: i64,
    pub policy_version: i32,
    pub tree: Json<Tree>,
    pub received_at: DateTime<Utc>,
    pub due_at: DateTime<Utc>,
    pub decided_at: Option<DateTime<Utc>>,
    pub recommendation: Recommendation,
    pub version: i32,
    pub assignee_id: Option<i64>,
    pub assignee_name: Option<String>,
    pub assignee_role: Option<Role>,
}

impl CaseRow {
    pub fn assignee(&self) -> Option<UserRef> {
        match (self.assignee_id, &self.assignee_name, self.assignee_role) {
            (Some(id), Some(name), Some(role)) => Some(UserRef { id, name: name.clone(), role }),
            _ => None,
        }
    }
    pub fn codes(&self) -> RequestCodes {
        RequestCodes { cpt: self.cpt_codes.clone(), icd10: self.icd10_codes.clone() }
    }
}

pub async fn get(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<CaseRow>> {
    Ok(sqlx::query_as!(
        CaseRow,
        r#"SELECT c.id, c.member_id, c.member_age, c.member_sex AS "member_sex: Sex", c.urgency AS "urgency: Urgency",
                  c.status AS "status: CaseStatus", c.cpt_codes, c.icd10_codes, c.service_name, c.provider_name,
                  c.policy_id, p.name AS policy_name, p.disclaimer AS policy_disclaimer,
                  c.policy_version_id, pv.version AS policy_version, pv.tree AS "tree: Json<Tree>",
                  c.received_at, c.due_at, c.decided_at, c.recommendation AS "recommendation: Recommendation",
                  c.version, u.id AS "assignee_id?", u.name AS "assignee_name?", u.role AS "assignee_role?: Role"
           FROM cases c
           JOIN policies p ON p.id = c.policy_id
           JOIN policy_versions pv ON pv.id = c.policy_version_id
           LEFT JOIN users u ON u.id = c.assignee_id
           WHERE c.id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?)
}

/// Row-lock a case for a write (serializes writers on one case; publish locks in id order).
/// NO KEY UPDATE: ids never change, and evidence/decision inserts (KEY SHARE on cases) stay compatible.
pub async fn lock(db: impl PgExecutor<'_>, id: i64) -> AppResult<bool> {
    Ok(sqlx::query_scalar!("SELECT id FROM cases WHERE id = $1 FOR NO KEY UPDATE", id)
        .fetch_optional(db)
        .await?
        .is_some())
}

#[derive(Debug, Clone)]
pub struct DocRow {
    pub id: i64,
    pub case_id: i64,
    pub kind: DocumentKind,
    pub title: String,
    pub document_date: NaiveDate,
    pub body: String,
}

pub async fn documents(db: impl PgExecutor<'_>, case_ids: &[i64]) -> AppResult<Vec<DocRow>> {
    Ok(sqlx::query_as!(
        DocRow,
        r#"SELECT id, case_id, kind AS "kind: DocumentKind", title, document_date, body
           FROM documents WHERE case_id = ANY($1) ORDER BY case_id, position"#,
        case_ids
    )
    .fetch_all(db)
    .await?)
}

#[derive(Debug, Clone)]
pub struct EvidenceRow {
    pub id: i64,
    pub case_id: i64,
    pub criterion_key: String,
    pub document_id: i64,
    pub start_u16: i32,
    pub end_u16: i32,
    pub added_by: i64,
    pub added_by_name: String,
    pub added_by_role: Role,
}

pub async fn evidence(db: impl PgExecutor<'_>, case_ids: &[i64]) -> AppResult<Vec<EvidenceRow>> {
    Ok(sqlx::query_as!(
        EvidenceRow,
        r#"SELECT e.id, e.case_id, e.criterion_key, e.document_id, e.start_u16, e.end_u16, e.added_by,
                  u.name AS added_by_name, u.role AS "added_by_role: Role"
           FROM case_evidence e JOIN users u ON u.id = e.added_by
           WHERE e.case_id = ANY($1) ORDER BY e.case_id, e.id"#,
        case_ids
    )
    .fetch_all(db)
    .await?)
}

#[derive(Debug, Clone)]
pub struct OverrideRow {
    pub case_id: i64,
    pub criterion_key: String,
    pub status: Status,
    pub reason: String,
    pub set_by: i64,
    pub set_by_name: String,
    pub set_by_role: Role,
    pub set_at: DateTime<Utc>,
}

pub async fn overrides(db: impl PgExecutor<'_>, case_ids: &[i64]) -> AppResult<Vec<OverrideRow>> {
    Ok(sqlx::query_as!(
        OverrideRow,
        r#"SELECT o.case_id, o.criterion_key, o.status AS "status: Status", o.reason, o.set_by,
                  u.name AS set_by_name, u.role AS "set_by_role: Role", o.set_at
           FROM case_overrides o JOIN users u ON u.id = o.set_by
           WHERE o.case_id = ANY($1) ORDER BY o.case_id, o.criterion_key"#,
        case_ids
    )
    .fetch_all(db)
    .await?)
}

#[derive(Debug, Clone)]
pub struct DecisionRow {
    pub id: i64,
    pub action: DecisionAction,
    pub note: Option<String>,
    pub rationale: Option<String>,
    pub unmet_criterion_keys: Vec<String>,
    pub actor_id: i64,
    pub actor_name: String,
    pub actor_role: Role,
    pub created_at: DateTime<Utc>,
}

pub async fn decisions(db: impl PgExecutor<'_>, case_id: i64) -> AppResult<Vec<DecisionRow>> {
    Ok(sqlx::query_as!(
        DecisionRow,
        r#"SELECT d.id, d.action AS "action: DecisionAction", d.note, d.rationale, d.unmet_criterion_keys,
                  d.actor_id, u.name AS actor_name, d.actor_role AS "actor_role: Role", d.created_at
           FROM decisions d JOIN users u ON u.id = d.actor_id
           WHERE d.case_id = $1 ORDER BY d.id"#,
        case_id
    )
    .fetch_all(db)
    .await?)
}

/// Write the denormalized evaluation, bump the version, assign the actor if unassigned.
pub async fn store_evaluation(
    db: impl PgExecutor<'_>,
    case_id: i64,
    rec: Recommendation,
    counts: Counts,
    actor: Option<i64>,
) -> AppResult<i32> {
    Ok(sqlx::query_scalar!(
        "UPDATE cases SET recommendation = $2, met_count = $3, not_met_count = $4, not_found_count = $5,
                version = version + 1, updated_at = now(),
                assignee_id = CASE WHEN decided_at IS NULL THEN COALESCE(assignee_id, $6) ELSE assignee_id END
         WHERE id = $1 RETURNING version",
        case_id,
        rec as Recommendation,
        counts.met as i16,
        counts.not_met as i16,
        counts.not_found as i16,
        actor
    )
    .fetch_one(db)
    .await?)
}

/// A new case (POST /api/cases); `received_at` = now.
pub struct NewCaseRow<'a> {
    pub member_id: &'a str,
    pub age: i16,
    pub sex: Sex,
    pub urgency: Urgency,
    pub cpt_codes: &'a [String],
    pub icd10_codes: &'a [String],
    pub service_name: &'a str,
    pub provider_name: Option<&'a str>,
    pub policy_id: i64,
    pub policy_version_id: i64,
    pub received_at: DateTime<Utc>,
    pub due_at: DateTime<Utc>,
    pub recommendation: Recommendation,
    pub counts: Counts,
    pub created_by: i64,
}

pub async fn insert(db: impl PgExecutor<'_>, c: &NewCaseRow<'_>) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO cases (member_id, member_age, member_sex, urgency, cpt_codes, icd10_codes, service_name,
                            provider_name, policy_id, policy_version_id, received_at, due_at, recommendation,
                            initial_recommendation, met_count, not_met_count, not_found_count, assignee_id, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13, $14, $15, $16, $17, $17)
         RETURNING id",
        c.member_id,
        c.age,
        c.sex as Sex,
        c.urgency as Urgency,
        c.cpt_codes,
        c.icd10_codes,
        c.service_name,
        c.provider_name,
        c.policy_id,
        c.policy_version_id,
        c.received_at,
        c.due_at,
        c.recommendation as Recommendation,
        c.counts.met as i16,
        c.counts.not_met as i16,
        c.counts.not_found as i16,
        c.created_by
    )
    .fetch_one(db)
    .await?)
}

/// Bulk insert documents (one round trip). Returns ids in input order (matched by position).
pub async fn insert_documents(
    db: impl PgExecutor<'_>,
    case_ids: &[i64],
    positions: &[i16],
    kinds: &[DocumentKind],
    titles: &[String],
    dates: &[NaiveDate],
    bodies: &[String],
) -> AppResult<Vec<(i64, i64, i16)>> {
    let rows = sqlx::query!(
        r#"INSERT INTO documents (case_id, position, kind, title, document_date, body)
           SELECT * FROM UNNEST($1::int8[], $2::int2[], $3::document_kind[], $4::text[], $5::date[], $6::text[])
           RETURNING id, case_id, position"#,
        case_ids,
        positions,
        kinds as &[DocumentKind],
        titles,
        dates,
        bodies
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.case_id, r.position)).collect())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_evidence(
    db: impl PgExecutor<'_>,
    case_id: i64,
    key: &str,
    document_id: i64,
    start: i32,
    end: i32,
    quote: &str,
    by: i64,
) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO case_evidence (case_id, criterion_key, document_id, start_u16, end_u16, quote, added_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
        case_id,
        key,
        document_id,
        start,
        end,
        quote,
        by
    )
    .fetch_one(db)
    .await?)
}

/// Delete one evidence row of a case; returns (criterion_key, quote) when it existed.
pub async fn delete_evidence(db: impl PgExecutor<'_>, case_id: i64, id: i64) -> AppResult<Option<(String, String)>> {
    Ok(sqlx::query!(
        "DELETE FROM case_evidence WHERE case_id = $1 AND id = $2 RETURNING criterion_key, quote",
        case_id,
        id
    )
    .fetch_optional(db)
    .await?
    .map(|r| (r.criterion_key, r.quote)))
}

pub async fn upsert_override(
    db: impl PgExecutor<'_>,
    case_id: i64,
    key: &str,
    status: Status,
    reason: &str,
    by: i64,
) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO case_overrides (case_id, criterion_key, status, reason, set_by) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (case_id, criterion_key)
         DO UPDATE SET status = EXCLUDED.status, reason = EXCLUDED.reason, set_by = EXCLUDED.set_by, set_at = now()",
        case_id,
        key,
        status as Status,
        reason,
        by
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Returns the removed override's (status, reason).
pub async fn delete_override(db: impl PgExecutor<'_>, case_id: i64, key: &str) -> AppResult<Option<(Status, String)>> {
    Ok(sqlx::query!(
        r#"DELETE FROM case_overrides WHERE case_id = $1 AND criterion_key = $2
           RETURNING status AS "status: Status", reason"#,
        case_id,
        key
    )
    .fetch_optional(db)
    .await?
    .map(|r| (r.status, r.reason)))
}

pub struct NewDecision<'a> {
    pub case_id: i64,
    pub action: DecisionAction,
    pub note: Option<&'a str>,
    pub rationale: Option<&'a str>,
    pub unmet: &'a [String],
    pub actor_id: i64,
    pub actor_role: Role,
    pub policy_version_id: i64,
    pub recommendation: Recommendation,
}

pub async fn insert_decision(db: impl PgExecutor<'_>, d: &NewDecision<'_>) -> AppResult<(i64, DateTime<Utc>)> {
    let r = sqlx::query!(
        "INSERT INTO decisions (case_id, action, note, rationale, unmet_criterion_keys, actor_id, actor_role,
                                policy_version_id, recommendation)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id, created_at",
        d.case_id,
        d.action as DecisionAction,
        d.note,
        d.rationale,
        d.unmet,
        d.actor_id,
        d.actor_role as Role,
        d.policy_version_id,
        d.recommendation as Recommendation
    )
    .fetch_one(db)
    .await?;
    Ok((r.id, r.created_at))
}

/// Per-criterion snapshot for Insights (bulk).
#[allow(clippy::too_many_arguments)]
pub async fn insert_decision_criteria(
    db: impl PgExecutor<'_>,
    decision_ids: &[i64],
    keys: &[String],
    texts: &[String],
    engine: &[Status],
    finals: &[Status],
    overridden: &[bool],
) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO decision_criteria (decision_id, criterion_key, criterion_text, engine_status, final_status, overridden)
         SELECT * FROM UNNEST($1::int8[], $2::text[], $3::text[], $4::criterion_status[], $5::criterion_status[], $6::bool[])",
        decision_ids,
        keys,
        texts,
        engine as &[Status],
        finals as &[Status],
        overridden
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Apply a decision's status change. Route clears the assignee; decisions otherwise keep or set it.
pub async fn set_status(
    db: impl PgExecutor<'_>,
    case_id: i64,
    status: CaseStatus,
    clear_assignee: bool,
    actor: i64,
) -> AppResult<i32> {
    Ok(sqlx::query_scalar!(
        "UPDATE cases SET status = $2,
                decided_at = CASE WHEN $2 IN ('approved'::case_status, 'denied'::case_status) THEN now() ELSE NULL END,
                assignee_id = CASE WHEN $3 THEN NULL ELSE COALESCE(assignee_id, $4) END,
                version = version + 1, updated_at = now()
         WHERE id = $1 RETURNING version",
        case_id,
        status as CaseStatus,
        clear_assignee,
        actor
    )
    .fetch_one(db)
    .await?)
}

// ------------------------------------------------------------------ worklist

#[derive(Debug, Clone)]
pub struct SummaryRow {
    pub id: i64,
    pub member_id: String,
    pub member_age: i16,
    pub member_sex: Sex,
    pub service_name: String,
    pub cpt_codes: Vec<String>,
    pub icd10_codes: Vec<String>,
    pub urgency: Urgency,
    pub status: CaseStatus,
    pub recommendation: Recommendation,
    pub policy_id: i64,
    pub policy_name: String,
    pub received_at: DateTime<Utc>,
    pub due_at: DateTime<Utc>,
    pub decided_at: Option<DateTime<Utc>>,
    pub assignee_id: Option<i64>,
    pub assignee_name: Option<String>,
    pub assignee_role: Option<Role>,
}

/// Worklist filters (all optional except tab/sort/paging). `member_like` is an escaped LIKE pattern.
#[derive(Debug, Clone)]
pub struct Filter {
    pub tab: String,
    pub urgency: Option<Urgency>,
    pub policy_id: Option<i64>,
    pub mine: Option<i64>,
    pub sla: Option<String>,
    pub member_like: Option<String>,
    pub code: Option<String>,
    pub sort: String,
    pub limit: i64,
    pub offset: i64,
    pub now: DateTime<Utc>,
}

pub async fn list(db: impl PgExecutor<'_>, f: &Filter) -> AppResult<Vec<SummaryRow>> {
    Ok(sqlx::query_as!(
        SummaryRow,
        r#"SELECT c.id, c.member_id, c.member_age, c.member_sex AS "member_sex: Sex", c.service_name,
                  c.cpt_codes, c.icd10_codes, c.urgency AS "urgency: Urgency", c.status AS "status: CaseStatus",
                  c.recommendation AS "recommendation: Recommendation", c.policy_id, p.name AS policy_name,
                  c.received_at, c.due_at, c.decided_at,
                  u.id AS "assignee_id?", u.name AS "assignee_name?", u.role AS "assignee_role?: Role"
           FROM cases c
           JOIN policies p ON p.id = c.policy_id
           LEFT JOIN users u ON u.id = c.assignee_id
           WHERE (CASE WHEN $1::text = 'decided' THEN c.decided_at IS NOT NULL ELSE c.status::text = $1 END)
             AND ($2::urgency IS NULL OR c.urgency = $2)
             AND ($3::int8 IS NULL OR c.policy_id = $3)
             AND ($4::int8 IS NULL OR c.assignee_id = $4)
             AND ($5::text IS NULL OR (c.decided_at IS NULL AND CASE $5
                    WHEN 'overdue' THEN c.due_at <= $6
                    WHEN 'due_soon' THEN c.due_at > $6 AND (c.due_at - $6) * 4 < (c.due_at - c.received_at)
                    ELSE (c.due_at - $6) * 4 >= (c.due_at - c.received_at) END))
             AND ($7::text IS NULL OR c.member_id LIKE $7)
             AND ($8::text IS NULL OR (c.cpt_codes || c.icd10_codes) @> ARRAY[$8::text])
           ORDER BY CASE WHEN $9 = 'due_at' THEN c.due_at END ASC,
                    CASE WHEN $9 = '-due_at' THEN c.due_at END DESC,
                    CASE WHEN $9 = 'received_at' THEN c.received_at END ASC,
                    CASE WHEN $9 = '-received_at' THEN c.received_at END DESC,
                    c.id ASC
           LIMIT $10 OFFSET $11"#,
        f.tab,
        f.urgency as Option<Urgency>,
        f.policy_id,
        f.mine,
        f.sla,
        f.now,
        f.member_like,
        f.code,
        f.sort,
        f.limit,
        f.offset
    )
    .fetch_all(db)
    .await?)
}

/// Per-tab counts with every filter except the tab.
pub async fn counts(db: impl PgExecutor<'_>, f: &Filter) -> AppResult<(i64, i64, i64, i64)> {
    let r = sqlx::query!(
        r#"SELECT COUNT(*) FILTER (WHERE c.status = 'open') AS "open!",
                  COUNT(*) FILTER (WHERE c.status = 'with_physician') AS "with_physician!",
                  COUNT(*) FILTER (WHERE c.status = 'waiting_on_info') AS "waiting_on_info!",
                  COUNT(*) FILTER (WHERE c.decided_at IS NOT NULL) AS "decided!"
           FROM cases c
           WHERE ($1::urgency IS NULL OR c.urgency = $1)
             AND ($2::int8 IS NULL OR c.policy_id = $2)
             AND ($3::int8 IS NULL OR c.assignee_id = $3)
             AND ($4::text IS NULL OR (c.decided_at IS NULL AND CASE $4
                    WHEN 'overdue' THEN c.due_at <= $5
                    WHEN 'due_soon' THEN c.due_at > $5 AND (c.due_at - $5) * 4 < (c.due_at - c.received_at)
                    ELSE (c.due_at - $5) * 4 >= (c.due_at - c.received_at) END))
             AND ($6::text IS NULL OR c.member_id LIKE $6)
             AND ($7::text IS NULL OR (c.cpt_codes || c.icd10_codes) @> ARRAY[$7::text])"#,
        f.urgency as Option<Urgency>,
        f.policy_id,
        f.mine,
        f.sla,
        f.now,
        f.member_like,
        f.code
    )
    .fetch_one(db)
    .await?;
    Ok((r.open, r.with_physician, r.waiting_on_info, r.decided))
}

// ------------------------------------------------------------------ replay / publish

/// Minimal case facts for re-evaluation in bulk.
#[derive(Debug, Clone)]
pub struct EvalCase {
    pub id: i64,
    pub member_id: String,
    pub status: CaseStatus,
    pub cpt_codes: Vec<String>,
    pub icd10_codes: Vec<String>,
    pub policy_version_id: i64,
    pub received_at: DateTime<Utc>,
    pub due_at: DateTime<Utc>,
}

/// Replay window: undecided cases of the policy + cases decided since `since`, newest first.
pub async fn replay_window(
    db: impl PgExecutor<'_>,
    policy_id: i64,
    since: DateTime<Utc>,
    limit: i64,
) -> AppResult<Vec<EvalCase>> {
    Ok(sqlx::query_as!(
        EvalCase,
        r#"SELECT id, member_id, status AS "status: CaseStatus", cpt_codes, icd10_codes, policy_version_id,
                  received_at, due_at
           FROM cases
           WHERE policy_id = $1 AND (decided_at IS NULL OR decided_at >= $2)
           ORDER BY received_at DESC, id DESC
           LIMIT $3"#,
        policy_id,
        since,
        limit
    )
    .fetch_all(db)
    .await?)
}

/// Undecided cases of a policy, row-locked in id order (publish).
pub async fn lock_undecided(db: impl PgExecutor<'_>, policy_id: i64) -> AppResult<Vec<EvalCase>> {
    Ok(sqlx::query_as!(
        EvalCase,
        r#"SELECT id, member_id, status AS "status: CaseStatus", cpt_codes, icd10_codes, policy_version_id,
                  received_at, due_at
           FROM cases WHERE policy_id = $1 AND decided_at IS NULL
           ORDER BY id FOR NO KEY UPDATE"#,
        policy_id
    )
    .fetch_all(db)
    .await?)
}

/// Move cases to a version with their fresh evaluations (bulk UPDATE ... FROM UNNEST).
#[allow(clippy::too_many_arguments)]
pub async fn move_to_version(
    db: impl PgExecutor<'_>,
    version_id: i64,
    ids: &[i64],
    recs: &[Recommendation],
    met: &[i16],
    not_met: &[i16],
    not_found: &[i16],
) -> AppResult<u64> {
    let r = sqlx::query!(
        "UPDATE cases c SET policy_version_id = $1, recommendation = u.rec, met_count = u.met,
                not_met_count = u.nm, not_found_count = u.nf, version = c.version + 1, updated_at = now()
         FROM UNNEST($2::int8[], $3::recommendation[], $4::int2[], $5::int2[], $6::int2[]) AS u(id, rec, met, nm, nf)
         WHERE c.id = u.id",
        version_id,
        ids,
        recs as &[Recommendation],
        met,
        not_met,
        not_found
    )
    .execute(db)
    .await?;
    Ok(r.rows_affected())
}
