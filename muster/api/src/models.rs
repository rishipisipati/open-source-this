//! Wire types (serde + utoipa) and text-backed enums shared by every module.

use serde::{Deserialize, Serialize};
use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgTypeInfo, PgValueRef};
use sqlx::{Decode, Encode, Postgres, Type};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

/// Defines a snake_case string enum that maps to a Postgres `text` column (text + CHECK in SQL).
macro_rules! str_enum {
    ($(#[$m:meta])* $name:ident { $($var:ident => $s:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
        pub enum $name { $( #[serde(rename = $s)] $var ),+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$var),+];
            pub fn as_str(self) -> &'static str { match self { $($name::$var => $s),+ } }
            pub fn parse(s: &str) -> Option<Self> { match s { $($s => Some($name::$var),)+ _ => None } }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self.as_str()) }
        }

        impl Type<Postgres> for $name {
            fn type_info() -> PgTypeInfo { <&str as Type<Postgres>>::type_info() }
            fn compatible(ty: &PgTypeInfo) -> bool { <&str as Type<Postgres>>::compatible(ty) }
        }

        impl<'r> Decode<'r, Postgres> for $name {
            fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
                let s = <&str as Decode<Postgres>>::decode(value)?;
                Self::parse(s).ok_or_else(|| format!("unexpected {} value {s:?}", stringify!($name)).into())
            }
        }

        impl Encode<'_, Postgres> for $name {
            fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
                <&str as Encode<Postgres>>::encode_by_ref(&self.as_str(), buf)
            }
        }
    };
}

str_enum!(Os { Windows => "windows", Macos => "macos", Linux => "linux" });
str_enum!(Role { Workstation => "workstation", Server => "server" });
str_enum!(
    /// offline = no check-in for 3 intervals; degraded = online with an open warning or critical alert.
    DeviceStatus { Online => "online", Degraded => "degraded", Offline => "offline" }
);
str_enum!(Severity { Critical => "critical", Warning => "warning", Info => "info" });
str_enum!(AlertState { Open => "open", Acknowledged => "acknowledged", Resolved => "resolved" });
str_enum!(Metric { Cpu => "cpu", Mem => "mem", DiskFree => "disk_free" });
str_enum!(Comparator { Gt => "gt", Lt => "lt" });
str_enum!(Ring { Canary => "canary", Early => "early", Broad => "broad" });
str_enum!(RunStatus { Queued => "queued", Running => "running", Succeeded => "succeeded", Failed => "failed" });
str_enum!(RolloutState {
    Draft => "draft", Running => "running", Paused => "paused", Halted => "halted",
    Completed => "completed", Cancelled => "cancelled"
});
str_enum!(RingState { Waiting => "waiting", Running => "running", Completed => "completed", Halted => "halted" });
str_enum!(Language { Powershell => "powershell", Bash => "bash" });
str_enum!(PatchSeverity { Critical => "critical", Important => "important", Moderate => "moderate", Low => "low" });
str_enum!(PatchStatus { Available => "available", InRollout => "in_rollout", Deployed => "deployed" });
str_enum!(Scope { All => "all", Client => "client", Tag => "tag" });
str_enum!(ResolvedBy { Auto => "auto", User => "user" });
str_enum!(AlertEventKind { Opened => "opened", Acknowledged => "acknowledged", Reopened => "reopened", Resolved => "resolved" });
str_enum!(JobKind { Script => "script", Patch => "patch" });
str_enum!(JobStatus { Running => "running", Succeeded => "succeeded", Failed => "failed" });

impl Severity {
    /// Sort rank: critical first.
    pub fn rank(self) -> i32 {
        match self {
            Severity::Critical => 0,
            Severity::Warning => 1,
            Severity::Info => 2,
        }
    }
    pub fn from_rank(rank: i32) -> Option<Self> {
        match rank {
            0 => Some(Severity::Critical),
            1 => Some(Severity::Warning),
            2 => Some(Severity::Info),
            _ => None,
        }
    }
}

impl Ring {
    pub fn label(self) -> &'static str {
        match self {
            Ring::Canary => "Canary",
            Ring::Early => "Early",
            Ring::Broad => "Broad",
        }
    }
    pub fn next(self) -> Option<Ring> {
        match self {
            Ring::Canary => Some(Ring::Early),
            Ring::Early => Some(Ring::Broad),
            Ring::Broad => None,
        }
    }
    pub fn share_pct(self) -> i32 {
        match self {
            Ring::Canary => 5,
            Ring::Early => 25,
            Ring::Broad => 70,
        }
    }
}

