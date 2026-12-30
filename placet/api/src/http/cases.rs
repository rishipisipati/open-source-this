//! Worklist, new request, case review, evidence, overrides, decisions (endpoints 5-13).
//! Every write: lock the case row, apply the change, re-evaluate, store the denormalized result,
//! write the audit row, commit (one transaction).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use sqlx::PgConnection;
use std::collections::HashMap;

use super::auth::CurrentUser;
use super::params::Query;
use super::{path_id, ApiJson, AppState};
use crate::domain::types::*;
use crate::domain::{catalog, decide, engine, sla, text};
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::*;
use crate::store::audit::{self, Entry};
use crate::store::cases::{self as store, CaseRow, DocRow, EvidenceRow, OverrideRow};
use crate::store::policies;

// ------------------------------------------------------------------ shared helpers

/// A case with everything the engine needs.
pub(crate) struct Loaded {
    pub row: CaseRow,
    pub docs: Vec<DocRow>,
    pub evidence: Vec<EvidenceRow>,
    pub overrides: Vec<OverrideRow>,
}

impl Loaded {
    fn tree(&self) -> &Group {
        &self.row.tree.0 .0
    }
    fn evaluate(&self) -> Evaluation {
        evaluate_inputs(self.tree(), &self.row.codes(), self.row.received_at, &self.docs, &self.evidence, &self.overrides)
    }
    fn number_of(&self, key: &str) -> usize {
        self.tree().leaf(key).map_or(0, |(n, _)| n)
    }
}

pub(crate) fn engine_docs(docs: &[DocRow]) -> Vec<Doc> {
    docs.iter().map(|d| Doc { id: d.id, date: d.document_date, text: d.body.clone() }).collect()
}

pub(crate) fn engine_evidence(ev: &[EvidenceRow]) -> Vec<EvidenceIn> {
    ev.iter()
        .map(|e| EvidenceIn {
            attachment_id: Some(e.id),
            criterion_key: e.criterion_key.clone(),
            document_id: e.document_id,
            start: usize::try_from(e.start_u16).unwrap_or(0),
            end: usize::try_from(e.end_u16).unwrap_or(0),
            added_by: Some(UserRef { id: e.added_by, name: e.added_by_name.clone(), role: e.added_by_role }),
        })
        .collect()
}

pub(crate) fn engine_overrides(ov: &[OverrideRow]) -> Vec<OverrideIn> {
    ov.iter()
        .map(|o| OverrideIn {
            criterion_key: o.criterion_key.clone(),
            value: Override {
                status: o.status,
                reason: o.reason.clone(),
                by: UserRef { id: o.set_by, name: o.set_by_name.clone(), role: o.set_by_role },
                at: o.set_at,
            },
        })
        .collect()
}

pub(crate) fn evaluate_inputs(
    tree: &Group,
    codes: &RequestCodes,
    received_at: DateTime<Utc>,
    docs: &[DocRow],
    evidence: &[EvidenceRow],
    overrides: &[OverrideRow],
) -> Evaluation {
    let docs = engine_docs(docs);
    let ev = engine_evidence(evidence);
    let ov = engine_overrides(overrides);
    engine::evaluate(&engine::Input {
        tree,
        codes,
        received: received_at.date_naive(),
        docs: &docs,
        evidence: &ev,
        overrides: &ov,
    })
}

/// Reviewer inputs and documents for many cases at once (replay, publish), keyed by case id.
pub(crate) struct Bulk {
    pub docs: HashMap<i64, Vec<DocRow>>,
    pub evidence: HashMap<i64, Vec<EvidenceRow>>,
    pub overrides: HashMap<i64, Vec<OverrideRow>>,
}

pub(crate) async fn load_bulk(db: &mut PgConnection, ids: &[i64]) -> AppResult<Bulk> {
    let mut b = Bulk { docs: HashMap::new(), evidence: HashMap::new(), overrides: HashMap::new() };
    for d in store::documents(&mut *db, ids).await? {
        b.docs.entry(d.case_id).or_default().push(d);
    }
    for e in store::evidence(&mut *db, ids).await? {
        b.evidence.entry(e.case_id).or_default().push(e);
    }
    for o in store::overrides(&mut *db, ids).await? {
        b.overrides.entry(o.case_id).or_default().push(o);
    }
    Ok(b)
}

fn not_found(id: i64) -> AppError {
    AppError::NotFound(format!("Case {id} does not exist."))
}

