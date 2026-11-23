//! Blast-radius previews: apply `changes[]` to an in-memory copy, evaluate the affected principals before
//! and after, and diff the cells. Nothing is written.

use std::collections::{BTreeMap, BTreeSet};

use chrono::Utc;
use uuid::Uuid;

use super::*;
use crate::dto::{Change, LabelCounts, LabelTotals, PerChange, PrincipalsAffected, TileDelta};
use crate::error::{ApiError, ApiResult};
use crate::util::reach_pct;

#[derive(Debug, Default)]
pub struct Diff {
    pub gained: Vec<bool>,
    pub lost: Vec<bool>,
    pub blocked: BTreeMap<(BlockReason, Option<Label>), Vec<bool>>,
    pub principals: PrincipalsAffected,
}

pub struct PreviewCalc {
    pub files_gained: LabelTotals,
    pub files_lost: LabelTotals,
    pub already_reachable: u64,
    /// (reason, label, count, cell indices for samples)
    pub blocked: Vec<(BlockReason, Option<Label>, u64, Vec<usize>)>,
    pub principals: PrincipalsAffected,
    pub per_change: Vec<PerChange>,
    pub links_newly_blocked: i64,
    pub links_newly_unblocked: i64,
    pub sample_gained: Vec<usize>,
    pub sample_lost: Vec<usize>,
    pub tile_deltas: Vec<TileDelta>,
    /// Snapshot after the changes (sample paths for lost cells use `self`, gained use `after`).
    pub after: Snapshot,
}

impl Snapshot {
    /// Returns a copy with the changes applied in order.
    pub fn apply(&self, changes: &[Change]) -> ApiResult<Snapshot> {
        let mut s = self.clone();
        for ch in changes {
            match ch {
                Change::GrantAdd { principal_id, item_id, role } => {
                    let kind = s.principals.get(principal_id).map(|p| p.kind).ok_or(ApiError::NotFound)?;
                    if kind == PrincipalKind::Agent {
                        return Err(ApiError::validation("Agents get reach through their owner and scope, never grants."));
                    }
                    if s.target_of(*item_id).is_none() {
                        return Err(ApiError::NotFound);
                    }
                    match s.grants.iter_mut().find(|g| g.principal == *principal_id && g.item == *item_id) {
                        Some(g) => g.role = *role,
                        None => s.grants.push(GrantRec {
                            id: Uuid::nil(),
                            principal: *principal_id,
                            principal_kind: kind,
                            item: *item_id,
                            role: *role,
                        }),
                    }
                    s.reindex_grants();
                }
                Change::GrantRemove { grant_id } => {
                    let before = s.grants.len();
                    s.grants.retain(|g| g.id != *grant_id);
                    if s.grants.len() == before {
                        return Err(ApiError::NotFound);
                    }
                    s.reindex_grants();
                }
                Change::ItemLabel { item_id, label } => {
                    if let Some(&f) = s.folder_idx.get(item_id) {
                        s.folders[f as usize].own_label = *label;
                        s.recompute_labels();
                    } else if let Some(&ci) = s.file_cell.get(item_id) {
                        s.cells[ci as usize].own = *label;
                    } else {
                        return Err(ApiError::NotFound);
                    }
                }
                Change::LabelRule { label, external_access, agent_access, share_links } => {
                    let r = &mut s.rules[label.idx()];
                    if let Some(e) = external_access {
                        r.external = *e;
                    }
                    if let Some(e) = agent_access {
                        r.agents = *e;
                    }
                    if let Some(e) = share_links {
                        r.links = *e;
                    }
                }
            }
        }
        Ok(s)
    }

    /// Users, groups and agents whose reach a change can alter (computed on the base snapshot).
    pub fn affected(&self, ch: &Change) -> BTreeSet<Uuid> {
        let mut set: BTreeSet<Uuid> = BTreeSet::new();
        match ch {
            Change::GrantAdd { principal_id, .. } => {
                set.insert(*principal_id);
            }
            Change::GrantRemove { grant_id } => {
                if let Some(g) = self.grants.iter().find(|g| g.id == *grant_id) {
                    set.insert(g.principal);
                }
            }
            Change::ItemLabel { item_id, .. } => {
                if let Some(t) = self.target_of(*item_id) {
                    let mut cur = Some(t.folder);
                    while let Some(f) = cur {
                        set.extend(self.folder_grants[f as usize].iter().map(|&g| self.grants[g as usize].principal));
                        cur = self.folders[f as usize].parent;
                    }
                    if let Some((fid, _)) = t.file {
                        set.extend(self.file_grants.get(&fid).into_iter().flatten().map(|&g| self.grants[g as usize].principal));
                    } else {
                        let end = self.folders[t.folder as usize].end;
                        for f in t.folder..end {
                            set.extend(self.folder_grants[f as usize].iter().map(|&g| self.grants[g as usize].principal));
                        }
                        for ci in self.subtree_cells(t.folder) {
                            if let Some(fid) = self.cells[ci].file {
                                set.extend(self.file_grants.get(&fid).into_iter().flatten().map(|&g| self.grants[g as usize].principal));
                            }
                        }
                    }
                }
            }
            Change::LabelRule { external_access, agent_access, .. } => {
                if external_access.is_some() {
                    for (id, p) in &self.principals {
                        if p.kind == PrincipalKind::User && p.external {
                            set.insert(*id);
                            set.extend(self.user_groups.get(id).into_iter().flatten().copied());
                        }
                    }
                }
                if agent_access.is_some() {
                    set.extend(self.principals.iter().filter(|(_, p)| p.kind == PrincipalKind::Agent).map(|(id, _)| *id));
                }
            }
        }
        // Expand groups to members, users to the agents they own.
        let groups: Vec<Uuid> = set.iter().copied().filter(|id| self.group_members.contains_key(id)).collect();
        for g in groups {
            set.extend(self.group_members[&g].iter().copied());
        }
        let users: BTreeSet<Uuid> = set.clone();
        set.extend(
            self.principals
                .iter()
                .filter(|(_, p)| p.kind == PrincipalKind::Agent && p.owner.is_some_and(|o| users.contains(&o)))
                .map(|(id, _)| *id),
        );
        set
    }