// ------------------------------------------------------------------ auth

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Me {
    pub user: User,
    #[serde(with = "time::serde::rfc3339")]
    pub session_expires_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

// ------------------------------------------------------------------ fleet

#[derive(Debug, Clone, Default, Serialize, ToSchema, PartialEq)]
pub struct OpenAlertCounts {
    pub critical: i64,
    pub warning: i64,
    pub info: i64,
    pub total: i64,
}

#[derive(Debug, Clone, Default, Serialize, ToSchema, PartialEq)]
pub struct FleetSummary {
    pub total: i64,
    pub online: i64,
    pub degraded: i64,
    pub offline: i64,
    /// Counts of alerts in state open or acknowledged.
    pub open_alerts: OpenAlertCounts,
}

/// The fields that change at runtime; sent in fleet.delta.
#[derive(Debug, Clone, Serialize, ToSchema, PartialEq)]
pub struct DeviceLive {
    pub id: Uuid,
    pub status: DeviceStatus,
    pub cpu: f32,
    pub mem: f32,
    pub disk_free: f32,
    /// 0..4 band from the worst of cpu, mem, disk used; 4 if any open critical alert.
    pub health: u8,
    pub open_alert_count: i64,
    pub worst_severity: Option<Severity>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_seen: Option<OffsetDateTime>,
}

/// A device as shown in the grid, lists and pickers.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DeviceTile {
    #[serde(flatten)]
    pub live: DeviceLive,
    pub hostname: String,
    pub client_id: Uuid,
    pub os: Os,
    pub role: Role,
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FleetSnapshot {
    pub seq: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub generated_at: OffsetDateTime,
    pub sample_interval_seconds: u64,
    pub summary: FleetSummary,
    pub tags: Vec<String>,
    pub devices: Vec<DeviceTile>,
}

#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct ClientTally {
    pub online: i64,
    pub degraded: i64,
    pub offline: i64,
    pub critical_alerts: i64,
    pub open_alerts: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Client {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub device_count: i64,
    pub worst_health: u8,
    pub tally: ClientTally,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ItemList<T: ToSchema> {
    pub items: Vec<T>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Page<T: ToSchema> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
    pub total: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeviceRunResult {
    pub run_id: Uuid,
    pub script_name: String,
    pub status: RunStatus,
    pub exit_code: Option<i32>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PatchRef {
    pub id: Uuid,
    pub kb: String,
    pub title: String,
    pub severity: PatchSeverity,
    #[serde(with = "time::serde::rfc3339")]
    pub released_at: OffsetDateTime,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeviceDetail {
    #[serde(flatten)]
    pub tile: DeviceTile,
    pub client_name: String,
    pub agent_version: String,
    pub uptime_seconds: i64,
    pub open_alerts: Vec<AlertSummary>,
    pub recent_runs: Vec<DeviceRunResult>,
    pub pending_patches: Vec<PatchRef>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SamplePoint {
    #[serde(with = "time::serde::rfc3339")]
    pub ts: OffsetDateTime,
    pub cpu: f32,
    pub mem: f32,
    pub disk_free: f32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ThresholdLine {
    pub monitor_id: Uuid,
    pub metric: Metric,
    pub comparator: Comparator,
    pub threshold: f32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SampleSeries {
    pub device_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub since: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub until: OffsetDateTime,
    pub bucket_seconds: i64,
    pub points: Vec<SamplePoint>,
    pub thresholds: Vec<ThresholdLine>,
}

// ------------------------------------------------------------------ alerts

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AlertSummary {
    pub id: Uuid,
    pub device_id: Uuid,
    pub hostname: String,
    pub client_id: Uuid,
    pub client_name: String,
    pub monitor_id: Uuid,
    pub monitor_name: String,
    pub metric: Metric,
    pub severity: Severity,
    pub state: AlertState,
    #[serde(with = "time::serde::rfc3339")]
    pub opened_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub acknowledged_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub resolved_at: Option<OffsetDateTime>,
    pub resolved_by: Option<ResolvedBy>,
    pub last_value: f32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AlertRule {
    pub metric: Metric,
    pub comparator: Comparator,
    pub threshold: f32,
    pub breach_count: i32,
    pub clear_count: i32,
    pub text: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Hysteresis {
    pub breach_count: i32,
    pub clear_count: i32,
    pub consecutive_healthy: i32,
    pub text: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EvidencePoint {
    #[serde(with = "time::serde::rfc3339")]
    pub ts: OffsetDateTime,
    pub value: f32,
    pub breached: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimelineEntry {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub kind: AlertEventKind,
    /// User display name, or "auto".
    pub actor: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AlertDetail {
    #[serde(flatten)]
    pub summary: AlertSummary,
    pub rule: AlertRule,
    pub hysteresis: Hysteresis,
    pub evidence: Vec<EvidencePoint>,
    pub timeline: Vec<TimelineEntry>,
}

// ------------------------------------------------------------------ automation

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct MonitorInput {
    pub name: String,
    pub metric: Metric,
    pub comparator: Comparator,
    pub threshold: f32,
    pub breach_count: i32,
    pub clear_count: i32,
    pub severity: Severity,
    pub scope: Scope,
    pub scope_client_id: Option<Uuid>,
    pub scope_tag: Option<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Monitor {
    pub id: Uuid,
    pub name: String,
    pub metric: Metric,
    pub comparator: Comparator,
    pub threshold: f32,
    pub breach_count: i32,
    pub clear_count: i32,
    pub severity: Severity,
    pub scope: Scope,
    pub scope_client_id: Option<Uuid>,
    pub scope_tag: Option<String>,
    pub enabled: bool,
    pub rule_text: String,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonitorList {
    pub items: Vec<Monitor>,
    /// Agent check-in interval; one sample per check-in.
    pub sample_interval_seconds: u64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ScriptInput {
    pub name: String,
    pub language: Language,
    pub description: String,
    pub body: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Script {
    pub id: Uuid,
    pub name: String,
    pub language: Language,
    pub description: String,
    pub body: String,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RunCreate {
    pub script_id: Uuid,
    pub device_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Default, Serialize, ToSchema, PartialEq)]
pub struct RunStatusCounts {
    pub queued: i64,
    pub running: i64,
    pub succeeded: i64,
    pub failed: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunSummary {
    pub id: Uuid,
    pub script_id: Uuid,
    pub script_name: String,
    pub created_by: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub target_count: i64,
    pub status_counts: RunStatusCounts,
    /// True when no result is queued or running.
    pub finished: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunResultRow {
    pub device_id: Uuid,
    pub hostname: String,
    pub status: RunStatus,
    pub exit_code: Option<i32>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
    pub duration_ms: Option<i64>,
    /// Last 500 bytes of stderr for failed results.
    pub stderr_tail: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunDetail {
    #[serde(flatten)]
    pub summary: RunSummary,
    pub language: Language,
    pub results: Vec<RunResultRow>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunOutput {
    pub run_id: Uuid,
    pub device_id: Uuid,
    pub hostname: String,
    pub status: RunStatus,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

// ------------------------------------------------------------------ patches

#[derive(Debug, Serialize, ToSchema)]
pub struct Patch {
    pub id: Uuid,
    pub kb: String,
    pub title: String,
    pub severity: PatchSeverity,
    #[serde(with = "time::serde::rfc3339")]
    pub released_at: OffsetDateTime,
    pub os: Os,
    pub devices_needing: i64,
    pub status: PatchStatus,
    pub latest_rollout_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, ToSchema, PartialEq)]
pub struct RingProgress {
    pub ring: Ring,
    pub share_pct: i32,
    pub device_count: i64,
    pub installed: i64,
    pub failed: i64,
    pub pending: i64,
    pub failure_threshold_pct: f32,
    pub state: RingState,
}

#[derive(Debug, Clone, Serialize, ToSchema, PartialEq)]
pub struct Rollout {
    pub id: Uuid,
    pub patch_id: Uuid,
    pub patch_kb: String,
    pub patch_title: String,
    pub state: RolloutState,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub completed_at: Option<OffsetDateTime>,
    pub halt_count: i32,
    pub current_ring: Option<Ring>,
    pub halt_reason: Option<String>,
    /// Always canary, early, broad in order.
    pub rings: Vec<RingProgress>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FailedDevice {
    pub device_id: Uuid,
    pub hostname: String,
    pub ring: Ring,
    pub error: String,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RolloutDetail {
    #[serde(flatten)]
    pub rollout: Rollout,
    pub failed_devices: Vec<FailedDevice>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RolloutCreate {
    pub patch_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RingThreshold {
    pub ring: Ring,
    pub failure_threshold_pct: f32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RolloutThresholds {
    pub rings: Vec<RingThreshold>,
}

// ------------------------------------------------------------------ agent

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct CheckinMetrics {
    pub cpu: f32,
    pub mem: f32,
    pub disk_free: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct CheckinResult {
    pub job_id: Uuid,
    pub status: JobStatus,
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub stdout: String,
    #[serde(default)]
    pub stderr: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct CheckinRequest {
    pub agent_version: String,
    pub uptime_seconds: i64,
    pub metrics: CheckinMetrics,
    pub pending_patches: Vec<String>,
    pub results: Vec<CheckinResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Job {
    pub job_id: Uuid,
    pub kind: JobKind,
    pub patch_kb: Option<String>,
    pub language: Option<Language>,
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CheckinResponse {
    #[serde(with = "time::serde::rfc3339")]
    pub server_time: OffsetDateTime,
    pub next_checkin_seconds: u64,
    pub jobs: Vec<Job>,
}
