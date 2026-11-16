//! Draft-vs-published diff by stable rule id.

use crate::engine::DEFAULT_RULE_NAME;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[cfg(feature = "openapi")]
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Removed,
    Moved,
    Edited,
    Enabled,
    Disabled,
    DefaultChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct Change {
    pub kind: ChangeKind,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub rule_id: Option<Uuid>,
    pub rule_name: String,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub from_position: Option<i32>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub to_position: Option<i32>,
    pub summary: String,
}

/// Longest common subsequence of two id sequences; returns the ids kept in place.
fn lcs(a: &[Uuid], b: &[Uuid]) -> HashSet<Uuid> {
    let (n, m) = (a.len(), b.len());
    let mut dp = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] { dp[i + 1][j + 1] + 1 } else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut keep = HashSet::new();
    while i < n && j < m {
        if a[i] == b[j] {
            keep.insert(a[i]);
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    keep
}

/// Changes that turn `published` into `draft`, in draft order, then removals, then the default rule.
pub fn diff(published: &RuleSet, draft: &RuleSet) -> Vec<Change> {
    let old = published.normalized();
    let new = draft.normalized();
    let old_pos: HashMap<Uuid, (usize, &Rule)> = old.rules.iter().enumerate().map(|(i, r)| (r.id, (i, r))).collect();
    let new_ids: HashSet<Uuid> = new.rules.iter().map(|r| r.id).collect();

    let old_common: Vec<Uuid> = old.rules.iter().map(|r| r.id).filter(|id| new_ids.contains(id)).collect();
    let new_common: Vec<Uuid> = new.rules.iter().map(|r| r.id).filter(|id| old_pos.contains_key(id)).collect();
    let kept = lcs(&old_common, &new_common);

    let mut out = Vec::new();
    for (j, r) in new.rules.iter().enumerate() {
        let to = Some(j as i32 + 1);
        let Some(&(i, o)) = old_pos.get(&r.id) else {
            out.push(Change {
                kind: ChangeKind::Added,
                rule_id: Some(r.id),
                rule_name: r.name.clone(),
                from_position: None,
                to_position: to,
                summary: format!("Rule added: {}", r.name),
            });
            continue;
        };
        let from = Some(i as i32 + 1);
        if !kept.contains(&r.id) {
            out.push(Change {
                kind: ChangeKind::Moved,
                rule_id: Some(r.id),
                rule_name: r.name.clone(),
                from_position: from,
                to_position: to,
                summary: format!("Rule moved: {}, {} to {}", r.name, i + 1, j + 1),
            });
        }
        if o.name != r.name || o.conditions != r.conditions || o.action != r.action {
            let summary = if o.name != r.name {
                format!("Rule edited: {} (renamed from {})", r.name, o.name)
            } else {
                format!("Rule edited: {}", r.name)
            };
            out.push(Change {
                kind: ChangeKind::Edited,
                rule_id: Some(r.id),
                rule_name: r.name.clone(),
                from_position: from,
                to_position: to,
                summary,
            });
        }
        if o.enabled != r.enabled {
            let (kind, verb) = if r.enabled { (ChangeKind::Enabled, "enabled") } else { (ChangeKind::Disabled, "disabled") };
            out.push(Change {
                kind,
                rule_id: Some(r.id),
                rule_name: r.name.clone(),
                from_position: from,
                to_position: to,
                summary: format!("Rule {verb}: {}", r.name),
            });
        }
    }
    for (i, o) in old.rules.iter().enumerate() {
        if !new_ids.contains(&o.id) {
            out.push(Change {
                kind: ChangeKind::Removed,
                rule_id: Some(o.id),
                rule_name: o.name.clone(),
                from_position: Some(i as i32 + 1),
                to_position: None,
                summary: format!("Rule removed: {}", o.name),
            });
        }
    }
    if old.default_action != new.default_action {
        out.push(Change {
            kind: ChangeKind::DefaultChanged,
            rule_id: None,
            rule_name: DEFAULT_RULE_NAME.into(),
            from_position: Some(old.rules.len() as i32 + 1),
            to_position: Some(new.rules.len() as i32 + 1),
            summary: format!(
                "Default rule changed: {} to {}",
                old.default_action.label(),
                new.default_action.label()
            ),
        });
    }
    out
}
