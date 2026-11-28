//! API data shapes (request/response DTOs). Names mirror `components.schemas` in
//! `handoff/arch/openapi.yaml`; integration tests validate bodies against it. Plain data: no IO, no rules.

use chrono::{DateTime, Utc};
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

// ------------------------------------------------------------------ banks

#[derive(Debug, Clone, Serialize)]
pub struct TopicCount {
    pub topic: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Bank {
    pub id: i64,
    pub name: String,
    pub item_count: i64,
    pub topics: Vec<TopicCount>,
    pub calibrated_count: i64,
    pub calibrated_pct: i64,
    pub response_count: i64,
    pub ride_count: i64,
    pub rating: Option<i32>,
    pub rating_pm: Option<i32>,
    pub best_rating: Option<i32>,
    pub best_score: Option<i32>,
    pub last_ride_at: Option<DateTime<Utc>>,
    pub last_calibrated_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct BankList {
    pub items: Vec<Bank>,
    pub last_ride: Option<Ride>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub id: i64,
    pub seq: i32,
    pub topic: Option<String>,
    pub stem: String,
    pub difficulty: f64,
    pub difficulty_label: &'static str,
    pub prior_difficulty: f64,
    pub calibrated: bool,
    pub responses: i32,
    pub p_correct: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct ItemPage {
    pub items: Vec<Item>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Debug, Serialize)]
pub struct Recalibration {
    pub items_moved: i64,
    pub largest_shift: f64,
    pub mean_abs_shift: f64,
    pub calibrated_count: i64,
    pub responses_used: i64,
    pub iterations: i64,
    pub calibrated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct ImportRow {
    pub row: usize,
    pub stem: String,
    pub options: [String; 4],
    pub correct: &'static str,
    pub topic: Option<String>,
    pub difficulty: f64,
    pub explanation: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RowError {
    pub row: usize,
    pub field: &'static str,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct ImportValidation {
    pub format: &'static str,
    pub ok: bool,
    pub total_rows: usize,
    pub valid_rows: usize,
    pub error_rows: usize,
    pub topics: Vec<TopicCount>,
    pub preview: Vec<ImportRow>,
    pub errors: Vec<RowError>,
    pub errors_more: usize,
}

#[derive(Debug, Serialize)]
pub struct BankProgress {
    pub bank_id: i64,
    pub bank_name: String,
    pub current_rating: Option<i32>,
    pub current_rating_pm: Option<i32>,
    pub best_score: Option<i32>,
    pub ride_count: i64,
    pub rides: Vec<Ride>,
}

// ------------------------------------------------------------------ rides

#[derive(Debug, Deserialize)]
pub struct StartRideRequest {
    pub bank_id: i64,
    pub pips: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Presentation {
    pub id: i64,
    pub seq: i32,
    pub stem: String,
    pub options: Vec<String>,
    pub topic: Option<String>,
    pub difficulty_label: &'static str,
    pub speed_limit_kmh: i32,
    pub gate_distance_m: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Ride {
    pub id: i64,
    pub bank_id: i64,
    pub bank_name: String,
    pub status: String,
    pub end_reason: Option<String>,
    pub pips: i32,
    pub health: i32,
    pub score: i32,
    pub streak: i32,
    pub best_streak: i32,
    pub gates: i32,
    pub correct_count: i32,
    pub accuracy: Option<f64>,
    pub theta: f64,
    pub se: f64,
    pub rating: i32,
    pub rating_pm: i32,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct RideStarted {
    pub ride: Ride,
    pub presentation: Presentation,
}

#[derive(Debug, Deserialize)]
pub struct AnswerRequest {
    pub presentation_id: i64,
    pub lane: i64,
    pub commit: String,
    pub response_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub presentation_id: i64,
    pub seq: i32,
    pub lane: i32,
    pub commit: String,
    pub correct: bool,
    pub correct_lane: i32,
    pub points: i32,
    pub early_bonus: i32,
    pub explanation: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AnswerResult {
    pub replayed: bool,
    pub outcome: Outcome,
    pub ride: Ride,
    pub next: Option<Presentation>,
}

#[derive(Debug, Serialize)]
pub struct GateResult {
    #[serde(flatten)]
    pub outcome: Outcome,
    pub stem: String,
    pub options: Vec<String>,
    pub topic: Option<String>,
    pub response_ms: i32,
}

#[derive(Debug, Serialize)]
pub struct ThetaPoint {
    pub n: i32,
    pub rating: i32,
    pub lo: i32,
    pub hi: i32,
    pub correct: bool,
}

#[derive(Debug, Serialize)]
pub struct TopicStat {
    pub topic: Option<String>,
    pub n: i64,
    pub correct: i64,
    pub accuracy: f64,
}

#[derive(Debug, Serialize)]
pub struct RideSummary {
    pub ride: Ride,
    pub trace: Vec<ThetaPoint>,
    pub topics: Vec<TopicStat>,
    pub gates: Vec<GateResult>,
}
