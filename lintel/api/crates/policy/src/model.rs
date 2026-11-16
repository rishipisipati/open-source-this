//! Wire types shared with the API (JSON shapes match handoff/arch/openapi.yaml).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[cfg(feature = "openapi")]
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Group,
    App,
    Zone,
    Country,
    Platform,
    Risk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Op {
    AnyOf,
    In,
    NotIn,
    Gte,
}

/// One ANDed condition of a rule. `values` are ids (group/app/zone), ISO codes, platforms or one risk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct Condition {
    pub field: Field,
    pub op: Op,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ActionType {
    Allow,
    Mfa,
    Deny,
}

/// Factor an MFA action asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum FactorReq {
    Any,
    Totp,
    Webauthn,
}

impl FactorReq {
    pub fn as_str(self) -> &'static str {
        match self {
            FactorReq::Any => "any",
            FactorReq::Totp => "totp",
            FactorReq::Webauthn => "webauthn",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    EverySignin,
    Hours,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct Action {
    #[serde(rename = "type")]
    pub kind: ActionType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factor: Option<FactorReq>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency: Option<Frequency>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hours: Option<i32>,
}

impl Action {
    pub fn allow() -> Self {
        Action { kind: ActionType::Allow, factor: None, frequency: None, hours: None }
    }
    pub fn deny() -> Self {
        Action { kind: ActionType::Deny, factor: None, frequency: None, hours: None }
    }
    pub fn mfa(factor: FactorReq, hours: Option<i32>) -> Self {
        Action {
            kind: ActionType::Mfa,
            factor: Some(factor),
            frequency: Some(if hours.is_some() { Frequency::Hours } else { Frequency::EverySignin }),
            hours,
        }
    }
    /// Drops fields that are meaningless for the action type (so diffs compare semantics).
    pub fn normalized(&self) -> Action {
        match self.kind {
            ActionType::Allow | ActionType::Deny => Action { kind: self.kind, factor: None, frequency: None, hours: None },
            ActionType::Mfa => Action {
                kind: ActionType::Mfa,
                factor: self.factor,
                frequency: self.frequency,
                hours: if self.frequency == Some(Frequency::Hours) { self.hours } else { None },
            },
        }
    }
    /// Short human label, e.g. `MFA (totp, every 12 h)`.
    pub fn label(&self) -> String {
        match self.kind {
            ActionType::Allow => "allow".into(),
            ActionType::Deny => "deny".into(),
            ActionType::Mfa => {
                let f = self.factor.map(FactorReq::as_str).unwrap_or("any");
                match (self.frequency, self.hours) {
                    (Some(Frequency::Hours), Some(h)) => format!("MFA ({f}, every {h} h)"),
                    _ => format!("MFA ({f}, every sign-in)"),
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct Rule {
    pub id: Uuid,
    pub name: String,
    pub enabled: bool,
    pub conditions: Vec<Condition>,
    pub action: Action,
}

/// Ordered rules plus the mandatory default rule (always evaluated last).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleSet {
    pub rules: Vec<Rule>,
    pub default_action: Action,
}

impl RuleSet {
    pub fn normalized(&self) -> RuleSet {
        RuleSet {
            rules: self
                .rules
                .iter()
                .map(|r| Rule {
                    id: r.id,
                    name: r.name.trim().to_string(),
                    enabled: r.enabled,
                    conditions: r.conditions.clone(),
                    action: r.action.normalized(),
                })
                .collect(),
            default_action: self.default_action.normalized(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Allow,
    Mfa,
    Deny,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Allow => "allow",
            Outcome::Mfa => "mfa",
            Outcome::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Windows,
    Macos,
    Linux,
    Ios,
    Android,
    Other,
}

impl Platform {
    pub const ALL: [Platform; 6] =
        [Platform::Windows, Platform::Macos, Platform::Linux, Platform::Ios, Platform::Android, Platform::Other];
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Windows => "windows",
            Platform::Macos => "macos",
            Platform::Linux => "linux",
            Platform::Ios => "ios",
            Platform::Android => "android",
            Platform::Other => "other",
        }
    }
    pub fn parse(s: &str) -> Option<Platform> {
        Platform::ALL.into_iter().find(|p| p.as_str() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Low,
    Medium,
    High,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Risk::Low => "low",
            Risk::Medium => "medium",
            Risk::High => "high",
        }
    }
    pub fn parse(s: &str) -> Option<Risk> {
        match s {
            "low" => Some(Risk::Low),
            "medium" => Some(Risk::Medium),
            "high" => Some(Risk::High),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum DecisionReason {
    Rule,
    DefaultRule,
    UserSuspended,
    NotAssigned,
    FactorNotEnrolled,
}

impl DecisionReason {
    pub fn as_str(self) -> &'static str {
        match self {
            DecisionReason::Rule => "rule",
            DecisionReason::DefaultRule => "default_rule",
            DecisionReason::UserSuspended => "user_suspended",
            DecisionReason::NotAssigned => "not_assigned",
            DecisionReason::FactorNotEnrolled => "factor_not_enrolled",
        }
    }
}

/// The engine's answer for one (user, app, context).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct Decision {
    pub outcome: Outcome,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub factor: Option<FactorReq>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub frequency: Option<Frequency>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub hours: Option<i32>,
    pub reason: DecisionReason,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub matched_rule_id: Option<Uuid>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub matched_rule_name: Option<String>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub matched_position: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum PassFail {
    Pass,
    Fail,
}

impl From<bool> for PassFail {
    fn from(b: bool) -> Self {
        if b {
            PassFail::Pass
        } else {
            PassFail::Fail
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    UserActive,
    AppAssigned,
    FactorEnrolled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct PreCheck {
    pub check: CheckKind,
    pub result: PassFail,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    SkippedDisabled,
    NotMatched,
    Matched,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct ConditionTrace {
    pub field: Field,
    pub op: Op,
    /// Display names (group/app/zone names, codes).
    pub values: Vec<String>,
    pub result: PassFail,
    pub actual: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct TraceStep {
    pub position: i32,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub rule_id: Option<Uuid>,
    pub rule_name: String,
    pub status: StepStatus,
    pub conditions: Vec<ConditionTrace>,
}

/// Step-by-step explanation of a decision.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct Trace {
    pub pre_checks: Vec<PreCheck>,
    pub steps: Vec<TraceStep>,
    pub remaining_not_evaluated: i32,
}

/// Display names used in traces. Unknown ids fall back to the raw value.
#[derive(Debug, Clone, Default)]
pub struct Names {
    pub groups: HashMap<Uuid, String>,
    pub apps: HashMap<Uuid, String>,
    pub zones: HashMap<Uuid, String>,
}

/// The person being evaluated.
#[derive(Debug, Clone)]
pub struct Subject {
    pub id: Uuid,
    pub display_name: String,
    pub active: bool,
    pub country: String,
    pub group_ids: Vec<Uuid>,
    pub totp: bool,
    pub webauthn: bool,
}

/// The app being signed in to, with the groups it is assigned to.
#[derive(Debug, Clone)]
pub struct AppRef {
    pub id: Uuid,
    pub group_ids: Vec<Uuid>,
}

/// Request context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    pub zone_id: Uuid,
    pub country: String,
    pub platform: Platform,
    pub risk: Risk,
}
