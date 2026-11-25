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

// ------------------------------------------------------------------ domain DTOs (Hashmark)

/// Deserialize a field that distinguishes "absent" (None) from "null" (Some(None)).
pub fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Debug, Clone, Serialize)]
pub struct Period {
    pub period: i32,
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Match {
    pub id: i64,
    pub name: String,
    pub opponent: String,
    pub played_on: chrono::NaiveDate,
    pub kind: String,
    pub sim_variant: Option<String>,
    pub seed: Option<i64>,
    pub code_window_id: Option<i64>,
    pub duration_ms: Option<i64>,
    pub has_video: bool,
    pub instance_count: i64,
    pub periods: Vec<Period>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize)]
pub struct Limits {
    pub max_upload_bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct MatchList {
    pub items: Vec<Match>,
    pub limits: Limits,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchCreate {
    pub name: String,
    #[serde(default)]
    pub opponent: String,
    pub played_on: Option<chrono::NaiveDate>,
    pub kind: MatchKind,
    pub sim_variant: Option<SimVariant>,
    pub seed: Option<i64>,
    pub code_window_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MatchKind {
    Video,
    Sim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SimVariant {
    Match,
    Drill,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchPatch {
    pub name: Option<String>,
    pub opponent: Option<String>,
    pub played_on: Option<chrono::NaiveDate>,
    pub code_window_id: Option<i64>,
    pub duration_ms: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SimFrames {
    pub t0_ms: i64,
    pub hz: i64,
    pub frame_count: usize,
    pub entity_count: usize,
    pub positions_cm: Vec<i32>,
    pub possession: Vec<i8>,
}

#[derive(Debug, Serialize)]
pub struct TrueEventDto {
    pub id: i64,
    pub event: &'static str,
    pub t_ms: i64,
    pub side: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ExtraInstance {
    pub instance_id: i64,
    pub button_id: i64,
    pub code_name: String,
    pub t_ms: i64,
}

#[derive(Debug, Serialize)]
pub struct PracticeScore {
    pub tolerance_ms: i64,
    pub event_count: usize,
    pub instance_count: usize,
    pub matched_count: usize,
    pub precision: Option<f64>,
    pub recall: Option<f64>,
    pub mean_offset_ms: Option<i64>,
    pub missed: Vec<TrueEventDto>,
    pub extra: Vec<ExtraInstance>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ButtonKind {
    Instance,
    Toggle,
}

impl ButtonKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ButtonKind::Instance => "instance",
            ButtonKind::Toggle => "toggle",
        }
    }
}

fn default_lead_lag() -> i32 {
    5000
}

/// Button in a code window document (request and response).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ButtonDoc {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub name: String,
    pub kind: ButtonKind,
    #[serde(default)]
    pub hotkey: Option<String>,
    pub color_token: String,
    #[serde(default = "default_lead_lag")]
    pub lead_ms: i32,
    #[serde(default = "default_lead_lag")]
    pub lag_ms: i32,
    #[serde(default)]
    pub exclusive_group: Option<String>,
    #[serde(default)]
    pub sim_event: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelDoc {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub name: String,
    #[serde(default)]
    pub hotkey: Option<String>,
    pub color_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelGroupDoc {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub name: String,
    pub labels: Vec<LabelDoc>,
}

/// Unknown top-level fields (e.g. the `id` of a document sent back as loaded) are ignored.
#[derive(Debug, Clone, Deserialize)]
pub struct CodeWindowWrite {
    pub name: String,
    pub version: Option<i32>,
    pub from_template: Option<String>,
    pub buttons: Option<Vec<ButtonDoc>>,
    pub label_groups: Option<Vec<LabelGroupDoc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeWindow {
    pub id: i64,
    pub name: String,
    pub version: i32,
    pub buttons: Vec<ButtonDoc>,
    pub label_groups: Vec<LabelGroupDoc>,
}

#[derive(Debug, Serialize)]
pub struct CodeWindowSummary {
    pub id: i64,
    pub name: String,
    pub button_count: i64,
    pub match_count: i64,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstanceLabel {
    pub id: i64,
    pub name: String,
    pub group_id: i64,
    pub group_name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Instance {
    pub id: i64,
    pub match_id: i64,
    pub button_id: i64,
    pub code_name: String,
    pub color_token: String,
    pub kind: &'static str,
    pub t_ms: i64,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub labels: Vec<InstanceLabel>,
    pub notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PressRequest {
    pub button_id: i64,
    pub t_ms: Option<i64>,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub target_instance_id: Option<i64>,
    pub label_ids: Option<Vec<i64>>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstancePatch {
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub label_ids: Option<Vec<i64>>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct InstanceChange {
    pub action: &'static str,
    pub adjusted: bool,
    pub primary_id: i64,
    pub instances: Vec<Instance>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Tally {
    pub count: i64,
    pub duration_ms: i64,
}

#[derive(Debug, Serialize)]
pub struct MatrixCell {
    pub label_id: i64,
    pub count: i64,
    pub duration_ms: i64,
}

#[derive(Debug, Serialize)]
pub struct MatrixRow {
    pub button_id: i64,
    pub code_name: String,
    pub color_token: String,
    pub total: Tally,
    pub no_label: Tally,
    pub cells: Vec<MatrixCell>,
}

#[derive(Debug, Serialize)]
pub struct Matrix {
    pub label_groups: Vec<LabelGroupDoc>,
    pub rows: Vec<MatrixRow>,
    pub column_totals: Vec<MatrixCell>,
    pub grand_total: Tally,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SorterJoin {
    And,
    Or,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SorterRef {
    Code,
    Label,
    AnyLabel,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SorterCondition {
    pub join: Option<SorterJoin>,
    #[serde(default)]
    pub negate: bool,
    #[serde(rename = "ref")]
    pub ref_: SorterRef,
    pub id: Option<i64>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SorterQuery {
    #[serde(default)]
    pub conditions: Vec<SorterCondition>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub period: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct SorterResult {
    pub description: String,
    pub count: usize,
    pub total_duration_ms: i64,
    pub instances: Vec<Instance>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShapeType {
    Arrow,
    Line,
    Circle,
    Text,
    Pen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeColor {
    #[serde(rename = "white")]
    White,
    #[serde(rename = "playhead")]
    Playhead,
    #[serde(rename = "code-4")]
    Code4,
    #[serde(rename = "code-3")]
    Code3,
    #[serde(rename = "code-1")]
    Code1,
    #[serde(rename = "black")]
    Black,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    #[serde(rename = "type")]
    pub type_: ShapeType,
    pub color: ShapeColor,
    pub width: i32,
    pub points: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Telestration {
    pub at_ms: i64,
    pub show_ms: i64,
    pub shapes: Vec<Shape>,
}

#[derive(Debug, Serialize)]
pub struct PlaylistItem {
    pub id: i64,
    pub position: i32,
    pub instance_id: Option<i64>,
    pub match_id: i64,
    pub match_name: String,
    pub match_kind: String,
    pub title: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub footage_available: bool,
    pub telestration: Option<Telestration>,
}

#[derive(Debug, Serialize)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    pub items: Vec<PlaylistItem>,
}

#[derive(Debug, Serialize)]
pub struct PlaylistSummary {
    pub id: i64,
    pub name: String,
    pub clip_count: i64,
    pub total_duration_ms: i64,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaylistCreate {
    pub name: String,
    #[serde(default)]
    pub instance_ids: Vec<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaylistPatch {
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaylistItemAdd {
    pub instance_id: i64,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub title: Option<String>,
    pub telestration: Option<Telestration>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaylistItemsAdd {
    pub position: Option<i64>,
    pub items: Vec<PlaylistItemAdd>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaylistOrder {
    pub item_ids: Vec<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaylistItemPatch {
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub title: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub telestration: Option<Option<Telestration>>,
}
