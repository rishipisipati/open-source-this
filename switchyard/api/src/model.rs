//! API data shapes (request/response DTOs). Names mirror `components.schemas` in
//! `handoff/arch/openapi.yaml`; integration tests validate bodies against it. Plain data: no IO, no rules.

use serde::{Deserialize, Serialize};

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
}

// ------------------------------------------------------------------ domain DTOs (openapi.yaml)

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::domain::graph::{Graph, Port, Validation};
use crate::domain::guardrails::Reason;
use crate::domain::rules::{Predicate, RuleGroup};

#[derive(Debug, Serialize)]
pub struct JourneyListItem {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub live_version: Option<i32>,
    pub has_unpublished_changes: bool,
    pub updated_at: DateTime<Utc>,
    pub entered_7d: i64,
    pub converted_7d: i64,
    pub entered_daily: Vec<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionSummary {
    pub version: i32,
    pub published_at: DateTime<Utc>,
    pub published_by: String,
    pub node_count: i64,
    pub active_enrollments: i64,
}

#[derive(Debug, Serialize)]
pub struct Journey {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub live_version: Option<i32>,
    pub has_unpublished_changes: bool,
    pub updated_at: DateTime<Utc>,
    pub revision: i32,
    pub active_enrollments: i64,
    pub graph: Graph,
    pub validation: Validation,
    pub versions: Vec<VersionSummary>,
}

#[derive(Debug, Serialize)]
pub struct JourneyVersion {
    #[serde(flatten)]
    pub summary: VersionSummary,
    pub graph: Graph,
}

#[derive(Debug, Serialize)]
pub struct PublishResult {
    pub journey_id: i64,
    pub status: String,
    pub version: VersionSummary,
    pub previous_version_active: i64,
}

#[derive(Debug, Deserialize)]
pub struct JourneyCreate {
    pub name: String,
    pub graph: Option<Graph>,
}

#[derive(Debug, Deserialize)]
pub struct JourneyUpdate {
    pub name: String,
    pub graph: Graph,
    pub revision: i64,
}

#[derive(Debug, Deserialize)]
pub struct RevisionRequest {
    pub revision: i64,
}

#[derive(Debug, Deserialize)]
pub struct StatusRequest {
    pub status: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SimSource {
    Real,
    Simulator { profiles: i64, seed: i64 },
}

#[derive(Debug, Deserialize)]
pub struct SimulateRequest {
    pub graph: Graph,
    pub source: SimSource,
    #[serde(default)]
    pub trace_profile_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SimMeta {
    pub window_from: DateTime<Utc>,
    pub window_to: DateTime<Utc>,
    pub events_replayed: i64,
    pub profiles_total: i64,
    pub profiles_replayed: i64,
    pub elapsed_ms: i64,
}

#[derive(Debug, Serialize, Default)]
pub struct SimTotals {
    pub entered: i64,
    pub converted: i64,
    pub sent: i64,
    pub suppressed: i64,
    pub deferred: i64,
}

#[derive(Debug, Serialize)]
pub struct SimNode {
    pub node_id: String,
    pub entered: i64,
    pub sent: i64,
    pub suppressed: i64,
    pub deferred: i64,
    pub in_progress: i64,
}

#[derive(Debug, Serialize)]
pub struct SimEdge {
    pub from: String,
    pub port: Port,
    pub to: String,
    pub count: i64,
    pub share: f64,
}

#[derive(Debug, Serialize)]
pub struct ReasonCount {
    pub reason: Reason,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct HoldoutArmDto {
    pub profiles: i64,
    pub converted: i64,
    pub rate: f64,
}

#[derive(Debug, Serialize)]
pub struct HoldoutDto {
    pub node_id: String,
    pub treat: HoldoutArmDto,
    pub held: HoldoutArmDto,
    pub uplift: Option<crate::domain::stats::Uplift>,
}

#[derive(Debug, Serialize)]
pub struct TraceCandidate {
    pub profile_id: i64,
    pub name: String,
    pub end_node_id: String,
}

#[derive(Debug, Serialize)]
pub struct TraceStepDto {
    pub at: DateTime<Utc>,
    pub node_id: String,
    pub node_type: String,
    pub node_title: String,
    pub outcome: String,
    pub port: Option<Port>,
    pub text: String,
    pub predicates: Vec<Predicate>,
    pub reason: Option<Reason>,
    pub caused_by_outbox_id: Option<i64>,
    pub deferred_until: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct Trace {
    pub source: &'static str,
    pub profile_id: i64,
    pub profile_name: String,
    pub journey_id: i64,
    pub version: Option<i32>,
    pub steps: Vec<TraceStepDto>,
}

#[derive(Debug, Serialize)]
pub struct SimulationResult {
    pub ran: bool,
    pub validation: Validation,
    pub meta: SimMeta,
    pub totals: SimTotals,
    pub nodes: Vec<SimNode>,
    pub edges: Vec<SimEdge>,
    pub suppression_reasons: Vec<ReasonCount>,
    pub holdouts: Vec<HoldoutDto>,
    pub trace_candidates: Vec<TraceCandidate>,
    pub trace: Option<Trace>,
}

#[derive(Debug, Deserialize)]
pub struct SegmentInput {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub rules: RuleGroup,
}

#[derive(Debug, Serialize)]
pub struct Segment {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub rules: Value,
    pub profile_count: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct SegmentPreviewRequest {
    pub rules: RuleGroup,
}

#[derive(Debug, Serialize)]
pub struct SegmentPreview {
    pub count: i64,
    pub total_profiles: i64,
    pub sample: Vec<ProfileSummary>,
}

#[derive(Debug, Deserialize)]
pub struct TemplateInput {
    pub name: String,
    pub channel: String,
    pub subject: Option<String>,
    pub body: String,
}

#[derive(Debug, Serialize)]
pub struct Template {
    pub id: i64,
    pub name: String,
    pub channel: String,
    pub subject: Option<String>,
    pub body: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct TemplatePreviewRequest {
    pub channel: String,
    pub subject: Option<String>,
    pub body: String,
    pub profile_id: i64,
}

#[derive(Debug, Serialize)]
pub struct PreviewError {
    pub field: &'static str,
    pub line: i64,
    pub column: i64,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct TemplatePreview {
    pub ok: bool,
    pub subject: Option<String>,
    pub body: Option<String>,
    pub errors: Vec<PreviewError>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FrequencyCap {
    pub enabled: bool,
    pub max_messages: i64,
    pub window_hours: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct QuietHours {
    pub enabled: bool,
    pub start: String,
    pub end: String,
    pub channels: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct GuardrailsInput {
    pub frequency_cap: FrequencyCap,
    pub quiet_hours: QuietHours,
    pub default_timezone: String,
}

#[derive(Debug, Serialize)]
pub struct Guardrails {
    pub frequency_cap: FrequencyCap,
    pub quiet_hours: QuietHours,
    pub default_timezone: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfileSummary {
    pub id: i64,
    pub external_id: String,
    pub name: String,
    pub email: Option<String>,
    pub plan: Option<String>,
    pub country: Option<String>,
    pub timezone: String,
    pub signed_up_at: Option<DateTime<Utc>>,
    pub sessions_7d: i64,
}

#[derive(Debug, Serialize)]
pub struct ProfilePage {
    pub items: Vec<ProfileSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Serialize)]
pub struct ProfileFull {
    #[serde(flatten)]
    pub summary: ProfileSummary,
    pub phone: Option<String>,
    pub attributes: Value,
    pub created_at: DateTime<Utc>,
    pub last_event_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct EventDto {
    pub id: i64,
    pub name: String,
    pub ts: DateTime<Utc>,
    pub props: Value,
}

#[derive(Debug, Serialize)]
pub struct Membership {
    pub enrollment_id: i64,
    pub journey_id: i64,
    pub journey_name: String,
    pub version: i32,
    pub status: String,
    pub current_node_id: String,
    pub current_node_title: String,
    pub holdout_arm: Option<String>,
    pub entered_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub converted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct OutboxItem {
    pub id: i64,
    pub journey_id: i64,
    pub journey_name: String,
    pub node_id: String,
    pub template_id: Option<i64>,
    pub template_name: String,
    pub channel: String,
    pub status: String,
    pub reason: Option<String>,
    pub reason_text: Option<String>,
    pub created_at: DateTime<Utc>,
    pub sent_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct ProfileDetail {
    pub profile: ProfileFull,
    pub recent_events: Vec<EventDto>,
    pub memberships: Vec<Membership>,
    pub outbox: Vec<OutboxItem>,
}

#[derive(Debug, Deserialize)]
pub struct EventIn {
    pub profile: String,
    pub name: String,
    #[serde(default)]
    pub ts: Option<DateTime<Utc>>,
    #[serde(default)]
    pub props: Option<Value>,
    #[serde(default)]
    pub traits: Option<Value>,
    #[serde(default)]
    pub client_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct EventBatch {
    pub events: Vec<EventIn>,
}

#[derive(Debug, Serialize)]
pub struct IngestResult {
    pub accepted: i64,
    pub duplicates: i64,
    pub profiles_created: i64,
}

#[derive(Debug, Serialize)]
pub struct AttributeInfo {
    pub key: String,
    #[serde(rename = "type")]
    pub type_: String,
}

#[derive(Debug, Serialize)]
pub struct Catalog {
    pub events: Vec<String>,
    pub attributes: Vec<AttributeInfo>,
}