async fn load(db: &mut PgConnection, id: i64) -> AppResult<Loaded> {
    let row = store::get(&mut *db, id).await?.ok_or_else(|| not_found(id))?;
    let docs = store::documents(&mut *db, &[id]).await?;
    let evidence = store::evidence(&mut *db, &[id]).await?;
    let overrides = store::overrides(&mut *db, &[id]).await?;
    Ok(Loaded { row, docs, evidence, overrides })
}

/// Lock + load a case for a reviewer-input write; decided cases are immutable.
async fn load_for_write(db: &mut PgConnection, id: i64) -> AppResult<Loaded> {
    if !store::lock(&mut *db, id).await? {
        return Err(not_found(id));
    }
    let l = load(db, id).await?;
    if l.row.status.is_decided() {
        return Err(AppError::conflict("case-decided", "Case decided", "This case is decided and can no longer change."));
    }
    Ok(l)
}

/// Re-read reviewer inputs after a change, re-evaluate, store the result. Returns (version, eval).
async fn reevaluate_and_store(db: &mut PgConnection, l: &mut Loaded, actor: i64) -> AppResult<(i32, Evaluation)> {
    l.evidence = store::evidence(&mut *db, &[l.row.id]).await?;
    l.overrides = store::overrides(&mut *db, &[l.row.id]).await?;
    let eval = l.evaluate();
    let version = store::store_evaluation(&mut *db, l.row.id, eval.recommendation, eval.counts, Some(actor)).await?;
    Ok((version, eval))
}

fn status_of(e: &Evaluation, key: &str) -> Status {
    e.criterion(key).map_or(Status::NotFound, |c| c.status)
}

fn entry(me: &CurrentUser, action: AuditAction, row: &CaseRow, key: Option<&str>, summary: String) -> Entry {
    Entry {
        at: None,
        actor_id: me.user.id,
        actor_role: me.role(),
        action,
        case_id: Some(row.id),
        member_id: Some(row.member_id.clone()),
        policy_id: Some(row.policy_id),
        criterion_key: key.map(str::to_string),
        summary,
        before: None,
        after: None,
        note: None,
    }
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}...", s.chars().take(n).collect::<String>().trim_end())
    }
}

fn has_nul(s: &str) -> bool {
    s.contains('\0')
}

pub(crate) fn valid_member_id(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 8 && s.starts_with("M-") && b[2..].iter().all(u8::is_ascii_digit)
}

fn valid_cpt(s: &str) -> bool {
    let b = s.as_bytes();
    let an = |c: &u8| c.is_ascii_digit() || c.is_ascii_uppercase();
    b.len() == 5 && an(&b[0]) && b[1..4].iter().all(u8::is_ascii_digit) && an(&b[4])
}

fn valid_icd10(s: &str) -> bool {
    let b = s.as_bytes();
    let an = |c: &u8| c.is_ascii_digit() || c.is_ascii_uppercase();
    if b.len() < 3 || !b[0].is_ascii_uppercase() || !b[1].is_ascii_digit() || !an(&b[2]) {
        return false;
    }
    match b.len() {
        3 => true,
        5..=8 => b[3] == b'.' && b[4..].iter().all(an),
        _ => false,
    }
}

fn sla_of(row: &CaseRow, now: DateTime<Utc>) -> Sla {
    sla::sla(row.received_at, row.due_at, row.decided_at, now)
}

async fn detail(db: &mut PgConnection, id: i64, me: &CurrentUser, now: DateTime<Utc>) -> AppResult<CaseDetail> {
    let l = load(db, id).await?;
    let evaluation = l.evaluate();
    let decisions = store::decisions(&mut *db, id).await?;
    let r = &l.row;
    Ok(CaseDetail {
        id: r.id,
        version: r.version,
        status: r.status,
        as_of: now,
        member: Member { member_id: r.member_id.clone(), age: r.member_age, sex: r.member_sex },
        service_name: r.service_name.clone(),
        cpt_codes: r.cpt_codes.clone(),
        icd10_codes: r.icd10_codes.clone(),
        urgency: r.urgency,
        provider_name: r.provider_name.clone(),
        received_at: r.received_at,
        sla: sla_of(r, now),
        assignee: r.assignee(),
        allowed_actions: decide::allowed_actions(me.role(), r.status),
        editable: !r.status.is_decided(),
        policy: CasePolicy {
            id: r.policy_id,
            name: r.policy_name.clone(),
            disclaimer: r.policy_disclaimer.clone(),
            version_id: r.policy_version_id,
            version: r.policy_version,
            tree: r.tree.0.clone(),
        },
        documents: l
            .docs
            .iter()
            .map(|d| Document {
                id: d.id,
                kind: d.kind,
                title: d.title.clone(),
                document_date: d.document_date,
                text: d.body.clone(),
            })
            .collect(),
        evaluation,
        decisions: decisions
            .into_iter()
            .map(|d| Decision {
                id: d.id,
                action: d.action,
                note: d.note,
                rationale: d.rationale,
                unmet_criterion_keys: d.unmet_criterion_keys,
                by: UserRef { id: d.actor_id, name: d.actor_name, role: d.actor_role },
                at: d.created_at,
            })
            .collect(),
    })
}

