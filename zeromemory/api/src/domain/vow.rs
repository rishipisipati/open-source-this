//! The amnesia allowlists (mirrors handoff/arch/schema.sql) and the check behind G1 and The Vow.

use std::collections::BTreeSet;

pub const TABLES: &[&str] = &["_sqlx_migrations", "personas", "sessions", "users", "voices"];

pub const COLUMNS: &[(&str, &[&str])] = &[
    ("_sqlx_migrations", &["version", "description", "installed_on", "success", "checksum", "execution_time"]),
    ("users", &["id", "email", "name", "password_hash", "created_at"]),
    ("sessions", &["token_hash", "user_id", "created_at", "last_seen_at", "expires_at", "user_agent"]),
    (
        "voices",
        &[
            "id",
            "owner_id",
            "kind",
            "name",
            "exaggeration",
            "cfg_weight",
            "conditioning",
            "conditioning_sha256",
            "conditioned_by",
            "clip_duration_ms",
            "is_fallback",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "personas",
        &[
            "id",
            "owner_id",
            "name",
            "tagline",
            "greeting",
            "system_prompt",
            "model",
            "temperature",
            "expressiveness",
            "voice_id",
            "created_at",
            "updated_at",
        ],
    ),
];

pub const LOG_POLICY: &str = "Event counts only. No utterances, no audio, no names of what was said.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableCheck {
    pub allowlist: Vec<String>,
    pub found: Vec<String>,
    pub unexpected: Vec<String>,
    pub missing: Vec<String>,
    pub columns_match: bool,
    pub matches: bool,
}

/// Name a relation for display: bare in `public`, schema-qualified elsewhere.
pub fn qualified(schema: &str, table: &str) -> String {
    if schema == "public" {
        table.to_string()
    } else {
        format!("{schema}.{table}")
    }
}

/// `tables`: qualified names of every relation; `columns`: (qualified table, column).
pub fn check(tables: &[String], columns: &[(String, String)]) -> TableCheck {
    let found: BTreeSet<String> = tables.iter().cloned().collect();
    let allow: BTreeSet<String> = TABLES.iter().map(|s| s.to_string()).collect();
    let unexpected: Vec<String> = found.difference(&allow).cloned().collect();
    let missing: Vec<String> = allow.difference(&found).cloned().collect();
    let columns_match = COLUMNS.iter().all(|(t, cols)| {
        let want: BTreeSet<&str> = cols.iter().copied().collect();
        let got: BTreeSet<&str> = columns.iter().filter(|(tt, _)| tt == t).map(|(_, c)| c.as_str()).collect();
        got.is_empty() && !found.contains(*t) || got == want
    }) && columns.iter().all(|(t, _)| allow.contains(t) || unexpected.contains(t));
    let matches = unexpected.is_empty() && missing.is_empty() && columns_match;
    TableCheck {
        allowlist: allow.into_iter().collect(),
        found: found.into_iter().collect(),
        unexpected,
        missing,
        columns_match,
        matches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_columns() -> Vec<(String, String)> {
        COLUMNS.iter().flat_map(|(t, cs)| cs.iter().map(move |c| (t.to_string(), c.to_string()))).collect()
    }

    #[test]
    fn exact_schema_matches() {
        let tables: Vec<String> = TABLES.iter().map(|s| s.to_string()).collect();
        let c = check(&tables, &all_columns());
        assert!(c.matches && c.columns_match, "{c:?}");
    }

    #[test]
    fn extra_table_or_column_fails() {
        let mut tables: Vec<String> = TABLES.iter().map(|s| s.to_string()).collect();
        tables.push("transcripts".into());
        let c = check(&tables, &all_columns());
        assert_eq!(c.unexpected, vec!["transcripts"]);
        assert!(!c.matches);
        let tables: Vec<String> = TABLES.iter().map(|s| s.to_string()).collect();
        let mut cols = all_columns();
        cols.push(("personas".into(), "last_transcript".into()));
        let c = check(&tables, &cols);
        assert!(!c.columns_match && !c.matches);
        assert_eq!(qualified("pg_temp_3", "x"), "pg_temp_3.x");
    }
}
