//! Shared response/request shapes (names match openapi.yaml components).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Person or app reference.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Ref {
    pub id: Uuid,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NamedRef {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PolicyRef {
    pub id: Uuid,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<i32>,
}

/// Request context. Omitted fields take defaults: default zone, user's own country, `windows`, `low`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct EvalContext {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<lintel_policy::Platform>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<lintel_policy::Risk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
}

/// Opaque keyset cursors: base64url(JSON).
pub mod cursor {
    use crate::crypto::{b64url, b64url_decode};
    use crate::error::AppError;
    use serde::{de::DeserializeOwned, Serialize};

    pub fn encode<T: Serialize>(v: &T) -> String {
        b64url(&serde_json::to_vec(v).unwrap_or_default())
    }

    pub fn decode<T: DeserializeOwned>(s: Option<&str>) -> Result<Option<T>, AppError> {
        match s {
            None | Some("") => Ok(None),
            Some(s) if s.len() > 512 => Err(AppError::field("cursor", "Invalid cursor.")),
            Some(s) => b64url_decode(s)
                .and_then(|b| serde_json::from_slice(&b).ok())
                .map(Some)
                .ok_or_else(|| AppError::field("cursor", "Invalid cursor.")),
        }
    }
}

/// `limit` query parameter (1-100, default 50).
pub fn limit(l: Option<i64>) -> Result<i64, crate::error::AppError> {
    match l {
        None => Ok(50),
        Some(n) if (1..=100).contains(&n) => Ok(n),
        Some(_) => Err(crate::error::AppError::field("limit", "Limit must be between 1 and 100.")),
    }
}

/// Enrolled factor (demo enrollment flag).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Factor {
    Totp,
    Webauthn,
}

pub fn factors(totp: bool, webauthn: bool) -> Vec<Factor> {
    let mut f = Vec::new();
    if totp {
        f.push(Factor::Totp);
    }
    if webauthn {
        f.push(Factor::Webauthn);
    }
    f
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UserStatus {
    Active,
    Suspended,
}

impl UserStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            UserStatus::Active => "active",
            UserStatus::Suspended => "suspended",
        }
    }
    pub fn from_db(s: &str) -> UserStatus {
        if s == "suspended" {
            UserStatus::Suspended
        } else {
            UserStatus::Active
        }
    }
}