// ------------------------------------------------------------------ 5. GET /api/cases

pub async fn list(State(st): State<AppState>, me: CurrentUser, q: Query) -> AppResult<Json<CaseList>> {
    let tab = q.one_of("status", &["open", "with_physician", "waiting_on_info", "decided"], "open")?;
    let urgency = match q.get("urgency") {
        None => None,
        Some(u) => Some(Urgency::parse(u).ok_or_else(|| q.bad("urgency"))?),
    };
    let policy_id = q.int("policy_id", 1, i64::MAX)?;
    let mine = q.flag("mine")?;
    let sla_f = match q.get("sla") {
        None => None,
        Some(s) => Some(sla::SlaState::parse(s).map(|_| s.to_string()).ok_or_else(|| q.bad("sla"))?),
    };
    let (member_like, code) = match q.get("q").map(str::trim) {
        None | Some("") => (None, None),
        Some(s) if s.chars().count() > 20 => return Err(q.bad("q")),
        Some(s) => {
            let up = s.to_uppercase();
            if up.starts_with("M-") {
                let esc: String = up.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
                (Some(format!("{esc}%")), None)
            } else {
                (None, Some(up))
            }
        }
    };
    let sort = q.one_of("sort", &["due_at", "-due_at", "received_at", "-received_at"], "due_at")?;
    let limit = q.int("limit", 1, 200)?.unwrap_or(50);
    let offset = q.int("offset", 0, 10_000)?.unwrap_or(0);
    let now = Utc::now();
    let f = store::Filter {
        tab: tab.clone(),
        urgency,
        policy_id,
        mine: mine.then_some(me.user.id),
        sla: sla_f,
        member_like,
        code,
        sort,
        limit,
        offset,
        now,
    };
    let rows = store::list(&st.pool, &f).await?;
    let (open, with_physician, waiting_on_info, decided) = store::counts(&st.pool, &f).await?;
    let total = match tab.as_str() {
        "open" => open,
        "with_physician" => with_physician,
        "waiting_on_info" => waiting_on_info,
        _ => decided,
    };
    let items = rows
        .into_iter()
        .map(|r| {
            let assignee = match (r.assignee_id, r.assignee_name, r.assignee_role) {
                (Some(id), Some(name), Some(role)) => Some(UserRef { id, name, role }),
                _ => None,
            };
            CaseSummary {
                id: r.id,
                member: Member { member_id: r.member_id, age: r.member_age, sex: r.member_sex },
                service_name: r.service_name,
                cpt_codes: r.cpt_codes,
                icd10_codes: r.icd10_codes,
                urgency: r.urgency,
                status: r.status,
                recommendation: r.recommendation,
                policy: PolicyRef { id: r.policy_id, name: r.policy_name },
                received_at: r.received_at,
                sla: sla::sla(r.received_at, r.due_at, r.decided_at, now),
                assignee,
                decided_at: r.decided_at,
            }
        })
        .collect();
    Ok(Json(CaseList {
        as_of: now,
        total,
        counts: CaseCounts { open, with_physician, waiting_on_info, decided },
        items,
    }))
}

// ------------------------------------------------------------------ 6. POST /api/cases

