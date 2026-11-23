//! Closed vocabularies shared by the DB (Postgres enums), the engine and the JSON contract.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "grant_role", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Previewer,
    Viewer,
    Editor,
    Manager,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Previewer => "previewer",
            Role::Viewer => "viewer",
            Role::Editor => "editor",
            Role::Manager => "manager",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Role::Previewer => "Previewer",
            Role::Viewer => "Viewer",
            Role::Editor => "Editor",
            Role::Manager => "Manager",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "label_name", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Label {
    Public,
    Internal,
    Confidential,
    Restricted,
}

impl Label {
    pub const ALL: [Label; 4] = [Label::Public, Label::Internal, Label::Confidential, Label::Restricted];
    pub fn idx(self) -> usize {
        self as usize
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Label::Public => "public",
            Label::Internal => "internal",
            Label::Confidential => "confidential",
            Label::Restricted => "restricted",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Label::Public => "Public",
            Label::Internal => "Internal",
            Label::Confidential => "Confidential",
            Label::Restricted => "Restricted",
        }
    }
    pub fn parse(s: &str) -> Option<Label> {
        Label::ALL.into_iter().find(|l| l.as_str() == s)
    }
    pub fn is_sensitive(self) -> bool {
        matches!(self, Label::Confidential | Label::Restricted)
    }
}

/// Text key of an optional own label, used to pass label buckets to SQL ('' = no own label).
pub fn label_key(l: Option<Label>) -> &'static str {
    l.map(Label::as_str).unwrap_or("")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "rule_effect", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    Allow,
    Block,
}

impl Effect {
    pub fn as_str(self) -> &'static str {
        match self {
            Effect::Allow => "allow",
            Effect::Block => "block",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "item_kind", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Folder,
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "principal_kind", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum PrincipalKind {
    User,
    Group,
    Agent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "source_kind", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Local,
    S3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "link_access", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum LinkAccess {
    Org,
    Anyone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "scan_status", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum ScanStatus {
    Running,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "receipt_via", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum ReceiptVia {
    Api,
    Console,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlockReason {
    LabelBlocksExternal,
    LabelBlocksAgents,
    LabelBlocksLinks,
    OutsideAgentScope,
    OwnerLacksAccess,
}

impl BlockReason {
    pub const ALL: [BlockReason; 5] = [
        BlockReason::LabelBlocksExternal,
        BlockReason::LabelBlocksAgents,
        BlockReason::LabelBlocksLinks,
        BlockReason::OutsideAgentScope,
        BlockReason::OwnerLacksAccess,
    ];
    pub fn idx(self) -> usize {
        self as usize
    }
    /// Plain sentence for traces and access rows.
    pub fn detail(self, label: Option<Label>) -> String {
        let l = label.map(Label::title).unwrap_or("This label");
        match self {
            BlockReason::LabelBlocksExternal => format!("{l} blocks external guests"),
            BlockReason::LabelBlocksAgents => format!("{l} blocks AI agents"),
            BlockReason::LabelBlocksLinks => format!("{l} blocks share links"),
            BlockReason::OutsideAgentScope => "Outside the agent's folder scope".into(),
            BlockReason::OwnerLacksAccess => "The agent's owner cannot reach this item".into(),
        }
    }
}
