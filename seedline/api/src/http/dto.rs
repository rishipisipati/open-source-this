//! Wire types (serde + utoipa). Property names follow handoff/arch/openapi.yaml exactly.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::app::decide::DecisionKind;
use crate::domain::rules::{Rule, RuleAction, RuleTrace, Snapshot, Verdict};
use crate::domain::stage::Stage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Nano,
    Micro,
    Mid,
    Macro,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Nano => "nano",
            Self::Micro => "micro",
            Self::Mid => "mid",
            Self::Macro => "macro",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RequestStatus {
    Pending,
    Approved,
    Rejected,
    Shipped,
}

impl RequestStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Shipped => "shipped",
        }
    }
}

// ---- auth ------------------------------------------------------------------------------------

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub display_name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Me {
    pub user: User,
    pub shop_name: String,
    pub sim_day: i32,
    pub pending_requests: i32,
}

// ---- sim -------------------------------------------------------------------------------------

#[derive(Debug, Deserialize, ToSchema)]
pub struct SimAdvanceRequest {
    pub days: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SimAdvanceResult {
    pub sim_day: i32,
    pub new_requests: i32,
    pub auto_approved: i32,
    pub auto_rejected: i32,
    pub samples_shipped: i32,
    pub new_videos: i32,
    pub new_orders: i32,
    pub invites_sent: i32,
}

// ---- shared refs -----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CreatorRef {
    pub id: i64,
    pub handle: String,
    pub display_name: String,
    pub tier: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ProductRef {
    pub id: i64,
    pub sku: String,
    pub name: String,
    pub category: String,
}

// ---- overview --------------------------------------------------------------------------------

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OverviewQuery {
    /// 30 or 90 (chart range only)
    pub days: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Kpi {
    pub value: Option<i64>,
    pub previous: Option<i64>,
    pub delta_bps: Option<i32>,
    pub sparkline: Vec<Option<i64>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Kpis {
    pub gmv_30d_cents: Kpi,
    pub sample_spend_30d_cents: Kpi,
    pub roi_bps: Kpi,
    pub posted_rate_bps: Kpi,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FunnelStage {
    pub stage: Stage,
    pub count: i32,
    pub conversion_bps: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GmvDay {
    pub date: NaiveDate,
    pub gmv_cents: i64,
    pub sample_spend_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CreatorRoiRow {
    pub creator: CreatorRef,
    pub cost_cents: i64,
    pub attributed_gmv_cents: i64,
    pub roi_bps: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Overview {
    pub sim_day: i32,
    pub pending_requests: i32,
    pub kpis: Kpis,
    pub funnel: Vec<FunnelStage>,
    pub gmv_by_day: Vec<GmvDay>,
    pub top_creators: Vec<CreatorRoiRow>,
    pub bottom_creators: Vec<CreatorRoiRow>,
}

// ---- requests --------------------------------------------------------------------------------

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RequestListQuery {
    pub status: Option<RequestStatus>,
    pub tier: Option<Tier>,
    pub category: Option<String>,
    pub verdict: Option<RuleAction>,
    pub q: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DecidedBy {
    pub kind: String,
    pub user_display_name: Option<String>,
    pub rule_set_version: Option<i32>,
    pub decided_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SampleRequest)]
pub struct SampleRequestDto {
    pub id: i64,
    pub requested_at: DateTime<Utc>,
    pub status: String,
    pub creator: CreatorRef,
    pub product: ProductRef,
    pub snapshot: Snapshot,
    pub cogs_cents: i64,
    pub shipping_cents: i64,
    pub verdict: Verdict,
    pub decided_by: Option<DecidedBy>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestPage {
    pub items: Vec<SampleRequestDto>,
    pub next_cursor: Option<String>,
    pub total: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Explanation {
    pub request_id: i64,
    pub rule_set_version: Option<i32>,
    pub action: RuleAction,
    pub matched_rule_id: Option<String>,
    pub evaluated_at: DateTime<Utc>,
    pub rules: Vec<RuleTrace>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DecisionRequest {
    pub decision: DecisionKind,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BulkDecisionRequest {
    pub ids: Vec<i64>,
    pub decision: DecisionKind,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BulkItem {
    pub id: i64,
    pub ok: bool,
    pub status: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BulkDecisionResult {
    pub succeeded: i32,
    pub failed: i32,
    pub results: Vec<BulkItem>,
}

// ---- rules -----------------------------------------------------------------------------------

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = RuleSet)]
pub struct RuleSetDto {
    pub version: i32,
    pub status: String,
    pub revision: i32,
    pub base_version: Option<i32>,
    pub fallthrough: String,
    pub rules: Vec<Rule>,
    pub note: Option<String>,
    pub author: String,
    pub updated_at: DateTime<Utc>,
    pub published_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RulesResponse {
    pub live: Option<RuleSetDto>,
    pub draft: Option<RuleSetDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RuleDraftInput {
    pub revision: Option<i32>,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PublishRequest {
    pub revision: i32,
    pub note: String,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum FlipFilterDto {
    #[default]
    All,
    WouldSell,
    Wasted,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReplayRequest {
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub flip_filter: FlipFilterDto,
    pub flip_offset: Option<i32>,
    pub flip_limit: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReplayTotals {
    pub approved: i32,
    pub sample_spend_cents: i64,
    pub attributed_gmv_cents: i64,
    pub estimated_gmv_cents: i64,
    pub roi_bps: Option<i32>,
    pub posted_rate_bps: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RuleMatch {
    pub rule_id: String,
    pub matched: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WeekRoi {
    pub week_start: NaiveDate,
    pub before_roi_bps: Option<i32>,
    pub after_roi_bps: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FlipOutcome {
    pub basis: String,
    pub sold_gmv_cents: i64,
    pub posted_videos: i32,
    pub wasted_cost_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Flip {
    pub request_id: i64,
    pub requested_at: DateTime<Utc>,
    pub creator: CreatorRef,
    pub product: ProductRef,
    pub from: String,
    pub to: String,
    pub outcome: FlipOutcome,
    pub trace: Verdict,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FlipPage {
    pub total: i32,
    pub offset: i32,
    pub limit: i32,
    pub items: Vec<Flip>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReplayResult {
    pub window_days: i32,
    pub request_count: i32,
    pub baseline_version: Option<i32>,
    pub elapsed_ms: i32,
    pub before: ReplayTotals,
    pub after: ReplayTotals,
    pub rule_matches: Vec<RuleMatch>,
    pub fallthrough_matched: i32,
    pub weekly: Vec<WeekRoi>,
    pub flips: FlipPage,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RuleVersionSummary {
    pub version: i32,
    pub status: String,
    pub note: Option<String>,
    pub author: String,
    pub published_at: DateTime<Utc>,
    pub rule_count: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct VersionList {
    pub items: Vec<RuleVersionSummary>,
}

// ---- creators --------------------------------------------------------------------------------

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CreatorListQuery {
    #[serde(default)]
    pub tier: Vec<Tier>,
    #[serde(default)]
    pub stage: Vec<Stage>,
    #[serde(default)]
    pub category: Vec<String>,
    pub roi_min_bps: Option<i32>,
    pub roi_max_bps: Option<i32>,
    pub q: Option<String>,
    pub sort: Option<CreatorSort>,
    pub order: Option<SortOrder>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CreatorSort {
    Handle,
    Tier,
    Stage,
    Followers,
    PostingRateBps,
    #[serde(rename = "gmv_30d_cents")]
    Gmv30dCents,
    CostCents,
    RoiBps,
    LastActivityAt,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CreatorRow {
    pub id: i64,
    pub handle: String,
    pub display_name: String,
    pub tier: String,
    pub stage: String,
    pub followers: i64,
    pub posting_rate_bps: Option<i32>,
    pub gmv_30d_cents: i64,
    pub cost_cents: i64,
    pub attributed_gmv_cents: i64,
    pub roi_bps: Option<i32>,
    pub last_activity_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CreatorPage {
    pub items: Vec<CreatorRow>,
    pub page: i32,
    pub page_size: i32,
    pub total: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoiBreakdown {
    pub sample_cogs_cents: i64,
    pub shipping_cents: i64,
    pub commission_cents: i64,
    pub payback_days: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineEvent {
    pub stage: String,
    pub at: DateTime<Utc>,
    pub actor: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CreatorRequest {
    pub id: i64,
    pub product_name: String,
    pub requested_at: DateTime<Utc>,
    pub status: String,
    pub attributed_gmv_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CreatorVideo {
    pub id: i64,
    pub product_name: String,
    pub posted_at: DateTime<Utc>,
    pub views: i64,
    pub orders: i32,
    pub gmv_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CreatorDetail {
    #[serde(flatten)]
    pub row: CreatorRow,
    pub avg_views: i64,
    pub categories: Vec<String>,
    pub open_samples: i32,
    pub tags: Vec<String>,
    pub notes: String,
    pub roi: RoiBreakdown,
    pub timeline: Vec<TimelineEvent>,
    pub requests: Vec<CreatorRequest>,
    pub videos: Vec<CreatorVideo>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreatorPatch {
    pub notes: Option<String>,
    pub tags: Option<Vec<String>>,
    pub stage: Option<Stage>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Order)]
pub struct OrderDto {
    pub id: i64,
    pub ordered_at: DateTime<Utc>,
    pub video_id: i64,
    pub product_name: String,
    pub qty: i32,
    pub gmv_cents: i64,
    pub commission_cents: i64,
    pub attributed: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OrderPage {
    pub items: Vec<OrderDto>,
    pub next_cursor: Option<String>,
}

// ---- products --------------------------------------------------------------------------------

#[derive(Debug, Serialize, ToSchema)]
pub struct Product {
    pub id: i64,
    pub sku: String,
    pub name: String,
    pub category: String,
    pub price_cents: i64,
    pub cogs_cents: i64,
    pub shipping_cents: i64,
    pub commission_bps: i32,
    pub sample_stock: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductList {
    pub items: Vec<Product>,
}

// ---- campaigns -------------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AudienceFilter {
    #[serde(default)]
    pub tiers: Vec<Tier>,
    #[serde(default)]
    pub stages: Vec<Stage>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub roi_min_bps: Option<i32>,
    #[serde(default)]
    pub roi_max_bps: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CampaignInput {
    pub name: String,
    pub product_id: i64,
    pub audience: AudienceFilter,
    pub template: String,
    pub daily_cap: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OutboxCounts {
    pub queued: i32,
    pub sent: i32,
    pub accepted: i32,
    pub declined: i32,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Campaign)]
pub struct CampaignDto {
    #[serde(flatten)]
    pub input: CampaignInput,
    pub id: i64,
    pub status: String,
    pub counts: OutboxCounts,
    pub sending_today: i32,
    pub created_at: DateTime<Utc>,
    pub launched_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CampaignList {
    pub items: Vec<CampaignDto>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AudienceCount {
    pub count: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TemplatePreviewRequest {
    pub template: String,
    pub product_id: i64,
    pub audience: AudienceFilter,
    pub sample_index: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TemplatePreview {
    pub rendered: String,
    pub creator: Option<CreatorRef>,
    pub sample_index: i32,
    pub audience_count: i32,
    pub unknown_variables: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OutboxState {
    Queued,
    Sent,
    Accepted,
    Declined,
}

impl OutboxState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Sent => "sent",
            Self::Accepted => "accepted",
            Self::Declined => "declined",
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OutboxQuery {
    pub state: Option<OutboxState>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OutboxMessage {
    pub id: i64,
    pub creator: CreatorRef,
    pub state: String,
    pub queued_at: DateTime<Utc>,
    pub sent_at: Option<DateTime<Utc>>,
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OutboxPage {
    pub items: Vec<OutboxMessage>,
    pub next_cursor: Option<String>,
}
