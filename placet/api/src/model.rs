//! API data shapes (request/response DTOs). Names mirror `components.schemas` in
//! `handoff/arch/openapi.yaml`; integration tests validate bodies against it. Plain data: no IO, no rules.
//! Engine outputs (`Evaluation` and friends) serialize directly from `domain::types`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

pub use crate::domain::replay::Transition;
pub use crate::domain::sla::Sla;
pub use crate::domain::types::{
    AuditAction, CaseStatus, DecisionAction, DocumentKind, Evaluation, PolicyState, Recommendation, Role, Sex,
    Status, Tree, Urgency, UserRef,
};

/// RFC 9457 problem details (every error response).
#[derive(Debug, Serialize)]
pub struct Problem {
    #[serde(rename = "type")]
    pub type_: String,
    pub title: String,
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    /// Field path -> messages (422 only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<std::collections::BTreeMap<String, Vec<String>>>,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub role: Role,
}

// ------------------------------------------------------------------ cases

#[derive(Debug, Clone, Serialize)]
pub struct Member {
    pub member_id: String,
    pub age: i16,
    pub sex: Sex,
}

#[derive(Debug, Clone, Serialize)]
pub struct PolicyRef {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct CaseSummary {
    pub id: i64,
    pub member: Member,
    pub service_name: String,
    pub cpt_codes: Vec<String>,
    pub icd10_codes: Vec<String>,
    pub urgency: Urgency,
    pub status: CaseStatus,
    pub recommendation: Recommendation,
    pub policy: PolicyRef,
    pub received_at: DateTime<Utc>,
    pub sla: Sla,
    pub assignee: Option<UserRef>,
    pub decided_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Default, Serialize)]
pub struct CaseCounts {
    pub open: i64,
    pub with_physician: i64,
    pub waiting_on_info: i64,
    pub decided: i64,
}

#[derive(Debug, Serialize)]
pub struct CaseList {
    pub as_of: DateTime<Utc>,
    pub total: i64,
    pub counts: CaseCounts,
    pub items: Vec<CaseSummary>,
}

