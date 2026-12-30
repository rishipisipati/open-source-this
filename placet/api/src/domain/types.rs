//! Domain vocabulary shared by the engine, the store and the HTTP layer. Enums serialize exactly as
//! the contract spells them and map 1:1 to the Postgres enums of `0002_domain.sql`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

/// A string enum that is the same word in JSON, in Postgres and in Rust `as_str`.
macro_rules! str_enum {
    ($(#[$m:meta])* $name:ident, $pg:literal { $($var:ident => $s:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, sqlx::Type)]
        #[sqlx(type_name = $pg)]
        pub enum $name {
            $(#[serde(rename = $s)] #[sqlx(rename = $s)] $var),+
        }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$var),+];
            pub fn as_str(self) -> &'static str {
                match self { $($name::$var => $s),+ }
            }
            pub fn parse(s: &str) -> Option<Self> {
                match s { $($s => Some($name::$var),)+ _ => None }
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

str_enum!(Role, "user_role" { Nurse => "nurse", Physician => "physician", Admin => "admin" });
str_enum!(Urgency, "urgency" { Standard => "standard", Expedited => "expedited" });
str_enum!(Sex, "member_sex" { F => "F", M => "M", U => "U" });
str_enum!(CaseStatus, "case_status" {
    Open => "open", WithPhysician => "with_physician", WaitingOnInfo => "waiting_on_info",
    Approved => "approved", Denied => "denied",
});
str_enum!(Recommendation, "recommendation" {
    ReadyToApprove => "ready_to_approve", NeedsPhysicianReview => "needs_physician_review",
    MissingInformation => "missing_information",
});
str_enum!(Status, "criterion_status" { Met => "met", NotMet => "not_met", NotFound => "not_found" });
str_enum!(DocumentKind, "document_kind" {
    ProgressNote => "progress_note", ImagingReport => "imaging_report", SleepStudy => "sleep_study",
    PtNote => "pt_note", LabReport => "lab_report", ConsultNote => "consult_note", Other => "other",
});
str_enum!(DecisionAction, "decision_action" {
    Approve => "approve", Deny => "deny", RouteToPhysician => "route_to_physician", RequestInfo => "request_info",
});
str_enum!(AuditAction, "audit_action" {
    CaseCreated => "case_created", EvidenceAdded => "evidence_added", EvidenceRemoved => "evidence_removed",
    OverrideSet => "override_set", OverrideCleared => "override_cleared", Approved => "approved",
    Denied => "denied", RoutedToPhysician => "routed_to_physician", InfoRequested => "info_requested",
    PolicyPublished => "policy_published",
});
str_enum!(PolicyState, "policy_version_state" { Draft => "draft", Published => "published", Superseded => "superseded" });

impl Status {
    /// UI label used in explanations and audit summaries.
    pub fn label(self) -> &'static str {
        match self {
            Status::Met => "Met",
            Status::NotMet => "Not met",
            Status::NotFound => "Not found",
        }
    }
}

impl CaseStatus {
    pub fn is_decided(self) -> bool {
        matches!(self, CaseStatus::Approved | CaseStatus::Denied)
    }
}

impl DocumentKind {
    /// Default document title ("Progress note").
    pub fn label(self) -> &'static str {
        match self {
            DocumentKind::ProgressNote => "Progress note",
            DocumentKind::ImagingReport => "Imaging report",
            DocumentKind::SleepStudy => "Sleep study",
            DocumentKind::PtNote => "PT notes",
            DocumentKind::LabReport => "Lab report",
            DocumentKind::ConsultNote => "Consult note",
            DocumentKind::Other => "Document",
        }
    }
}

/// A staff member as shown next to evidence, overrides and decisions (`UserRef`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRef {
    pub id: i64,
    pub name: String,
    pub role: Role,
}

// ------------------------------------------------------------------ criteria trees (exact JSON)

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupRule {
    AllOf,
    AnyOf,
    AtLeast,
}