pub async fn create(
    State(st): State<AppState>,
    me: CurrentUser,
    ApiJson(mut body): ApiJson<NewCase>,
) -> AppResult<(StatusCode, Json<CaseDetail>)> {
    let mut fe = FieldErrors::new();
    body.member_id = body.member_id.trim().to_uppercase();
    if !valid_member_id(&body.member_id) {
        fe.add("member_id", "Use M- and 6 digits, e.g. M-482913.");
    }
    if !(0..=120).contains(&body.age) {
        fe.add("age", "Enter an age from 0 to 120.");
    }
    for c in body.cpt_codes.iter_mut().chain(body.icd10_codes.iter_mut()) {
        *c = c.trim().to_uppercase();
    }
    if body.cpt_codes.is_empty() || body.cpt_codes.len() > 10 {
        fe.add("cpt_codes", "Enter 1 to 10 CPT or HCPCS codes.");
    }
    for (i, c) in body.cpt_codes.iter().enumerate() {
        if !valid_cpt(c) {
            fe.add(format!("cpt_codes[{i}]"), "Enter a 5-character CPT or HCPCS code, e.g. 72148.");
        }
    }
    if body.icd10_codes.is_empty() || body.icd10_codes.len() > 12 {
        fe.add("icd10_codes", "Enter 1 to 12 ICD-10 codes.");
    }
    for (i, c) in body.icd10_codes.iter().enumerate() {
        if !valid_icd10(c) {
            fe.add(format!("icd10_codes[{i}]"), "Enter an ICD-10 code, e.g. M54.16.");
        }
    }
    let provider = body.provider_name.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    if provider.as_deref().is_some_and(|p| p.chars().count() > 120 || has_nul(p)) {
        fe.add("provider_name", "Use at most 120 characters.");
    }
    if body.documents.is_empty() || body.documents.len() > 10 {
        fe.add("documents", "Add 1 to 10 documents.");
    }
    for (i, d) in body.documents.iter().enumerate() {
        if d.text.trim().is_empty() {
            fe.add(format!("documents[{i}].text"), "Paste the document text.");
        } else if text::u16_len(&d.text) > 100_000 {
            fe.add(format!("documents[{i}].text"), "Use at most 100000 characters.");
        } else if has_nul(&d.text) {
            fe.add(format!("documents[{i}].text"), "Remove the null characters.");
        }
        if let Some(t) = &d.title {
            if t.trim().chars().count() > 80 || has_nul(t) {
                fe.add(format!("documents[{i}].title"), "Use at most 80 characters.");
            }
        }
    }
    if body.policy_id.is_some_and(|p| p < 1) {
        fe.add("policy_id", "Choose a policy.");
    }
    fe.check()?;

    let now = Utc::now();
    let mut tx = st.pool.begin().await?;
    let policy_id = match body.policy_id {
        Some(p) => p,
        None => policies::match_by_cpt(&mut *tx, &body.cpt_codes)
            .await?
            .ok_or_else(|| AppError::field("policy_id", "No policy matches these codes. Choose a policy."))?,
    };
    let version = policies::version_in_state(&mut *tx, policy_id, PolicyState::Published)
        .await?
        .ok_or_else(|| AppError::field("policy_id", "Choose an existing policy."))?;
    let tree = &version.tree.0 .0;

    let received_date = now.date_naive();
    let docs: Vec<(DocumentKind, String, NaiveDate, String)> = body
        .documents
        .iter()
        .map(|d| {
            let title = d.title.as_deref().map(str::trim).filter(|t| !t.is_empty()).unwrap_or(d.kind.label());
            (d.kind, title.to_string(), d.document_date.unwrap_or(received_date), d.text.clone())
        })
        .collect();
    let engine_docs: Vec<Doc> =
        docs.iter().enumerate().map(|(i, d)| Doc { id: i as i64 + 1, date: d.2, text: d.3.clone() }).collect();
    let codes = RequestCodes { cpt: body.cpt_codes.clone(), icd10: body.icd10_codes.clone() };
    let eval = engine::evaluate_engine_only(tree, &codes, received_date, &engine_docs);
    let service_name = catalog::service_name(&body.cpt_codes);
    let age = i16::try_from(body.age).map_err(AppError::internal)?;
    let case_id = store::insert(
        &mut *tx,
        &store::NewCaseRow {
            member_id: &body.member_id,
            age,
            sex: body.sex,
            urgency: body.urgency,
            cpt_codes: &body.cpt_codes,
            icd10_codes: &body.icd10_codes,
            service_name: &service_name,
            provider_name: provider.as_deref(),
            policy_id,
            policy_version_id: version.id,
            received_at: now,
            due_at: sla::due_at(now, body.urgency),
            recommendation: eval.recommendation,
            counts: eval.counts,
            created_by: me.user.id,
        },
    )
    .await?;
    let n = docs.len();
    store::insert_documents(
        &mut *tx,
        &vec![case_id; n],
        &(0..n as i16).collect::<Vec<_>>(),
        &docs.iter().map(|d| d.0).collect::<Vec<_>>(),
        &docs.iter().map(|d| d.1.clone()).collect::<Vec<_>>(),
        &docs.iter().map(|d| d.2).collect::<Vec<_>>(),
        &docs.iter().map(|d| d.3.clone()).collect::<Vec<_>>(),
    )
    .await?;
    audit::insert(
        &mut *tx,
        &Entry {
            at: None,
            actor_id: me.user.id,
            actor_role: me.role(),
            action: AuditAction::CaseCreated,
            case_id: Some(case_id),
            member_id: Some(body.member_id.clone()),
            policy_id: Some(policy_id),
            criterion_key: None,
            summary: format!("Created request: {service_name} ({n} {})", if n == 1 { "document" } else { "documents" }),
            before: None,
            after: Some(json!({"status": "open", "recommendation": eval.recommendation, "urgency": body.urgency})),
            note: None,
        },
    )
    .await?;
    let out = detail(&mut tx, case_id, &me, now).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}