    fn diff(&self, after: &Snapshot, principals: &BTreeSet<Uuid>) -> Diff {
        let n = self.cells.len();
        let mut d = Diff { gained: vec![false; n], lost: vec![false; n], ..Default::default() };
        for pid in principals {
            let (Some(sb), Some(sa)) = (self.subject(*pid), after.subject(*pid)) else { continue };
            let (eb, ea) = (self.evaluate(&sb), after.evaluate(&sa));
            let mut changed = false;
            for i in 0..n {
                let (b, a) = (eb.cells[i], ea.cells[i]);
                if a.reached && !b.reached {
                    d.gained[i] = true;
                    changed = true;
                }
                if b.reached && !a.reached {
                    d.lost[i] = true;
                    changed = true;
                }
                if let Some(r) = a.label_block() {
                    if b.label_block() != Some(r) {
                        d.blocked.entry((r, after.cell_label(&after.cells[i]))).or_insert_with(|| vec![false; n])[i] = true;
                        changed = true;
                    }
                }
            }
            if changed {
                match self.principals.get(pid).map(|p| (p.kind, p.external)) {
                    Some((PrincipalKind::User, ext)) => {
                        d.principals.users += 1;
                        if ext {
                            d.principals.guests += 1;
                        }
                    }
                    Some((PrincipalKind::Group, _)) => d.principals.groups += 1,
                    Some((PrincipalKind::Agent, _)) => d.principals.agents += 1,
                    None => {}
                }
            }
        }
        d.principals.total = d.principals.users + d.principals.agents;
        d
    }

    fn totals_of(&self, marks: &[bool]) -> LabelTotals {
        let mut by = [0u64; 5];
        let mut total = 0u64;
        for (i, &m) in marks.iter().enumerate() {
            if m {
                let c = &self.cells[i];
                total += c.count;
                by[label_slot(self.cell_label(c))] += c.count;
            }
        }
        LabelTotals { total: total as i64, by_label: LabelCounts::from_array(by) }
    }

