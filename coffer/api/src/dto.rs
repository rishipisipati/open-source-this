//! JSON contract types. Names match `components/schemas` in handoff/arch/openapi.yaml (the contract test
//! compares their property names, flattening the YAML's allOf compositions).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::types::*;

#[derive(Debug, Serialize, ToSchema)]
pub struct Meta {
    pub version: String,
    pub public_origin: String,
    pub demo_email: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PrincipalRef {
    pub id: Uuid,
    pub kind: PrincipalKind,
    pub name: String,
    pub external: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Principal {
    pub id: Uuid,
    pub kind: PrincipalKind,
    pub name: String,
    pub external: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organization: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_names: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guest_member_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<PrincipalRef>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Session {
    pub user: Principal,
    pub is_admin: bool,
    pub viewing_as: Option<Principal>,
    pub read_only: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PrincipalList {
    pub principals: Vec<Principal>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Scan {
    pub id: Uuid,
    pub status: ScanStatus,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub added: i64,
    pub changed: i64,
    pub removed: i64,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Source {
    pub id: Uuid,
    pub name: String,
    pub kind: SourceKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    pub root_item_id: Uuid,
    pub files_indexed: i64,
    pub last_scan: Option<Scan>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SourceList {
    pub sources: Vec<Source>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ItemRef {
    pub id: Uuid,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ItemRefKind {
    pub id: Uuid,
    pub path: String,
    pub kind: ItemKind,
    pub label: Option<Label>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct NamedRef {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LabelState {
    pub effective: Option<Label>,
    pub own: Option<Label>,
    pub inherited_from: Option<ItemRef>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ItemSummary {
    pub id: Uuid,
    pub kind: ItemKind,
    pub name: String,
    pub path: String,
    pub parent_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<i64>,
    pub modified_at: DateTime<Utc>,
    pub label: LabelState,
    pub access_count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_children: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ItemPage {
    pub items: Vec<ItemSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ItemDetail {
    #[serde(flatten)]
    #[schema(inline)]
    pub summary: ItemSummary,
    pub breadcrumb: Vec<NamedRef>,
    pub my_role: Option<Role>,
    pub can: Vec<String>,
    pub read_only_reason: Option<String>,
    pub links: Vec<ShareLink>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Preview {
    pub item_id: Uuid,
    pub kind: String,
    pub text: Option<String>,
    pub truncated: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UploadResult {
    pub items: Vec<ItemSummary>,
}

/// Multipart body: repeat the `files` (or `files[]`) part, one per file.
#[derive(Debug, ToSchema)]
#[allow(dead_code)]
pub struct UploadRequest {
    #[schema(value_type = Vec<String>, format = Binary)]
    pub files: Vec<Vec<u8>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct NameRequest {
    pub name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TrashRequest {
    pub item_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetLabelRequest {
    pub label: Option<Label>,
    #[serde(default)]
    pub if_policy_version: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SetLabelResult {
    pub policy_version: i64,
    pub item: ItemSummary,
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Block {
    pub reason: BlockReason,
    pub label: Option<Label>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BlockCount {
    pub reason: BlockReason,
    pub label: Option<Label>,
    pub count: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccessEntry {
    pub principal: PrincipalRef,
    pub role: Option<Role>,
    pub source: String,
    pub why: String,
    pub granted_on: Option<ItemRef>,
    pub grant_id: Option<Uuid>,
    pub blocked: Option<Block>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccessList {
    pub item_id: Uuid,
    pub entries: Vec<AccessEntry>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ShareLink {
    pub id: Uuid,
    pub access: LinkAccess,
    pub token_prefix: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub status: String,
    pub blocked_by: Option<Block>,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateLinkRequest {
    pub access: LinkAccess,
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateGrantRequest {
    pub principal_id: Uuid,
    pub item_id: Uuid,
    pub role: Role,
    #[serde(default)]
    pub if_policy_version: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Grant {
    pub id: Uuid,
    pub principal: PrincipalRef,
    pub item: ItemRef,
    pub role: Role,
    pub policy_version: i64,
}

#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct LabelCounts {
    pub public: i64,
    pub internal: i64,
    pub confidential: i64,
    pub restricted: i64,
}

impl LabelCounts {
    pub fn from_array(a: [u64; 5]) -> Self {
        LabelCounts { public: a[0] as i64, internal: a[1] as i64, confidential: a[2] as i64, restricted: a[3] as i64 }
    }
}

#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct LabelTotals {
    pub total: i64,
    pub by_label: LabelCounts,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReachTotals {
    pub total_files: i64,
    pub reached_files: i64,
    pub reach_pct: i64,
    pub reached_by_label: LabelCounts,
    pub blocked_files: i64,
    pub blocked: Vec<BlockCount>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReachTile {
    pub folder_id: Uuid,
    pub kind: String,
    pub name: String,
    pub path: String,
    pub label: Option<Label>,
    pub has_children: bool,
    pub file_count: i64,
    pub reached_files: i64,
    pub reach_pct: i64,
    pub blocked_files: i64,
    pub blocked: Vec<BlockCount>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Exposure {
    pub item: ItemRefKind,
    pub label: Label,
    pub file_count: i64,
    pub path_kind: String,
    pub detail: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReachSummary {
    pub principal: PrincipalRef,
    pub folder: Option<ItemRef>,
    pub breadcrumb: Vec<NamedRef>,
    pub totals: ReachTotals,
    pub tiles: Vec<ReachTile>,
    pub exposures_count: i64,
    pub exposures: Vec<Exposure>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TraceStep {
    pub kind: String,
    pub title: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<Label>,
    pub blocked: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Decision {
    pub reached: bool,
    pub role: Option<Role>,
    pub blocked: Option<Block>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TraceCounts {
    pub reached_files: i64,
    pub total_files: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TraceFile {
    pub id: Uuid,
    pub name: String,
    pub reached: bool,
    pub role: Option<Role>,
    pub blocked: Option<Block>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Trace {
    pub principal: PrincipalRef,
    pub item: ItemRefKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counts: Option<TraceCounts>,
    pub steps: Vec<TraceStep>,
    pub result: Decision,
    pub files: Vec<TraceFile>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Change {
    GrantAdd { principal_id: Uuid, item_id: Uuid, role: Role },
    GrantRemove { grant_id: Uuid },
    ItemLabel { item_id: Uuid, label: Option<Label> },
    LabelRule {
        label: Label,
        #[serde(default)]
        external_access: Option<Effect>,
        #[serde(default)]
        agent_access: Option<Effect>,
        #[serde(default)]
        share_links: Option<Effect>,
    },
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct PreviewMap {
    pub principal_id: Uuid,
    pub folder_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PreviewRequest {
    pub changes: Vec<Change>,
    #[serde(default)]
    pub map: Option<PreviewMap>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PreviewBlocked {
    pub reason: BlockReason,
    pub label: Option<Label>,
    pub count: i64,
    pub detail: String,
    pub sample_paths: Vec<String>,
}

#[derive(Debug, Default, Serialize, ToSchema)]
pub struct PrincipalsAffected {
    pub total: i64,
    pub users: i64,
    pub guests: i64,
    pub groups: i64,
    pub agents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PerChange {
    pub index: i64,
    pub files_gained: i64,
    pub files_lost: i64,
    pub principals_affected: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TileDelta {
    pub folder_id: Uuid,
    pub reached_before: i64,
    pub reached_after: i64,
    pub reach_pct_after: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReachPreview {
    pub policy_version: i64,
    pub files_gained: LabelTotals,
    pub files_lost: LabelTotals,
    pub already_reachable: i64,
    pub blocked: Vec<PreviewBlocked>,
    pub principals_affected: PrincipalsAffected,
    pub per_change: Vec<PerChange>,
    pub links_newly_blocked: i64,
    pub links_newly_unblocked: i64,
    pub sample_gained: Vec<String>,
    pub sample_lost: Vec<String>,
    pub tile_deltas: Vec<TileDelta>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct RulePatch {
    pub label: Label,
    #[serde(default)]
    pub external_access: Option<Effect>,
    #[serde(default)]
    pub agent_access: Option<Effect>,
    #[serde(default)]
    pub share_links: Option<Effect>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LabelRule {
    pub label: Label,
    pub external_access: Effect,
    pub agent_access: Effect,
    pub share_links: Effect,
    pub file_count: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LabelRules {
    pub policy_version: i64,
    pub rules: Vec<LabelRule>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateLabelRulesRequest {
    #[serde(default)]
    pub if_policy_version: Option<i64>,
    pub rules: Vec<RulePatch>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SnippetPart {
    pub text: String,
    #[serde(rename = "match")]
    pub is_match: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SearchHit {
    pub id: Uuid,
    pub kind: ItemKind,
    pub name: String,
    pub path: String,
    pub label: Option<Label>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<f32>,
    pub snippet: String,
    pub snippet_parts: Vec<SnippetPart>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SearchResponse {
    pub query: String,
    pub files: Vec<SearchHit>,
    pub folders: Vec<SearchHit>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Agent {
    pub id: Uuid,
    pub name: String,
    pub owner: PrincipalRef,
    pub scope: Vec<ItemRef>,
    pub token_prefix: String,
    pub queries_7d: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentList {
    pub agents: Vec<Agent>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateAgentRequest {
    pub name: String,
    pub owner_id: Uuid,
    pub scope_folder_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentCreated {
    pub agent: Agent,
    pub token: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AgentSearchRequest {
    pub query: String,
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct WithheldCounts {
    pub label_blocks_agents: i64,
    pub outside_agent_scope: i64,
    pub owner_lacks_access: i64,
    pub total: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSearchResponse {
    pub receipt_id: Uuid,
    pub receipt_display_id: String,
    pub query: String,
    pub results: Vec<SearchHit>,
    pub returned: i64,
    pub withheld: WithheldCounts,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Receipt {
    pub id: Uuid,
    pub display_id: String,
    pub agent: PrincipalRef,
    pub query: String,
    pub via: ReceiptVia,
    pub returned: i64,
    pub withheld: WithheldCounts,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReceiptDetail {
    #[serde(flatten)]
    #[schema(inline)]
    pub receipt: Receipt,
    pub invoked_by: Option<PrincipalRef>,
    pub policy_version: i64,
    pub returned_items: Vec<ItemRefKind>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReceiptPage {
    pub receipts: Vec<Receipt>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuditEvent {
    pub id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub actor: Option<PrincipalRef>,
    pub action: String,
    pub severity: String,
    pub target_kind: String,
    pub target_id: Option<Uuid>,
    pub target_display: String,
    pub summary: String,
    pub detail: serde_json::Value,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuditPage {
    pub events: Vec<AuditEvent>,
    pub next_cursor: Option<String>,
    pub total: i64,
    pub total_is_lower_bound: bool,
}