// ------------------------------------------------------------------ 7. GET /api/cases/{caseId}

pub async fn get(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<CaseDetail>> {
    let id = path_id(&raw, "Case")?;
    let mut conn = st.pool.acquire().await?;
    Ok(Json(detail(&mut conn, id, &me, Utc::now()).await?))
}

// ------------------------------------------------------------------ 8. POST evaluate (preview)

fn check_evidence(l: &Loaded, e: &EvidenceInput, prefix: &str, fe: &mut FieldErrors) -> Option<(usize, usize, String)> {
    let Some(doc) = l.docs.iter().find(|d| d.id == e.document_id) else {
        fe.add(format!("{prefix}document_id"), "Choose a document of this case.");
        return None;
    };
    if e.start < 0 {
        fe.add(format!("{prefix}start"), "Enter an offset of 0 or more.");
        return None;
    }
    if e.end < 1 {
        fe.add(format!("{prefix}end"), "Enter an offset of 1 or more.");
        return None;
    }
    let (s, en) = (e.start as usize, e.end as usize);
    match text::check_span(&doc.body, s, en) {
        Ok((bs, be)) => Some((s, en, doc.body[bs..be].to_string())),
        Err(err) => {
            let field = if err == text::SpanError::SplitsSurrogate { "start" } else { "end" };
            fe.add(format!("{prefix}{field}"), err.message());
            None
        }
    }
}

pub async fn evaluate(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<EvaluateRequest>,
) -> AppResult<Json<CaseEvaluation>> {
    let id = path_id(&raw, "Case")?;
    let mut conn = st.pool.acquire().await?;
    let l = load(&mut conn, id).await?;
    let mut fe = FieldErrors::new();
    if body.attachments.len() > 200 {
        fe.add("attachments", "Send at most 200 attachments.");
    }
    if body.overrides.len() > 100 {
        fe.add("overrides", "Send at most 100 overrides.");
    }
    let mut evidence = Vec::new();
    for (i, a) in body.attachments.iter().enumerate() {
        if let Some((s, e, _)) = check_evidence(&l, a, &format!("attachments[{i}]."), &mut fe) {
            evidence.push(EvidenceIn {
                attachment_id: None,
                criterion_key: a.criterion_key.clone(),
                document_id: a.document_id,
                start: s,
                end: e,
                added_by: Some(me.as_ref_user()),
            });
        }
    }
    let saved = engine_overrides(&l.overrides);
    let now = Utc::now();
    let mut overrides = Vec::new();
    for (i, o) in body.overrides.iter().enumerate() {
        if o.status == Status::NotFound {
            fe.add(format!("overrides[{i}].status"), "Choose met or not met.");
            continue;
        }
        let value = saved
            .iter()
            .find(|s| s.criterion_key == o.criterion_key && s.value.status == o.status)
            .map(|s| s.value.clone())
            .unwrap_or_else(|| Override { status: o.status, reason: String::new(), by: me.as_ref_user(), at: now });
        overrides.push(OverrideIn { criterion_key: o.criterion_key.clone(), value });
    }
    fe.check()?;
    let docs = engine_docs(&l.docs);
    let codes = l.row.codes();
    let evaluation = engine::evaluate(&engine::Input {
        tree: l.tree(),
        codes: &codes,
        received: l.row.received_at.date_naive(),
        docs: &docs,
        evidence: &evidence,
        overrides: &overrides,
    });
    Ok(Json(CaseEvaluation { case_id: id, version: l.row.version, attachment_id: None, evaluation }))
}

// ------------------------------------------------------------------ 9. POST evidence

pub async fn add_evidence(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<EvidenceInput>,
) -> AppResult<(StatusCode, Json<CaseEvaluation>)> {
    let id = path_id(&raw, "Case")?;
    let mut tx = st.pool.begin().await?;
    let mut l = load_for_write(&mut tx, id).await?;
    let mut fe = FieldErrors::new();
    let number = l.number_of(&body.criterion_key);
    if number == 0 {
        fe.add("criterion_key", "Choose a criterion of this case's policy.");
    }
    let span = check_evidence(&l, &body, "", &mut fe);
    fe.check()?;
    let Some((start, end, quote)) = span else {
        return Err(AppError::field("start", "Select text in a document."));
    };
    if l.evidence.iter().any(|e| {
        e.criterion_key == body.criterion_key
            && e.document_id == body.document_id
            && e.start_u16 as usize == start
            && e.end_u16 as usize == end
    }) {
        return Err(AppError::conflict("duplicate", "Already attached", "This text is already evidence for that criterion."));
    }
    let before = status_of(&l.evaluate(), &body.criterion_key);
    let (s32, e32) = (i32::try_from(start).map_err(AppError::internal)?, i32::try_from(end).map_err(AppError::internal)?);
    let att = store::insert_evidence(&mut *tx, id, &body.criterion_key, body.document_id, s32, e32, &quote, me.user.id).await?;
    let (version, evaluation) = reevaluate_and_store(&mut tx, &mut l, me.user.id).await?;
    let after = status_of(&evaluation, &body.criterion_key);
    let mut a = entry(
        &me,
        AuditAction::EvidenceAdded,
        &l.row,
        Some(&body.criterion_key),
        format!("Evidence added to criterion {number}: \"{}\"", clip(&quote, 80)),
    );
    a.before = Some(json!({"status": before}));
    a.after = Some(json!({"status": after, "document_id": body.document_id, "start": start, "end": end, "quote": quote}));
    audit::insert(&mut *tx, &a).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(CaseEvaluation { case_id: id, version, attachment_id: Some(att), evaluation })))
}