    fn link_states(&self) -> Vec<&'static str> {
        let now = Utc::now();
        self.links.iter().map(|l| self.link_status(l.item, l.expires_at, false, now).0).collect()
    }

    /// Full preview. `map` = (principal, level) of the Reach map on screen.
    pub fn preview(&self, changes: &[Change], map: Option<(Uuid, Option<u32>)>) -> ApiResult<PreviewCalc> {
        let after = self.apply(changes)?;
        let mut affected: BTreeSet<Uuid> = BTreeSet::new();
        for ch in changes {
            affected.extend(self.affected(ch));
        }
        let d = self.diff(&after, &affected);

        let mut per_change = Vec::with_capacity(changes.len());
        for (i, ch) in changes.iter().enumerate() {
            let one = self.apply(std::slice::from_ref(ch))?;
            let di = self.diff(&one, &self.affected(ch));
            per_change.push(PerChange {
                index: i as i64,
                files_gained: self.totals_of(&di.gained).total,
                files_lost: self.totals_of(&di.lost).total,
                principals_affected: di.principals.total,
            });
        }

        let mut already = 0u64;
        if let Some(Change::GrantAdd { principal_id, item_id, role }) = changes.iter().find(|c| matches!(c, Change::GrantAdd { .. })) {
            if let (Some(s), Some(t)) = (self.subject(*principal_id), self.target_of(*item_id)) {
                let ev = self.evaluate(&s);
                let range = match t.file {
                    Some((fid, _)) => self.file_cell.get(&fid).map(|&c| c as usize..c as usize + 1).unwrap_or(0..0),
                    None => self.subtree_cells(t.folder),
                };
                for i in range {
                    if ev.cells[i].reached && ev.cells[i].role.is_some_and(|r| r >= *role) {
                        already += self.cells[i].count;
                    }
                }
            }
        }

        let blocked = d
            .blocked
            .iter()
            .map(|(&(r, l), marks)| {
                let mut n = 0u64;
                let mut samples = Vec::new();
                for (i, &m) in marks.iter().enumerate() {
                    if m {
                        n += after.cells[i].count;
                        if samples.len() < 3 {
                            samples.push(i);
                        }
                    }
                }
                (r, l, n, samples)
            })
            .collect();

        let (lb, la) = (self.link_states(), after.link_states());
        let newly_blocked = lb.iter().zip(&la).filter(|(b, a)| **b == "active" && **a == "blocked").count() as i64;
        let newly_unblocked = lb.iter().zip(&la).filter(|(b, a)| **b == "blocked" && **a == "active").count() as i64;

        let pick = |marks: &[bool]| marks.iter().enumerate().filter(|(_, m)| **m).map(|(i, _)| i).take(5).collect::<Vec<_>>();

        let mut tile_deltas = Vec::new();
        if let Some((pid, level)) = map {
            if let (Some(sb), Some(sa)) = (self.subject(pid), after.subject(pid)) {
                let (eb, ea) = (self.evaluate(&sb), after.evaluate(&sa));
                let tb = self.tiles(&eb, level);
                let ta = after.tiles(&ea, level);
                for b in &tb {
                    let Some(after_tile) = ta.iter().find(|t| t.0.folder_id == b.0.folder_id && t.0.kind == b.0.kind) else { continue };
                    tile_deltas.push(TileDelta {
                        folder_id: b.0.folder_id,
                        reached_before: b.1.reached as i64,
                        reached_after: after_tile.1.reached as i64,
                        reach_pct_after: reach_pct(after_tile.1.reached, after_tile.1.total),
                    });
                }
            }
        }

        Ok(PreviewCalc {
            files_gained: after.totals_of(&d.gained),
            files_lost: self.totals_of(&d.lost),
            already_reachable: already,
            blocked,
            principals: d.principals,
            per_change,
            links_newly_blocked: newly_blocked,
            links_newly_unblocked: newly_unblocked,
            sample_gained: pick(&d.gained),
            sample_lost: pick(&d.lost),
            tile_deltas,
            after,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit::Kit;
    use super::*;

    #[test]
    fn grant_preview_counts_gain_and_blocks_without_writing() {
        let mut k = Kit::new();
        let guest = k.user("Maya", true);
        let staff = k.user("Sam", false);
        let g = k.group("Contractors", &[guest, staff]);
        let root = k.folder("root");
        let before_grants = k.snap.grants.len();
        let ch = vec![Change::GrantAdd { principal_id: g, item_id: root, role: Role::Viewer }];
        let p = k.snap.preview(&ch, Some((g, None))).unwrap();
        assert_eq!(p.files_gained.total, 66);
        assert_eq!(p.files_gained.by_label.confidential, 30);
        assert_eq!(p.principals.users, 2);
        assert_eq!(p.principals.guests, 1);
        assert_eq!(p.principals.groups, 1);
        assert_eq!(p.principals.total, 2);
        let blocked: u64 = p.blocked.iter().map(|b| b.2).sum();
        assert_eq!(blocked, 31);
        assert_eq!(p.per_change[0].files_gained, 66);
        assert_eq!(k.snap.grants.len(), before_grants, "preview never mutates the base");
        assert!(!p.tile_deltas.is_empty());
        assert!(p.tile_deltas.iter().all(|t| t.reached_after >= t.reached_before));
    }

    #[test]
    fn rule_preview_affects_guests_and_links() {
        let mut k = Kit::new();
        let guest = k.user("Maya", true);
        let fin = k.folder("Finance");
        k.grant(guest, fin, Role::Viewer);
        k.snap.links.push(LinkRec { id: Uuid::new_v4(), item: fin, access: LinkAccess::Anyone, expires_at: None });
        let ch = vec![Change::LabelRule {
            label: Label::Confidential,
            external_access: Some(Effect::Allow),
            agent_access: None,
            share_links: Some(Effect::Allow),
        }];
        let p = k.snap.preview(&ch, None).unwrap();
        assert_eq!(p.files_gained.total, 30);
        assert_eq!(p.links_newly_unblocked, 1);
        assert_eq!(p.principals.guests, 1);
    }

    #[test]
    fn label_preview_and_remove_grant() {
        let mut k = Kit::new();
        let guest = k.user("Maya", true);
        let eng = k.folder("Eng");
        let gid = k.grant(guest, eng, Role::Viewer);
        let p = k.snap.preview(&[Change::ItemLabel { item_id: eng, label: Some(Label::Confidential) }], None).unwrap();
        assert_eq!(p.files_lost.total, 30);
        assert_eq!(p.blocked[0].0, BlockReason::LabelBlocksExternal);
        let p = k.snap.preview(&[Change::GrantRemove { grant_id: gid }], None).unwrap();
        assert_eq!(p.files_lost.total, 30);
        assert!(k.snap.preview(&[Change::GrantRemove { grant_id: Uuid::new_v4() }], None).is_err());
    }
}
