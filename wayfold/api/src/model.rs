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

// ------------------------------------------------------------------ Wayfold domain DTOs

use chrono::{DateTime, NaiveDate, Utc};
use std::collections::BTreeMap;

/// `Option<Option<T>>` for PATCH fields: absent = None, null = Some(None).
pub fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Debug, Clone, Serialize)]
pub struct MapProjection {
    pub origin_lat: f64,
    pub origin_lon: f64,
    pub m_per_deg_lat: f64,
    pub m_per_deg_lon: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapDistrict {
    pub id: i64,
    pub name: String,
    pub polygon: serde_json::Value,
    pub label: [i64; 2],
}

#[derive(Debug, Clone, Serialize)]
pub struct MapRoad {
    pub id: i64,
    pub name: Option<String>,
    pub class: String,
    pub line: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapPark {
    pub id: i64,
    pub name: String,
    pub polygon: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapData {
    pub city: String,
    pub width_m: i64,
    pub height_m: i64,
    pub projection: MapProjection,
    pub coast: serde_json::Value,
    pub districts: Vec<MapDistrict>,
    pub roads: Vec<MapRoad>,
    pub parks: Vec<MapPark>,
    pub water_label: serde_json::Value,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct TimeRange {
    pub open_min: i64,
    pub close_min: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Place {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub district_id: i64,
    pub district_name: String,
    pub lat: f64,
    pub lon: f64,
    pub x_m: i64,
    pub y_m: i64,
    pub tags: Vec<String>,
    pub price_level: i64,
    pub typical_cost_cents: i64,
    pub duration_min: i64,
    pub rating_tenths: i64,
    pub hours: Vec<Vec<TimeRange>>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaceBrief {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub x_m: i64,
    pub y_m: i64,
}

#[derive(Debug, Serialize)]
pub struct PlaceList {
    pub items: Vec<Place>,
    pub total: i64,
}

/// PlaceInput (create: all required) and PlacePatch (any subset).
#[derive(Debug, Default, Deserialize)]
pub struct PlaceFields {
    pub name: Option<String>,
    pub kind: Option<String>,
    pub district_id: Option<i64>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub tags: Option<Vec<String>>,
    pub price_level: Option<i64>,
    pub typical_cost_cents: Option<i64>,
    pub duration_min: Option<i64>,
    pub rating_tenths: Option<i64>,
    pub hours: Option<Vec<Vec<TimeRange>>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Member {
    pub id: i64,
    pub name: String,
    pub color_index: i64,
    pub earliest_start_min: i64,
    pub max_walk_m: i64,
    pub interests: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemberBrief {
    pub id: i64,
    pub name: String,
    pub color_index: i64,
}

/// MemberInput / MemberPatch.
#[derive(Debug, Default, Deserialize)]
pub struct MemberFields {
    pub name: Option<String>,
    pub color_index: Option<i64>,
    pub earliest_start_min: Option<i64>,
    pub max_walk_m: Option<i64>,
    pub interests: Option<BTreeMap<String, i64>>,
}

/// TripInput / TripPatch.
#[derive(Debug, Default, Deserialize)]
pub struct TripFields {
    pub title: Option<String>,
    pub start_date: Option<String>,
    pub days: Option<i64>,
    pub daily_budget_cents: Option<i64>,
    pub pace: Option<String>,
    pub mode: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub stay_place_id: Option<Option<i64>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntentTag {
    pub tag: String,
    pub weight: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Trip {
    pub id: i64,
    pub title: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub days: i64,
    pub daily_budget_cents: i64,
    pub pace: String,
    pub mode: String,
    pub stay_place_id: Option<i64>,
    pub stay_name: Option<String>,
    pub plan_version: i64,
    pub stop_count: i64,
    pub conflict_count: Option<i64>,
    pub intent: Vec<IntentTag>,
    pub members: Vec<Member>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TripSummary {
    pub id: i64,
    pub title: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub days: i64,
    pub daily_budget_cents: i64,
    pub pace: String,
    pub mode: String,
    pub stay_place_id: Option<i64>,
    pub members: Vec<MemberBrief>,
    pub stop_count: i64,
    pub conflict_count: Option<i64>,
    pub stay_name: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct TripList {
    pub items: Vec<TripSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StopInput {
    pub place_id: i64,
    #[serde(default)]
    pub pinned_start_min: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LayoutDay {
    pub stops: Vec<StopInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Layout {
    pub days: Vec<LayoutDay>,
}

#[derive(Debug, Deserialize)]
pub struct EvaluateRequest {
    pub layout: Layout,
}

#[derive(Debug, Deserialize)]
pub struct SavePlanRequest {
    pub version: i64,
    pub layout: Layout,
}

#[derive(Debug, Default, Deserialize)]
pub struct SolveRequest {
    pub seed: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Leg {
    pub from_place_id: Option<i64>,
    pub to_place_id: Option<i64>,
    pub mode: &'static str,
    pub minutes: i64,
    pub distance_m: i64,
    pub walk_m: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StopEval {
    pub place: PlaceBrief,
    pub arrive_min: i64,
    pub start_min: i64,
    pub leave_min: i64,
    pub wait_min: i64,
    pub pinned_start_min: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DayEval {
    pub day_index: i64,
    pub date: NaiveDate,
    pub depart_min: i64,
    pub return_min: i64,
    pub spend_cents: i64,
    pub walk_m: i64,
    pub travel_min: i64,
    pub stops: Vec<StopEval>,
    pub legs: Vec<Leg>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Conflict {
    pub code: &'static str,
    pub severity: &'static str,
    pub day_index: Option<i64>,
    pub place_id: Option<i64>,
    pub member_id: Option<i64>,
    pub title: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Satisfaction {
    pub member_id: i64,
    pub score: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Totals {
    pub stops: i64,
    pub spend_cents: i64,
    pub distance_m: i64,
    pub walk_m: i64,
    pub travel_min: i64,
    pub errors: i64,
    pub warnings: i64,
    pub infos: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Evaluation {
    pub days: Vec<DayEval>,
    pub conflicts: Vec<Conflict>,
    pub satisfaction: Vec<Satisfaction>,
    pub least_happy_member_id: Option<i64>,
    pub stay: Option<PlaceBrief>,
    pub totals: Totals,
}

#[derive(Debug, Serialize)]
pub struct Plan {
    pub version: i64,
    pub saved_at: Option<DateTime<Utc>>,
    pub layout: Layout,
    pub evaluation: Evaluation,
}

#[derive(Debug, Serialize)]
pub struct Relaxed {
    pub code: &'static str,
    pub title: &'static str,
}

#[derive(Debug, Serialize)]
pub struct SolveStats {
    pub candidates: i64,
    pub iterations: i64,
}

#[derive(Debug, Serialize)]
pub struct SolveResult {
    pub layout: Layout,
    pub evaluation: Evaluation,
    pub relaxed: Vec<Relaxed>,
    pub stats: SolveStats,
}

#[derive(Debug, Serialize)]
pub struct ScoreTerm {
    pub key: &'static str,
    pub value: i64,
    pub weight: i64,
    pub points: i64,
}

#[derive(Debug, Serialize)]
pub struct MemberMatch {
    pub member_id: i64,
    pub weight: i64,
    pub value: i64,
}

#[derive(Debug, Serialize)]
pub struct Breakdown {
    pub terms: Vec<ScoreTerm>,
    pub members: Vec<MemberMatch>,
}

#[derive(Debug, Serialize)]
pub struct RankedPlace {
    pub place: Place,
    pub score: i64,
    pub distance_m: Option<i64>,
    pub breakdown: Breakdown,
}

#[derive(Debug, Serialize)]
pub struct RankResult {
    pub items: Vec<RankedPlace>,
    pub total: i64,
    pub party_has_interests: bool,
}
