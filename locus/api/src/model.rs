//! API data shapes (request/response DTOs). Names mirror `components.schemas` in
//! `handoff/arch/openapi.yaml`; integration tests validate bodies against it. Plain data: no IO, no rules.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};

use crate::domain::profile::AssessmentProfile;
use crate::domain::state::{Expression, GraphState, Viewport};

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
    /// 409 stale-revision only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_revision: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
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

// ---------------------------------------------------------------- graphs

#[derive(Debug, Clone, Serialize)]
pub struct GraphSummary {
    pub id: i64,
    pub title: String,
    pub revision: i64,
    pub share_slug: Option<String>,
    pub sample: bool,
    pub expression_count: i64,
    pub updated_at: DateTime<Utc>,
    pub thumbnail_url: String,
}

#[derive(Debug, Serialize)]
pub struct GraphList {
    pub items: Vec<GraphSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Graph {
    pub id: i64,
    pub title: String,
    pub revision: i64,
    pub share_slug: Option<String>,
    pub share_profile: AssessmentProfile,
    pub sample: bool,
    pub state: GraphState,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub thumbnail_url: String,
}

pub fn thumbnail_url(id: i64, revision: i64) -> String {
    format!("/api/graphs/{id}/thumbnail.svg?v={revision}")
}

#[derive(Debug, Deserialize)]
pub struct GraphCreate {
    pub title: Option<String>,
    pub state: Option<GraphState>,
    pub sample: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct GraphUpdate {
    pub base_revision: i64,
    pub title: Option<String>,
    pub state: Option<GraphState>,
}

#[derive(Debug, Serialize)]
pub struct GraphSaved {
    pub revision: i64,
    pub title: String,
    pub updated_at: DateTime<Utc>,
    pub checkpoint: Option<VersionSummary>,
}

// ---------------------------------------------------------------- versions

#[derive(Debug, Clone, Serialize)]
pub struct VersionSummary {
    pub seq: i32,
    pub label: Option<String>,
    pub kind: String,
    pub created_at: DateTime<Utc>,
    pub expression_count: i64,
}

#[derive(Debug, Serialize)]
pub struct Version {
    #[serde(flatten)]
    pub summary: VersionSummary,
    pub state: GraphState,
}

#[derive(Debug, Deserialize)]
pub struct SnapshotCreate {
    pub base_revision: i64,
    pub label: Option<String>,
}

/// `Some(None)` = explicit null, `None` = missing.
fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}

#[derive(Debug, Deserialize)]
pub struct VersionRename {
    #[serde(default, deserialize_with = "present")]
    pub label: Option<Option<String>>,
}

#[derive(Debug, Deserialize)]
pub struct RestoreRequest {
    pub base_revision: i64,
}

#[derive(Debug, Serialize)]
pub struct RestoreResult {
    pub graph: Graph,
    pub backup: Option<VersionSummary>,
}

// ---------------------------------------------------------------- sharing / examples / engine

#[derive(Debug, Deserialize)]
pub struct ShareUpdate {
    pub public: bool,
    /// Omitted = unchanged.
    pub profile: Option<AssessmentProfile>,
}

#[derive(Debug, Serialize)]
pub struct ShareState {
    pub share_slug: Option<String>,
    pub profile: AssessmentProfile,
}

#[derive(Debug, Serialize)]
pub struct PublicGraph {
    pub slug: String,
    pub title: String,
    pub state: GraphState,
    pub updated_at: DateTime<Utc>,
    pub profile: AssessmentProfile,
}

#[derive(Debug, Serialize)]
pub struct ExampleDto {
    pub key: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub sample: bool,
    pub state: GraphState,
    pub thumbnail_url: String,
}

#[derive(Debug, Deserialize)]
pub struct EvaluateRequest {
    pub expressions: Vec<Expression>,
    pub viewport: Viewport,
    pub width_px: i64,
    pub height_px: i64,
    #[serde(default)]
    pub degrees: bool,
}