/// `CriteriaGroup`. `type: "group"` is written by `Node`'s tag; the root is wrapped by `Tree`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub key: String,
    pub rule: GroupRule,
    #[serde(default)]
    pub n: Option<u32>,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Criterion {
    pub key: String,
    pub text: String,
    pub matcher: Matcher,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Node {
    Group(Group),
    Criterion(Criterion),
}

/// The root `CriteriaGroup` (serialized with `type: "group"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Node", into = "Node")]
pub struct Tree(pub Group);

impl TryFrom<Node> for Tree {
    type Error = String;
    fn try_from(n: Node) -> Result<Self, String> {
        match n {
            Node::Group(g) => Ok(Tree(g)),
            Node::Criterion(_) => Err("the root must be a group".into()),
        }
    }
}

impl From<Tree> for Node {
    fn from(t: Tree) -> Node {
        Node::Group(t.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Expect {
    Present,
    Absent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Comparator {
    Gte,
    Gt,
    Lte,
    Lt,
}

impl Comparator {
    pub fn symbol(self) -> &'static str {
        match self {
            Comparator::Gte => ">=",
            Comparator::Gt => ">",
            Comparator::Lte => "<=",
            Comparator::Lt => "<",
        }
    }
    pub fn holds(self, found: i64, threshold: i64) -> bool {
        match self {
            Comparator::Gte => found >= threshold,
            Comparator::Gt => found > threshold,
            Comparator::Lte => found <= threshold,
            Comparator::Lt => found < threshold,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DurationUnit {
    Weeks,
    Months,
}

impl DurationUnit {
    pub fn days(self) -> i64 {
        match self {
            DurationUnit::Weeks => 7,
            DurationUnit::Months => 30,
        }
    }
    pub fn word(self, n: i64) -> &'static str {
        match (self, n == 1) {
            (DurationUnit::Weeks, true) => "week",
            (DurationUnit::Weeks, false) => "weeks",
            (DurationUnit::Months, true) => "month",
            (DurationUnit::Months, false) => "months",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeSystem {
    Icd10,
    Cpt,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Matcher {
    Phrase { phrases: Vec<String>, expect: Expect },
    Number { labels: Vec<String>, comparator: Comparator, value: f64, unit: Option<String> },
    Duration { phrases: Vec<String>, min: i64, unit: DurationUnit },
    Recency { phrases: Vec<String>, within_months: i64 },
    Code { system: CodeSystem, prefixes: Vec<String> },
}

impl Group {
    /// Leaves in tree order (criterion numbers are 1-based positions in this list).
    pub fn leaves(&self) -> Vec<&Criterion> {
        let mut out = Vec::new();
        fn walk<'a>(g: &'a Group, out: &mut Vec<&'a Criterion>) {
            for c in &g.children {
                match c {
                    Node::Group(sub) => walk(sub, out),
                    Node::Criterion(cr) => out.push(cr),
                }
            }
        }
        walk(self, &mut out);
        out
    }

    /// The leaf with `key` and its 1-based number.
    pub fn leaf(&self, key: &str) -> Option<(usize, &Criterion)> {
        self.leaves().into_iter().enumerate().find(|(_, c)| c.key == key).map(|(i, c)| (i + 1, c))
    }
}

// ------------------------------------------------------------------ engine inputs and outputs

/// A clinical document as the engine sees it. `position` orders findings.
#[derive(Debug, Clone)]
pub struct Doc {
    pub id: i64,
    pub date: NaiveDate,
    pub text: String,
}

/// The request facts code rules look at.
#[derive(Debug, Clone, Default)]
pub struct RequestCodes {
    pub cpt: Vec<String>,
    pub icd10: Vec<String>,
}

/// Reviewer evidence (saved or proposed). Offsets are UTF-16 code units.
#[derive(Debug, Clone)]
pub struct EvidenceIn {
    pub attachment_id: Option<i64>,
    pub criterion_key: String,
    pub document_id: i64,
    pub start: usize,
    pub end: usize,
    pub added_by: Option<UserRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Override {
    pub status: Status,
    pub reason: String,
    pub by: UserRef,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct OverrideIn {
    pub criterion_key: String,
    pub value: Override,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    Engine,
    Negated,
    Reviewer,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub kind: FindingKind,
    pub document_id: i64,
    /// UTF-16 code units, half-open.
    pub start: usize,
    pub end: usize,
    pub quote: String,
    pub rule: String,
    pub attachment_id: Option<i64>,
    pub added_by: Option<UserRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Engine,
    Reviewer,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CriterionResult {
    pub key: String,
    pub number: usize,
    pub status: Status,
    pub source: Source,
    pub engine_status: Status,
    pub explanation: String,
    pub findings: Vec<Finding>,
    #[serde(rename = "override")]
    pub override_: Option<Override>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GroupResult {
    pub key: String,
    pub rule: GroupRule,
    pub n: Option<u32>,
    pub met: usize,
    pub total: usize,
    pub status: Status,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub met: i64,
    pub not_met: i64,
    pub not_found: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Evaluation {
    pub recommendation: Recommendation,
    pub counts: Counts,
    pub criteria: Vec<CriterionResult>,
    pub groups: Vec<GroupResult>,
}

impl Evaluation {
    pub fn criterion(&self, key: &str) -> Option<&CriterionResult> {
        self.criteria.iter().find(|c| c.key == key)
    }
}
