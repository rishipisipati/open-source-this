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

// ------------------------------------------------------------------ domain DTOs

use chrono::{DateTime, Utc};

use crate::config::EngineMode;

#[derive(Debug, Serialize)]
pub struct Health {
    pub status: &'static str,
    pub db: &'static str,
    pub mode: EngineMode,
    pub version: &'static str,
    pub uptime_ms: u64,
}

#[derive(Debug, Serialize)]
pub struct Persona {
    pub id: i64,
    pub name: String,
    pub tagline: String,
    pub greeting: String,
    pub system_prompt: String,
    pub model: String,
    pub temperature: f64,
    pub expressiveness: f64,
    pub voice_id: i64,
    pub voice_name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct Items<T> {
    pub items: Vec<T>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonaCreate {
    pub name: String,
    pub system_prompt: String,
    pub model: String,
    pub voice_id: i64,
    pub tagline: Option<String>,
    pub greeting: Option<String>,
    pub temperature: Option<f64>,
    pub expressiveness: Option<f64>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PersonaPatch {
    pub name: Option<String>,
    pub system_prompt: Option<String>,
    pub model: Option<String>,
    pub voice_id: Option<i64>,
    pub tagline: Option<String>,
    pub greeting: Option<String>,
    pub temperature: Option<f64>,
    pub expressiveness: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct VoiceParams {
    pub exaggeration: f64,
    pub cfg_weight: f64,
}

#[derive(Debug, Serialize)]
pub struct Voice {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub params: VoiceParams,
    pub conditioned_by: Option<String>,
    pub clip_duration_ms: Option<i32>,
    pub is_fallback: bool,
    pub persona_count: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceRename {
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct OllamaModel {
    pub name: String,
    pub size_bytes: i64,
    pub modified_at: String,
}

#[derive(Debug, Serialize)]
pub struct OllamaStatus {
    pub url: String,
    pub reachable: bool,
    pub version: Option<String>,
    pub models: Vec<OllamaModel>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EngineComponent {
    pub ready: bool,
    pub model: Option<String>,
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watermark: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct VoiceEngineStatus {
    pub url: String,
    pub reachable: bool,
    pub stt: EngineComponent,
    pub tts: EngineComponent,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EngineStatus {
    pub mode: EngineMode,
    pub ollama: OllamaStatus,
    pub voice_engine: VoiceEngineStatus,
    pub selectable_models: Vec<String>,
    pub wipe_unloads_model: bool,
    pub checked_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModeChange {
    pub mode: String,
}

#[derive(Debug, Serialize)]
pub struct ModeState {
    pub mode: EngineMode,
    pub changed_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ProbeRequest {
    pub model: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LatencyProbe {
    pub mode: EngineMode,
    pub model: String,
    pub listen_ms: u64,
    pub think_ms: u64,
    pub speak_ms: u64,
    pub first_audio_ms: u64,
    pub measured_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallTicketRequest {
    pub persona_id: i64,
}

#[derive(Debug, Serialize)]
pub struct CallTicket {
    pub ticket: String,
    pub ws_path: String,
    pub expires_at: DateTime<Utc>,
    pub ttl_ms: u64,
    pub persona_id: i64,
    pub mode: EngineMode,
}

#[derive(Debug, Serialize)]
pub struct ResidentCall {
    #[serde(rename = "ref")]
    pub ref_: String,
    pub mine: bool,
    pub elapsed_ms: u64,
    pub audio_bytes: u64,
    pub context_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct TableCheck {
    pub allowlist: Vec<String>,
    pub found: Vec<String>,
    pub unexpected: Vec<String>,
    pub missing: Vec<String>,
    pub columns_match: bool,
    pub matches: bool,
    pub checked_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct LogPolicy {
    pub policy: &'static str,
    pub level: String,
    pub request_bodies_logged: bool,
    pub query_strings_logged: bool,
    pub verified_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct VowStatus {
    pub booted_at: DateTime<Utc>,
    pub mode: EngineMode,
    pub active_calls: usize,
    pub calls: Vec<ResidentCall>,
    pub wipes_since_boot: u64,
    pub wipe_unloads_model: bool,
    pub tables: TableCheck,
    pub logs: LogPolicy,
}