// ------------------------------------------------------------------ 10. DELETE evidence

pub async fn remove_evidence(
    State(st): State<AppState>,
    me: CurrentUser,
    Path((raw, raw_att)): Path<(String, String)>,
) -> AppResult<Json<CaseEvaluation>> {
    let id = path_id(&raw, "Case")?;
    let att = path_id(&raw_att, "Evidence")?;
    let mut tx = st.pool.begin().await?;
    let mut l = load_for_write(&mut tx, id).await?;
    let before_eval = l.evaluate();
    let (key, quote) = store::delete_evidence(&mut *tx, id, att)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Evidence {att} does not exist on this case.")))?;
    let (version, evaluation) = reevaluate_and_store(&mut tx, &mut l, me.user.id).await?;
    let number = l.number_of(&key);
    let mut a = entry(
        &me,
        AuditAction::EvidenceRemoved,
        &l.row,
        Some(&key),
        format!("Evidence removed from criterion {number}: \"{}\"", clip(&quote, 80)),
    );
    a.before = Some(json!({"status": status_of(&before_eval, &key), "quote": quote}));
    a.after = Some(json!({"status": status_of(&evaluation, &key)}));
    audit::insert(&mut *tx, &a).await?;
    tx.commit().await?;
    Ok(Json(CaseEvaluation { case_id: id, version, attachment_id: None, evaluation }))
}

// ------------------------------------------------------------------ 11/12. overrides