#[derive(Debug, Deserialize)]
pub struct NewDocument {
    pub kind: DocumentKind,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub document_date: Option<NaiveDate>,
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub struct NewCase {
    pub member_id: String,
    pub age: i64,
    pub sex: Sex,
    pub urgency: Urgency,
    pub cpt_codes: Vec<String>,
    pub icd10_codes: Vec<String>,
    #[serde(default)]
    pub provider_name: Option<String>,
    #[serde(default)]
    pub policy_id: Option<i64>,
    pub documents: Vec<NewDocument>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Document {
    pub id: i64,
    pub kind: DocumentKind,
    pub title: String,
    pub document_date: NaiveDate,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct CasePolicy {
    pub id: i64,
    pub name: String,
    pub disclaimer: String,
    pub version_id: i64,
    pub version: i32,
    pub tree: Tree,
}

#[derive(Debug, Serialize)]
pub struct Decision {
    pub id: i64,
    pub action: DecisionAction,
    pub note: Option<String>,
    pub rationale: Option<String>,
    pub unmet_criterion_keys: Vec<String>,
    pub by: UserRef,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct CaseDetail {
    pub id: i64,
    pub version: i32,
    pub status: CaseStatus,
    pub as_of: DateTime<Utc>,
    pub member: Member,
    pub service_name: String,
    pub cpt_codes: Vec<String>,
    pub icd10_codes: Vec<String>,
    pub urgency: Urgency,
    pub provider_name: Option<String>,
    pub received_at: DateTime<Utc>,
    pub sla: Sla,
    pub assignee: Option<UserRef>,
    pub allowed_actions: Vec<DecisionAction>,
    pub editable: bool,
    pub policy: CasePolicy,
    pub documents: Vec<Document>,
    pub evaluation: Evaluation,
    pub decisions: Vec<Decision>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EvidenceInput {
    pub criterion_key: String,
    pub document_id: i64,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Deserialize)]
pub struct OverrideInput {
    pub status: Status,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub struct ProposedOverride {
    pub criterion_key: String,
    pub status: Status,
}

#[derive(Debug, Deserialize)]
pub struct EvaluateRequest {
    pub attachments: Vec<EvidenceInput>,
    pub overrides: Vec<ProposedOverride>,
}

#[derive(Debug, Serialize)]
pub struct CaseEvaluation {
    pub case_id: i64,
    pub version: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachment_id: Option<i64>,
    pub evaluation: Evaluation,
}

#[derive(Debug, Deserialize)]
pub struct DecisionInput {
    pub action: DecisionAction,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub rationale: Option<String>,
    #[serde(default)]
    pub unmet_criterion_keys: Vec<String>,
    pub version: i64,
}

#[derive(Debug, Serialize)]
pub struct DecisionResult {
    pub case_id: i64,
    pub status: CaseStatus,
    pub version: i32,
    pub decision: Decision,
}

// ------------------------------------------------------------------ policies

#[derive(Debug, Serialize)]
pub struct PolicySummary {
    pub id: i64,
    pub name: String,
    pub cpt_prefixes: Vec<String>,
    pub published_version: i32,
    pub has_draft: bool,
    pub open_case_count: i64,
}

#[derive(Debug, Serialize)]
pub struct PolicyVersion {
    pub id: i64,
    pub version: i32,
    pub state: PolicyState,
    pub revision: i32,
    pub tree: Tree,
    pub updated_at: DateTime<Utc>,
    pub updated_by: UserRef,
    pub published_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct PolicyDetail {
    pub id: i64,
    pub name: String,
    pub disclaimer: String,
    pub cpt_prefixes: Vec<String>,
    pub open_case_count: i64,
    pub can_edit: bool,
    pub published: PolicyVersion,
    pub draft: Option<PolicyVersion>,
}

#[derive(Debug, Deserialize)]
pub struct DraftInput {
    pub revision: i64,
    pub tree: Tree,
}

#[derive(Debug, Deserialize)]
pub struct ReplayRequest {
    pub tree: Tree,
}

#[derive(Debug, Serialize)]
pub struct Replay {
    pub policy_id: i64,
    pub evaluated: usize,
    pub changed: usize,
    pub open_cases: usize,
    pub window_days: i64,
    pub truncated: bool,
    pub transitions: Vec<Transition>,
}

#[derive(Debug, Deserialize)]
pub struct PublishInput {
    pub revision: i64,
}

#[derive(Debug, Serialize)]
pub struct PublishResult {
    pub version: PolicyVersion,
    pub moved_open_cases: i64,
}

// ------------------------------------------------------------------ insights

#[derive(Debug, Serialize)]
pub struct Rate {
    pub met: i64,
    pub total: i64,
    pub rate_bp: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct ReadyRate {
    pub ready: i64,
    pub total: i64,
    pub rate_bp: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct WeekPoint {
    pub week_start: NaiveDate,
    pub median_minutes: i64,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct Series {
    pub urgency: Urgency,
    pub points: Vec<WeekPoint>,
}

#[derive(Debug, Serialize)]
pub struct Turnaround {
    pub median_minutes: Option<i64>,
    pub p90_minutes: Option<i64>,
    pub series: Vec<Series>,
}

#[derive(Debug, Serialize)]
pub struct Outcome {
    pub action: DecisionAction,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct OverrideRate {
    pub policy_id: i64,
    pub policy_name: String,
    pub criterion_key: String,
    pub criterion_text: String,
    pub evaluated: i64,
    pub overridden: i64,
    pub rate_bp: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Insights {
    pub days: i64,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub decided_total: i64,
    pub sla: Rate,
    pub turnaround: Turnaround,
    pub ready_on_arrival: ReadyRate,
    pub outcomes: Vec<Outcome>,
    pub override_rates: Vec<OverrideRate>,
}

// ------------------------------------------------------------------ audit

#[derive(Debug, Serialize)]
pub struct AuditEntry {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub actor: UserRef,
    pub action: AuditAction,
    pub case_id: Option<i64>,
    pub member_id: Option<String>,
    pub policy_id: Option<i64>,
    pub criterion_key: Option<String>,
    pub summary: String,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AuditPage {
    pub items: Vec<AuditEntry>,
    pub next_cursor: Option<String>,
}
