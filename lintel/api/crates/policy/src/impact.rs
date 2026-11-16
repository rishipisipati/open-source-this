//! Impact preview: draft vs published over every (group member x app) pair.

use crate::engine::{verdict, Compiled, Verdict};
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[cfg(feature = "openapi")]
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct OutcomeCounts {
    pub allow: i64,
    pub mfa: i64,
    pub deny: i64,
}

impl OutcomeCounts {
    fn add(&mut self, o: Outcome) {
        match o {
            Outcome::Allow => self.allow += 1,
            Outcome::Mfa => self.mfa += 1,
            Outcome::Deny => self.deny += 1,
        }
    }
    /// Dominant outcome; ties go to the most restrictive.
    pub fn dominant(&self) -> Outcome {
        let mut best = (self.deny, Outcome::Deny);
        if self.mfa > best.0 {
            best = (self.mfa, Outcome::Mfa);
        }
        if self.allow > best.0 {
            best = (self.allow, Outcome::Allow);
        }
        best.1
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct ImpactCell {
    pub app_id: Uuid,
    pub outcome: Outcome,
    pub counts: OutcomeCounts,
    pub published_counts: OutcomeCounts,
    pub not_assigned: i64,
    pub changed: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct ImpactGroup {
    pub id: Uuid,
    pub name: String,
    pub member_count: i64,
    pub cells: Vec<ImpactCell>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct ImpactCounters {
    pub newly_denied: i64,
    pub newly_mfa: i64,
    pub no_longer_mfa: i64,
    pub newly_allowed: i64,
    pub changed_pairs: i64,
    pub evaluated_pairs: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct ExpandedCell {
    pub app_id: Uuid,
    pub outcome: Outcome,
    pub published_outcome: Outcome,
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct ExpandedUser {
    pub user_id: Uuid,
    pub display_name: String,
    pub cells: Vec<ExpandedCell>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
pub struct ExpandedGroup {
    pub group_id: Uuid,
    pub users: Vec<ExpandedUser>,
}

/// A heatmap row.
#[derive(Debug, Clone)]
pub struct GroupRow {
    pub id: Uuid,
    pub name: String,
    pub member_ids: Vec<Uuid>,
}

pub struct ImpactInput<'a> {
    pub users: &'a [Subject],
    /// Columns, in display order.
    pub apps: &'a [AppRef],
    /// Rows, in display order.
    pub groups: &'a [GroupRow],
    pub draft: &'a RuleSet,
    pub published: &'a RuleSet,
    pub zone_id: Uuid,
    pub platform: Platform,
    pub risk: Risk,
    /// `None` = each user's own country.
    pub country: Option<String>,
    pub expand: &'a [Uuid],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImpactResult {
    pub groups: Vec<ImpactGroup>,
    pub counters: ImpactCounters,
    pub expanded: Vec<ExpandedGroup>,
}

#[derive(Default, Clone, Copy)]
struct PersonFlags {
    newly_denied: bool,
    newly_mfa: bool,
    no_longer_mfa: bool,
    newly_allowed: bool,
}

pub fn impact(input: &ImpactInput) -> ImpactResult {
    let draft = Compiled::new(input.draft);
    let published = Compiled::new(input.published);
    let user_idx: HashMap<Uuid, usize> = input.users.iter().enumerate().map(|(i, u)| (u.id, i)).collect();
    let n_apps = input.apps.len();

    // Evaluate each distinct (member, app) pair once, both sources.
    let mut cache: Vec<Option<Vec<(Verdict, Verdict)>>> = vec![None; input.users.len()];
    for g in input.groups {
        for uid in &g.member_ids {
            let Some(&ui) = user_idx.get(uid) else { continue };
            if cache[ui].is_some() {
                continue;
            }
            let u = &input.users[ui];
            let ctx = Context {
                zone_id: input.zone_id,
                country: input.country.clone().unwrap_or_else(|| u.country.clone()),
                platform: input.platform,
                risk: input.risk,
            };
            cache[ui] = Some(
                input
                    .apps
                    .iter()
                    .map(|a| (verdict(&draft, u, a, &ctx), verdict(&published, u, a, &ctx)))
                    .collect(),
            );
        }
    }

    let mut counters = ImpactCounters::default();
    for row in cache.iter().flatten() {
        let mut f = PersonFlags::default();
        for (d, p) in row {
            counters.evaluated_pairs += 1;
            if d.same_as(p) {
                continue;
            }
            counters.changed_pairs += 1;
            match (p.outcome, d.outcome) {
                (Outcome::Allow | Outcome::Mfa, Outcome::Deny) => f.newly_denied = true,
                (Outcome::Allow, Outcome::Mfa) => f.newly_mfa = true,
                (Outcome::Mfa, Outcome::Allow) => f.no_longer_mfa = true,
                (Outcome::Deny, Outcome::Allow | Outcome::Mfa) => f.newly_allowed = true,
                _ => {}
            }
        }
        counters.newly_denied += i64::from(f.newly_denied);
        counters.newly_mfa += i64::from(f.newly_mfa);
        counters.no_longer_mfa += i64::from(f.no_longer_mfa);
        counters.newly_allowed += i64::from(f.newly_allowed);
    }

    let mut groups = Vec::with_capacity(input.groups.len());
    let mut expanded = Vec::new();
    for g in input.groups {
        let members: Vec<usize> = g.member_ids.iter().filter_map(|id| user_idx.get(id).copied()).collect();
        let mut cells = Vec::with_capacity(n_apps);
        for (ai, app) in input.apps.iter().enumerate() {
            let mut counts = OutcomeCounts::default();
            let mut pcounts = OutcomeCounts::default();
            let (mut not_assigned, mut changed) = (0, 0);
            for &ui in &members {
                if let Some(row) = &cache[ui] {
                    let (d, p) = &row[ai];
                    counts.add(d.outcome);
                    pcounts.add(p.outcome);
                    if d.reason == DecisionReason::NotAssigned {
                        not_assigned += 1;
                    }
                    if !d.same_as(p) {
                        changed += 1;
                    }
                }
            }
            cells.push(ImpactCell {
                app_id: app.id,
                outcome: counts.dominant(),
                counts,
                published_counts: pcounts,
                not_assigned,
                changed,
            });
        }
        groups.push(ImpactGroup { id: g.id, name: g.name.clone(), member_count: members.len() as i64, cells });

        if input.expand.contains(&g.id) {
            let mut sorted = members.clone();
            sorted.sort_by(|a, b| {
                let (ua, ub) = (&input.users[*a], &input.users[*b]);
                ua.display_name.to_lowercase().cmp(&ub.display_name.to_lowercase()).then(ua.id.cmp(&ub.id))
            });
            let users = sorted
                .iter()
                .filter_map(|&ui| {
                    let row = cache[ui].as_ref()?;
                    let u = &input.users[ui];
                    Some(ExpandedUser {
                        user_id: u.id,
                        display_name: u.display_name.clone(),
                        cells: input
                            .apps
                            .iter()
                            .zip(row)
                            .map(|(a, (d, p))| ExpandedCell {
                                app_id: a.id,
                                outcome: d.outcome,
                                published_outcome: p.outcome,
                                changed: !d.same_as(p),
                            })
                            .collect(),
                    })
                })
                .collect();
            expanded.push(ExpandedGroup { group_id: g.id, users });
        }
    }
    ImpactResult { groups, counters, expanded }
}