pub async fn set_override(
    State(st): State<AppState>,
    me: CurrentUser,
    Path((raw, key)): Path<(String, String)>,
    ApiJson(body): ApiJson<OverrideInput>,
) -> AppResult<Json<CaseEvaluation>> {
    let id = path_id(&raw, "Case")?;
    let mut fe = FieldErrors::new();
    if body.status == Status::NotFound {
        fe.add("status", "Choose met or not met.");
    }
    let reason = body.reason.trim();
    if reason.is_empty() {
        fe.add("reason", "Add a reason.");
    } else if reason.chars().count() > 1000 || has_nul(reason) {
        fe.add("reason", "Use at most 1000 characters.");
    }
    fe.check()?;
    let mut tx = st.pool.begin().await?;
    let mut l = load_for_write(&mut tx, id).await?;
    let number = l.number_of(&key);
    if number == 0 {
        return Err(AppError::field("criterion_key", "Choose a criterion of this case's policy."));
    }
    let before_eval = l.evaluate();
    let engine_status = before_eval.criterion(&key).map_or(Status::NotFound, |c| c.engine_status);
    store::upsert_override(&mut *tx, id, &key, body.status, reason, me.user.id).await?;
    let (version, evaluation) = reevaluate_and_store(&mut tx, &mut l, me.user.id).await?;
    let mut a = entry(
        &me,
        AuditAction::OverrideSet,
        &l.row,
        Some(&key),
        format!(
            "Criterion {number} marked {} (engine result {})",
            body.status.label().to_lowercase(),
            engine_status.label()
        ),
    );
    a.before = Some(json!({"status": status_of(&before_eval, &key)}));
    a.after = Some(json!({"status": body.status}));
    a.note = Some(reason.to_string());
    audit::insert(&mut *tx, &a).await?;
    tx.commit().await?;
    Ok(Json(CaseEvaluation { case_id: id, version, attachment_id: None, evaluation }))
}

pub async fn clear_override(
    State(st): State<AppState>,
    me: CurrentUser,
    Path((raw, key)): Path<(String, String)>,
) -> AppResult<Json<CaseEvaluation>> {
    let id = path_id(&raw, "Case")?;
    let mut tx = st.pool.begin().await?;
    let mut l = load_for_write(&mut tx, id).await?;
    let (old, reason) = store::delete_override(&mut *tx, id, &key)
        .await?
        .ok_or_else(|| AppError::NotFound("This criterion has no override.".into()))?;
    let (version, evaluation) = reevaluate_and_store(&mut tx, &mut l, me.user.id).await?;
    let now_status = status_of(&evaluation, &key);
    let number = l.number_of(&key);
    let mut a = entry(
        &me,
        AuditAction::OverrideCleared,
        &l.row,
        Some(&key),
        format!("Override cleared on criterion {number} (now {})", now_status.label()),
    );
    a.before = Some(json!({"status": old, "reason": reason}));
    a.after = Some(json!({"status": now_status}));
    audit::insert(&mut *tx, &a).await?;
    tx.commit().await?;
    Ok(Json(CaseEvaluation { case_id: id, version, attachment_id: None, evaluation }))
}

// ------------------------------------------------------------------ 13. decisions

fn blank(s: &Option<String>) -> bool {
    s.as_deref().is_none_or(|v| v.trim().is_empty())
}

