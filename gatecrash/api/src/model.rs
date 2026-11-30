//! API data shapes (request/response DTOs). Names mirror `components.schemas` in
//! `handoff/arch/openapi.yaml`; integration tests validate bodies against it. Plain data: no IO, no rules.

use chrono::{DateTime, NaiveDate, Utc};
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
    pub fluency: FluencyCounts,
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
    pub fluency: &'static str,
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
    pub mode: Option<String>,
    pub seed: Option<i64>,
    pub new_course: Option<bool>,
    pub tz: Option<String>,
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
    pub timeout_ms: i32,
    pub curve: f64,
    pub rematch: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CourseRef {
    pub seed: i32,
    pub size: i32,
    pub par_ms: i32,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Ride {
    pub id: i64,
    pub bank_id: i64,
    pub bank_name: String,
    pub status: String,
    pub end_reason: Option<String>,
    pub pips: Option<i32>,
    pub health: Option<i32>,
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
    pub mode: String,
    pub course: Option<CourseRef>,
    pub target_count: i32,
    pub cleared_count: i32,
    pub cleared_at: Option<DateTime<Utc>>,
    pub official_ms: i32,
    pub penalty_ms: i32,
    pub split_ms: Vec<i32>,
    pub titles: Vec<String>,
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
    pub paused_ms: Option<i64>,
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
    pub gate_ms: i32,
    pub penalty_ms: i32,
    pub rematch: bool,
    pub rematch_in: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Split {
    pub index: i32,
    pub cleared: i32,
    pub elapsed_ms: i32,
    pub split_ms: i32,
    pub pb_delta_ms: Option<i32>,
    pub best: bool,
}

/// Live-only effects of an answer (all false/null on a replay).
#[derive(Debug, Default, Serialize)]
pub struct GateEvents {
    pub pip_restored: bool,
    pub finish_line: bool,
    pub split: Option<Split>,
    pub fluency: Option<&'static str>,
    pub freeze_earned: bool,
}

#[derive(Debug, Serialize)]
pub struct AnswerResult {
    pub replayed: bool,
    pub outcome: Outcome,
    pub events: GateEvents,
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
    pub run: RunSummary,
}

// ------------------------------------------------------------------ v2: fluency, records, garage

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct FluencyCounts {
    pub new: i64,
    pub learned: i64,
    pub fluent: i64,
    pub locked: i64,
}

/// Medal thresholds (ms) or, in Trophies, course counts per medal.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct MedalTimes {
    pub diamond: i64,
    pub gold: i64,
    pub silver: i64,
    pub bronze: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MedalTarget {
    pub medal: Option<&'static str>,
    pub target_ms: i32,
    pub gap_ms: i32,
}

#[derive(Debug, Serialize)]
pub struct RunSummary {
    pub medal: Option<&'static str>,
    pub attempt: Option<i64>,
    pub is_pb: bool,
    pub pb_before_ms: Option<i32>,
    pub pb_delta_ms: Option<i32>,
    pub splits: Vec<Split>,
    pub sum_of_best_ms: Option<i32>,
    pub next_medal: Option<MedalTarget>,
    pub newly_fluent: i64,
    pub fluency: FluencyCounts,
    pub titles: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CourseRecord {
    pub attempts: i64,
    pub pb_ms: i32,
    pub pb_ride_id: i64,
    pub pb_at: DateTime<Utc>,
    pub medal: Option<&'static str>,
    pub sum_of_best_ms: i32,
    pub best_split_ms: Vec<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunPoint {
    pub ride_id: i64,
    pub attempt: i64,
    pub official_ms: i32,
    pub medal: Option<&'static str>,
    pub ended_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Course {
    #[serde(flatten)]
    pub course: CourseRef,
    pub medal_ms: MedalTimes,
    pub record: Option<CourseRecord>,
    pub next_medal: Option<MedalTarget>,
    pub runs: Vec<RunPoint>,
}

#[derive(Debug, Serialize)]
pub struct CourseList {
    pub bank_id: i64,
    pub items: Vec<Course>,
}

#[derive(Debug, Serialize)]
pub struct GhostGate {
    pub seq: i32,
    pub t_ms: i32,
    pub correct: bool,
}

#[derive(Debug, Serialize)]
pub struct GhostPb {
    pub ride_id: i64,
    pub official_ms: i32,
    pub split_ms: Vec<i32>,
    pub gates: Vec<GhostGate>,
}

#[derive(Debug, Serialize)]
pub struct Ghost {
    pub bank_id: i64,
    pub seed: i32,
    pub pb: Option<GhostPb>,
}

#[derive(Debug, Serialize)]
pub struct StreakView {
    pub current_days: i32,
    pub best_days: i32,
    pub freezes: i16,
    pub today_done: bool,
    pub at_risk: bool,
    pub local_date: NaiveDate,
    pub tz: String,
}

#[derive(Debug, Serialize)]
pub struct Nudge {
    pub text: String,
    pub bank_id: Option<i64>,
    pub mode: Option<&'static str>,
    pub seed: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct Garage {
    pub streak: StreakView,
    pub nudge: Option<Nudge>,
}

#[derive(Debug, Serialize)]
pub struct TitleCount {
    pub title: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct TrophyBank {
    pub bank_id: i64,
    pub bank_name: String,
    pub item_count: i64,
    pub fluency: FluencyCounts,
    pub courses: Vec<Course>,
}

#[derive(Debug, Serialize)]
pub struct Trophies {
    pub medals: MedalTimes,
    pub titles: Vec<TitleCount>,
    pub banks: Vec<TrophyBank>,
}
