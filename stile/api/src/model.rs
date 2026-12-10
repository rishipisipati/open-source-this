//! API data shapes (request/response DTOs). Names mirror `components.schemas` in
//! `handoff/arch/openapi.yaml`; integration tests validate bodies against it. Plain data: no IO, no rules.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::bkt;
use crate::domain::check::SolutionSet;
use crate::domain::rational::Rational;
use crate::domain::skills::SkillCode;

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
    /// student | teacher
    pub role: String,
}

#[derive(Debug, Serialize)]
pub struct Meta {
    pub demo: bool,
    pub version: String,
}

// ------------------------------------------------------------------ math values

#[derive(Debug, Clone, Serialize)]
pub struct RationalDto {
    pub num: i64,
    pub den: i64,
    pub display: String,
}

impl From<Rational> for RationalDto {
    fn from(r: Rational) -> Self {
        RationalDto { num: r.num(), den: r.den(), display: r.display() }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct EquationDto {
    pub text: String,
    pub display: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SolutionSetDto {
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<RationalDto>,
    pub display: String,
}

impl From<SolutionSet> for SolutionSetDto {
    fn from(s: SolutionSet) -> Self {
        let (kind, value) = match s {
            SolutionSet::One(v) => ("one", Some(v.into())),
            SolutionSet::All => ("all", None),
            SolutionSet::None => ("none", None),
        };
        SolutionSetDto { kind, value, display: s.display() }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ExplainDto {
    pub before: SolutionSetDto,
    pub after: SolutionSetDto,
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub struct ParseRequest {
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct ParseErrorDto {
    pub message: String,
    pub position: usize,
}

#[derive(Debug, Serialize)]
pub struct ParseResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ParseErrorDto>,
}

// ------------------------------------------------------------------ skills and mastery

#[derive(Debug, Clone, Serialize)]
pub struct SkillRef {
    pub id: i64,
    pub code: &'static str,
    pub name: &'static str,
}

impl From<SkillCode> for SkillRef {
    fn from(s: SkillCode) -> Self {
        SkillRef { id: s.id(), code: s.code(), name: s.name() }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BktParams {
    pub p_l0: f64,
    pub p_t: f64,
    pub p_g: f64,
    pub p_s: f64,
}

impl From<bkt::Params> for BktParams {
    fn from(p: bkt::Params) -> Self {
        BktParams { p_l0: p.p_l0, p_t: p.p_t, p_g: p.p_g, p_s: p.p_s }
    }
}
impl From<BktParams> for bkt::Params {
    fn from(p: BktParams) -> Self {
        bkt::Params { p_l0: p.p_l0, p_t: p.p_t, p_g: p.p_g, p_s: p.p_s }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SkillDetail {
    pub id: i64,
    pub code: &'static str,
    pub name: &'static str,
    pub params: BktParams,
    pub defaults: BktParams,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkillMastery {
    pub skill: SkillRef,
    pub p_l: f64,
    pub n_obs: i32,
    pub mastered: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MasteryChange {
    pub skill: SkillRef,
    pub before: f64,
    pub after: f64,
    pub mastered: bool,
}

#[derive(Debug, Serialize)]
pub struct TraceObservation {
    pub n: i64,
    pub at: DateTime<Utc>,
    pub source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_id: Option<i64>,
    pub line: String,
    pub correct: bool,
    pub prior: f64,
    pub posterior: f64,
    pub arithmetic: String,
}

#[derive(Debug, Serialize)]
pub struct SkillTrace {
    pub skill: SkillRef,
    pub student: StudentRef,
    pub params: BktParams,
    pub p_l: f64,
    pub mastered: bool,
    pub threshold: f64,
    pub total: i64,
    pub observations: Vec<TraceObservation>,
}

#[derive(Debug, Serialize)]
pub struct Recompute {
    pub students: i64,
    pub observations: i64,
    pub duration_ms: i64,
}

#[derive(Debug, Serialize)]
pub struct ParamsUpdateResult {
    pub skill: SkillDetail,
    pub recompute: Recompute,
}

// ------------------------------------------------------------------ workspaces and solver

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceRef {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub position: i32,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceSummary {
    #[serde(flatten)]
    pub workspace: WorkspaceRef,
    pub status: &'static str,
    pub skills: Vec<SkillMastery>,
}

#[derive(Debug, Serialize)]
pub struct CurrentProblemRef {
    pub problem_id: i64,
    pub workspace_id: i64,
    pub workspace_name: String,
    pub equation: EquationDto,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceList {
    pub current: Option<CurrentProblemRef>,
    pub workspaces: Vec<WorkspaceSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StepView {
    pub id: i64,
    pub line_no: i32,
    pub input: String,
    pub display: String,
    pub verdict: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill: Option<SkillRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explain: Option<Value>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Hint {
    pub level: i32,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct ProblemState {
    pub id: i64,
    pub workspace_id: i64,
    pub equation: EquationDto,
    pub lines: Vec<StepView>,
    pub hints: Vec<Hint>,
    pub next_line_no: i32,
    pub solved: bool,
    pub selection_reason: String,
    pub next_reason: Option<String>,
    pub started_at: DateTime<Utc>,
    pub solved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceDetail {
    pub workspace: WorkspaceRef,
    pub status: &'static str,
    pub skills: Vec<SkillMastery>,
    pub problem: Option<ProblemState>,
}

#[derive(Debug, Deserialize)]
pub struct StepSubmit {
    pub line_no: i64,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct StepResult {
    pub step: StepView,
    pub mastery: Vec<MasteryChange>,
    pub solved: bool,
    pub next_line_no: i32,
    pub next_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct HintRequest {
    pub level: i64,
}

#[derive(Debug, Serialize)]
pub struct HintResult {
    pub level: i32,
    pub of: i32,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<EquationDto>,
    pub counted: bool,
    pub mastery: Vec<MasteryChange>,
}

// ------------------------------------------------------------------ classes

#[derive(Debug, Clone, Serialize)]
pub struct StudentRef {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClassSummary {
    pub id: i64,
    pub name: String,
    pub student_count: i64,
}

#[derive(Debug, Serialize)]
pub struct LiveCard {
    pub student: StudentRef,
    pub simulated: bool,
    pub workspace: WorkspaceRef,
    pub problem_id: i64,
    pub equation: EquationDto,
    pub solved: bool,
    pub steps: i32,
    pub errors: i32,
    pub flag: &'static str,
    pub idle_seconds: i64,
    pub last_event_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct LiveCounts {
    pub all: i64,
    pub struggling: i64,
    pub idle: i64,
}

#[derive(Debug, Serialize)]
pub struct ClassLive {
    pub class: ClassSummary,
    pub generated_at: DateTime<Utc>,
    pub active_window_seconds: i64,
    pub idle_after_seconds: i64,
    pub counts: LiveCounts,
    pub cards: Vec<LiveCard>,
}

#[derive(Debug, Serialize)]
pub struct StepLogEntry {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub problem_id: i64,
    pub kind: String,
    pub line_no: i32,
    pub display: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explain_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint_level: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct StudentStepLog {
    pub student: StudentRef,
    pub items: Vec<StepLogEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MasteryCell {
    pub skill_id: i64,
    pub p_l: Option<f64>,
    pub mastered: bool,
}

#[derive(Debug, Serialize)]
pub struct MasteryRow {
    pub student: StudentRef,
    pub simulated: bool,
    pub cells: Vec<MasteryCell>,
}

#[derive(Debug, Serialize)]
pub struct ClassMastery {
    pub class: ClassSummary,
    pub threshold: f64,
    pub skills: Vec<SkillDetail>,
    pub students: Vec<MasteryRow>,
    pub class_average: Vec<MasteryCell>,
}

#[derive(Debug, Serialize)]
pub struct SimulatorStatus {
    pub class_id: i64,
    pub running: bool,
    pub seed: i64,
    pub ticks: i64,
    pub tick_ms: i64,
    pub simulated_students: i64,
    pub started_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct SimulatorUpdate {
    pub running: bool,
}

// ------------------------------------------------------------------ templates

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateParam {
    pub name: String,
    pub min: i64,
    pub max: i64,
    pub nonzero: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntRange {
    pub min: i64,
    pub max: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TemplateInput {
    pub workspace_id: i64,
    pub pattern: String,
    pub params: Vec<TemplateParam>,
    pub derived: String,
    pub solution: IntRange,
}

#[derive(Debug, Serialize)]
pub struct Template {
    pub id: i64,
    pub workspace_id: i64,
    pub pattern: String,
    pub params: Vec<TemplateParam>,
    pub derived: String,
    pub solution: IntRange,
    pub skills: Vec<SkillRef>,
    pub problem_count: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct TemplateWorkspace {
    #[serde(flatten)]
    pub workspace: WorkspaceRef,
    pub templates: Vec<Template>,
}

#[derive(Debug, Serialize)]
pub struct TemplateList {
    pub workspaces: Vec<TemplateWorkspace>,
}

#[derive(Debug, Deserialize)]
pub struct PreviewRequest {
    #[serde(flatten)]
    pub input: TemplateInput,
    pub seed: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct PreviewError {
    pub field: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct IdealStepDto {
    pub display: String,
    pub step_kind: &'static str,
    pub skill: SkillRef,
}

#[derive(Debug, Serialize)]
pub struct PreviewInstance {
    pub equation: EquationDto,
    pub solution: RationalDto,
    pub path: Vec<IdealStepDto>,
}

#[derive(Debug, Serialize)]
pub struct PreviewResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<PreviewError>,
    pub instances: Vec<PreviewInstance>,
    pub skills: Vec<SkillRef>,
}