pub async fn decide(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<DecisionInput>,
) -> AppResult<Json<DecisionResult>> {
    let id = path_id(&raw, "Case")?;
    let action = body.action;
    let mut fe = FieldErrors::new();
    if matches!(action, DecisionAction::RouteToPhysician | DecisionAction::RequestInfo) && blank(&body.note) {
        fe.add("note", "Add a note.");
    }
    if action == DecisionAction::Deny {
        if blank(&body.rationale) {
            fe.add("rationale", "Write the rationale for the denial.");
        }
        if body.unmet_criterion_keys.is_empty() {
            fe.add("unmet_criterion_keys", "Choose at least one unmet criterion.");
        }
    }
    if body.unmet_criterion_keys.len() > 50 {
        fe.add("unmet_criterion_keys", "Choose at most 50 criteria.");
    }
    let note = body.note.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let rationale = body.rationale.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if note.is_some_and(|n| n.chars().count() > 2000 || has_nul(n)) {
        fe.add("note", "Use at most 2000 characters.");
    }
    if rationale.is_some_and(|n| n.chars().count() > 4000 || has_nul(n)) {
        fe.add("rationale", "Use at most 4000 characters.");
    }
    if body.version < 1 {
        fe.add("version", "Send the case version you reviewed.");
    }
    fe.check()?;
    decide::role_may(me.role(), action).map_err(refusal)?;

    let mut tx = st.pool.begin().await?;
    if !store::lock(&mut *tx, id).await? {
        return Err(not_found(id));
    }
    let l = load(&mut tx, id).await?;
    if i64::from(l.row.version) != body.version {
        return Err(AppError::conflict(
            "stale-version",
            "Case changed",
            "Someone else changed this case. Reload to see the latest.",
        ));
    }
    let to = decide::check(me.role(), l.row.status, action).map_err(refusal)?;
    let eval = l.evaluate();
    let unmet: Vec<String> = if action == DecisionAction::Deny { body.unmet_criterion_keys.clone() } else { Vec::new() };
    let mut fe = FieldErrors::new();
    for (i, k) in unmet.iter().enumerate() {
        match eval.criterion(k) {
            None => fe.add(format!("unmet_criterion_keys[{i}]"), "Choose a criterion of this case's policy."),
            Some(c) if c.status == Status::Met => {
                fe.add(format!("unmet_criterion_keys[{i}]"), "This criterion is met; choose an unmet one.")
            }
            Some(_) => {}
        }
    }
    fe.check()?;
    let note_out = note.map(str::to_string);
    let rationale_out = if action == DecisionAction::Deny { rationale.map(str::to_string) } else { None };
    let (decision_id, at) = store::insert_decision(
        &mut *tx,
        &store::NewDecision {
            case_id: id,
            action,
            note: note_out.as_deref(),
            rationale: rationale_out.as_deref(),
            unmet: &unmet,
            actor_id: me.user.id,
            actor_role: me.role(),
            policy_version_id: l.row.policy_version_id,
            recommendation: eval.recommendation,
        },
    )
    .await?;
    if matches!(action, DecisionAction::Approve | DecisionAction::Deny) {
        let leaves = l.tree().leaves();
        let texts: HashMap<&str, &str> = leaves.iter().map(|c| (c.key.as_str(), c.text.as_str())).collect();
        let n = eval.criteria.len();
        store::insert_decision_criteria(
            &mut *tx,
            &vec![decision_id; n],
            &eval.criteria.iter().map(|c| c.key.clone()).collect::<Vec<_>>(),
            &eval.criteria.iter().map(|c| texts.get(c.key.as_str()).copied().unwrap_or("").to_string()).collect::<Vec<_>>(),
            &eval.criteria.iter().map(|c| c.engine_status).collect::<Vec<_>>(),
            &eval.criteria.iter().map(|c| c.status).collect::<Vec<_>>(),
            &eval.criteria.iter().map(|c| c.status != c.engine_status).collect::<Vec<_>>(),
        )
        .await?;
    }
    let version =
        store::set_status(&mut *tx, id, to, action == DecisionAction::RouteToPhysician, me.user.id).await?;
    let (audit_action, summary) = match action {
        DecisionAction::Approve => (AuditAction::Approved, "Approved".to_string()),
        DecisionAction::Deny => (AuditAction::Denied, format!("Denied: {} unmet {} cited", unmet.len(), if unmet.len() == 1 { "criterion" } else { "criteria" })),
        DecisionAction::RouteToPhysician => (AuditAction::RoutedToPhysician, "Routed to physician review".to_string()),
        DecisionAction::RequestInfo => (AuditAction::InfoRequested, "Requested more information".to_string()),
    };
    let mut a = entry(&me, audit_action, &l.row, None, summary);
    a.before = Some(json!({"status": l.row.status, "recommendation": eval.recommendation}));
    a.after = Some(if unmet.is_empty() { json!({"status": to}) } else { json!({"status": to, "unmet_criterion_keys": unmet}) });
    a.note = rationale_out.clone().or_else(|| note_out.clone());
    audit::insert(&mut *tx, &a).await?;
    tx.commit().await?;
    Ok(Json(DecisionResult {
        case_id: id,
        status: to,
        version,
        decision: Decision {
            id: decision_id,
            action,
            note: note_out,
            rationale: rationale_out,
            unmet_criterion_keys: unmet,
            by: me.as_ref_user(),
            at,
        },
    }))
}

fn refusal(r: decide::Refusal) -> AppError {
    match r {
        decide::Refusal::Forbidden(m) => AppError::Forbidden(m),
        decide::Refusal::InvalidTransition(m) => AppError::conflict("invalid-transition", "Not allowed now", m),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_patterns() {
        assert!(valid_cpt("72148") && valid_cpt("E0601") && valid_cpt("0001F"));
        assert!(!valid_cpt("7214") && !valid_cpt("e0601") && !valid_cpt("72A48"));
        assert!(valid_icd10("M54.16") && valid_icd10("G47.33") && valid_icd10("M17") && valid_icd10("M17.11"));
        assert!(!valid_icd10("M5") && !valid_icd10("M54.") && !valid_icd10("M5416") && !valid_icd10("m54.1"));
        assert!(valid_member_id("M-482913") && !valid_member_id("M-48291") && !valid_member_id("X-482913"));
    }
}
