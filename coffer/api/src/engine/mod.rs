//! The Reach engine: effective access for any principal, with traces, per-folder summaries, access lists,
//! search classification and blast-radius previews computed in memory (ADR section 2).
//!
//! A [`Snapshot`] is loaded per request in one REPEATABLE READ read-only transaction. Folders sit in an
//! arena in pre-order so every subtree is a contiguous index range. Files are not loaded one by one: they
//! are grouped into *cells* `(folder, own label)` with a count, except files that carry their own grant or
//! a share link (or that a preview targets), which become single-file cells. Every evaluation therefore
//! costs O(folders + cells + grants).

pub mod load;
pub mod preview;
pub mod trace;

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::dto::Block;
use crate::types::*;

#[derive(Debug, Clone)]
pub struct Folder {
    pub id: Uuid,
    pub parent: Option<u32>,
    pub source_id: Uuid,
    pub name: String,
    pub key: String,
    pub path: String,
    pub own_label: Option<Label>,
    pub eff_label: Option<Label>,
    /// Folder whose own label is the effective label (None when unlabeled).
    pub label_from: Option<u32>,
    /// Exclusive end of this folder's subtree in pre-order.
    pub end: u32,
    pub children: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct Cell {
    pub folder: u32,
    pub own: Option<Label>,
    pub count: u64,
    /// Single-file cell (file grant, share link or preview target).
    pub file: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct GrantRec {
    pub id: Uuid,
    pub principal: Uuid,
    pub principal_kind: PrincipalKind,
    pub item: Uuid,
    pub role: Role,
}

#[derive(Debug, Clone)]
pub struct PInfo {
    pub kind: PrincipalKind,
    pub name: String,
    pub external: bool,
    pub is_admin: bool,
    pub email: Option<String>,
    pub organization: Option<String>,
    pub owner: Option<Uuid>,
}

#[derive(Debug, Clone, Copy)]
pub struct RuleRec {
    pub external: Effect,
    pub agents: Effect,
    pub links: Effect,
}

#[derive(Debug, Clone)]
pub struct LinkRec {
    pub id: Uuid,
    pub item: Uuid,
    pub access: LinkAccess,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub policy_version: i64,
    pub folders: Vec<Folder>,
    pub folder_idx: HashMap<Uuid, u32>,
    pub roots: Vec<u32>,
    pub cells: Vec<Cell>,
    /// cell_start[f]..cell_start[f+1] are the cells directly in folder f (len = folders + 1).
    pub cell_start: Vec<u32>,
    pub file_cell: HashMap<Uuid, u32>,
    pub file_names: HashMap<Uuid, String>,
    pub grants: Vec<GrantRec>,
    pub folder_grants: Vec<Vec<u32>>,
    pub file_grants: HashMap<Uuid, Vec<u32>>,
    pub principals: HashMap<Uuid, PInfo>,
    pub user_groups: HashMap<Uuid, Vec<Uuid>>,
    pub group_members: HashMap<Uuid, Vec<Uuid>>,
    pub agent_scopes: HashMap<Uuid, Vec<Uuid>>,
    pub rules: [RuleRec; 4],
    pub links: Vec<LinkRec>,
}

/// Who is being evaluated. Users expand to themselves plus their groups; agents to their owner's set.
#[derive(Debug, Clone)]
pub enum SubjectKind {
    User { external: bool },
    Group { has_internal: bool, has_guest: bool },
    Agent { owner: Uuid, owner_external: bool, scope: Vec<(u32, u32)> },
}

#[derive(Debug, Clone)]
pub struct Subject {
    pub id: Uuid,
    pub kind: SubjectKind,
    pub grantees: Vec<Uuid>,
}

impl Subject {
    pub fn is_agent(&self) -> bool {
        matches!(self.kind, SubjectKind::Agent { .. })
    }
}

/// Decision for one item or cell. `role` is the role the grants give (before rules); `reached` is the
/// final answer; `block` is the rule (or agent check) that stopped it. A group can be reached (internal
/// members) and blocked (guest members) at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dec {
    pub role: Option<Role>,
    pub reached: bool,
    pub block: Option<BlockReason>,
}

impl Dec {
    pub const NONE: Dec = Dec { role: None, reached: false, block: None };
    pub fn effective_role(&self) -> Option<Role> {
        if self.reached {
            self.role
        } else {
            None
        }
    }
    /// Blocked by a label rule (counted as "blocked" in summaries and previews).
    pub fn label_block(&self) -> Option<BlockReason> {
        match self.block {
            Some(r @ (BlockReason::LabelBlocksExternal | BlockReason::LabelBlocksAgents)) => Some(r),
            _ => None,
        }
    }
}

pub struct Eval {
    pub roles: Vec<Option<Role>>,
    pub cells: Vec<Dec>,
}

#[derive(Debug, Default, Clone)]
pub struct Stats {
    pub total: u64,
    pub reached: u64,
    pub reached_by: [u64; 5],
    pub blocked: u64,
    pub blocked_by: BTreeMap<(BlockReason, Option<Label>), u64>,
}

/// What a single-item decision is about: a folder, or a file in a folder with its own label.
#[derive(Debug, Clone, Copy)]
pub struct Target {
    pub folder: u32,
    pub file: Option<(Uuid, Option<Label>)>,
}

pub fn label_slot(l: Option<Label>) -> usize {
    l.map(Label::idx).unwrap_or(4)
}

pub fn block_of(reason: BlockReason, label: Option<Label>) -> Block {
    Block { reason, label, detail: reason.detail(label) }
}

impl Snapshot {
    pub fn rule(&self, label: Option<Label>) -> Option<RuleRec> {
        label.map(|l| self.rules[l.idx()])
    }

    pub fn cell_label(&self, c: &Cell) -> Option<Label> {
        c.own.or(self.folders[c.folder as usize].eff_label)
    }

    pub fn subtree_cells(&self, f: u32) -> Range<usize> {
        let end = self.folders[f as usize].end as usize;
        self.cell_start[f as usize] as usize..self.cell_start[end] as usize
    }

    pub fn direct_cells(&self, f: u32) -> Range<usize> {
        self.cell_start[f as usize] as usize..self.cell_start[f as usize + 1] as usize
    }

    pub fn subtree_file_count(&self, f: u32) -> u64 {
        self.cells[self.subtree_cells(f)].iter().map(|c| c.count).sum()
    }

    pub fn total_files(&self) -> u64 {
        self.cells.iter().map(|c| c.count).sum()
    }

    /// Recomputes effective labels (one pre-order pass).
    pub fn recompute_labels(&mut self) {
        for i in 0..self.folders.len() {
            let (eff, from) = match self.folders[i].own_label {
                Some(l) => (Some(l), Some(i as u32)),
                None => match self.folders[i].parent {
                    Some(p) => (self.folders[p as usize].eff_label, self.folders[p as usize].label_from),
                    None => (None, None),
                },
            };
            self.folders[i].eff_label = eff;
            self.folders[i].label_from = from;
        }
    }

    /// Rebuilds the grant indexes after the grant list changed.
    pub fn reindex_grants(&mut self) {
        self.folder_grants = vec![Vec::new(); self.folders.len()];
        self.file_grants.clear();
        for (gi, g) in self.grants.iter().enumerate() {
            if let Some(&f) = self.folder_idx.get(&g.item) {
                self.folder_grants[f as usize].push(gi as u32);
            } else if self.file_cell.contains_key(&g.item) {
                self.file_grants.entry(g.item).or_default().push(gi as u32);
            }
        }
    }

    pub fn display(&self, id: Uuid) -> String {
        self.principals.get(&id).map(|p| p.name.clone()).unwrap_or_else(|| "Unknown".into())
    }

    /// Display path of a folder or single-file cell.
    pub fn item_path(&self, id: Uuid) -> Option<String> {
        if let Some(&f) = self.folder_idx.get(&id) {
            return Some(self.folders[f as usize].path.clone());
        }
        let ci = *self.file_cell.get(&id)?;
        let folder = &self.folders[self.cells[ci as usize].folder as usize];
        let name = self.file_names.get(&id)?;
        Some(crate::util::child_path(&folder.path, name))
    }

    /// Builds the subject for a principal id (None when unknown).
    pub fn subject(&self, id: Uuid) -> Option<Subject> {
        let p = self.principals.get(&id)?;
        Some(match p.kind {
            PrincipalKind::User => {
                let mut grantees = vec![id];
                grantees.extend(self.user_groups.get(&id).into_iter().flatten().copied());
                Subject { id, kind: SubjectKind::User { external: p.external }, grantees }
            }
            PrincipalKind::Group => {
                let members = self.group_members.get(&id).map(Vec::as_slice).unwrap_or(&[]);
                let has_guest = members.iter().any(|m| self.principals.get(m).is_some_and(|u| u.external));
                let has_internal = members.is_empty() || members.iter().any(|m| self.principals.get(m).is_some_and(|u| !u.external));
                Subject { id, kind: SubjectKind::Group { has_internal, has_guest }, grantees: vec![id] }
            }
            PrincipalKind::Agent => {
                let owner = p.owner.unwrap_or_default();
                let owner_external = self.principals.get(&owner).is_some_and(|u| u.external);
                let mut grantees = vec![owner];
                grantees.extend(self.user_groups.get(&owner).into_iter().flatten().copied());
                let scope = self
                    .agent_scopes
                    .get(&id)
                    .into_iter()
                    .flatten()
                    .filter_map(|fid| self.folder_idx.get(fid))
                    .map(|&f| (f, self.folders[f as usize].end))
                    .collect();
                Subject { id, kind: SubjectKind::Agent { owner, owner_external, scope }, grantees }
            }
        })
    }

    /// Applies label rules and agent checks to a role at a place in the tree.
    pub fn decide(&self, s: &Subject, role: Option<Role>, label: Option<Label>, folder: u32) -> Dec {
        let rule = self.rule(label);
        let ext_blocked = rule.is_some_and(|r| r.external == Effect::Block);
        match &s.kind {
            SubjectKind::User { external } => match role {
                None => Dec::NONE,
                Some(_) if *external && ext_blocked => Dec { role, reached: false, block: Some(BlockReason::LabelBlocksExternal) },
                Some(_) => Dec { role, reached: true, block: None },
            },
            SubjectKind::Group { has_internal, has_guest } => match role {
                None => Dec::NONE,
                Some(_) if ext_blocked && *has_guest => {
                    Dec { role, reached: *has_internal, block: Some(BlockReason::LabelBlocksExternal) }
                }
                Some(_) => Dec { role, reached: true, block: None },
            },
            SubjectKind::Agent { owner_external, scope, .. } => {
                if role.is_none() || (*owner_external && ext_blocked) {
                    return Dec { role: None, reached: false, block: Some(BlockReason::OwnerLacksAccess) };
                }
                if !scope.iter().any(|&(a, b)| folder >= a && folder < b) {
                    return Dec { role, reached: false, block: Some(BlockReason::OutsideAgentScope) };
                }
                if rule.is_some_and(|r| r.agents == Effect::Block) {
                    return Dec { role, reached: false, block: Some(BlockReason::LabelBlocksAgents) };
                }
                Dec { role, reached: true, block: None }
            }
        }
    }

    fn max_grant(&self, idxs: &[u32], grantees: &[Uuid]) -> Option<Role> {
        idxs.iter()
            .map(|&g| &self.grants[g as usize])
            .filter(|g| grantees.contains(&g.principal))
            .map(|g| g.role)
            .max()
    }

    /// Full evaluation of a subject: folder roles (one pre-order pass) and a decision per cell.
    pub fn evaluate(&self, s: &Subject) -> Eval {
        let n = self.folders.len();
        let mut roles: Vec<Option<Role>> = vec![None; n];
        for i in 0..n {
            let inherited = self.folders[i].parent.and_then(|p| roles[p as usize]);
            let direct = self.max_grant(&self.folder_grants[i], &s.grantees);
            roles[i] = inherited.max(direct);
        }
        let cells = self
            .cells
            .iter()
            .map(|c| {
                let mut role = roles[c.folder as usize];
                if let Some(fid) = c.file {
                    if let Some(gs) = self.file_grants.get(&fid) {
                        role = role.max(self.max_grant(gs, &s.grantees));
                    }
                }
                self.decide(s, role, self.cell_label(c), c.folder)
            })
            .collect();
        Eval { roles, cells }
    }

    pub fn stats(&self, ev: &Eval, range: Range<usize>) -> Stats {
        let mut st = Stats::default();
        for i in range {
            let c = &self.cells[i];
            let d = ev.cells[i];
            let label = self.cell_label(c);
            st.total += c.count;
            if d.reached {
                st.reached += c.count;
                st.reached_by[label_slot(label)] += c.count;
            }
            if let Some(r) = d.label_block() {
                st.blocked += c.count;
                *st.blocked_by.entry((r, label)).or_default() += c.count;
            }
        }
        st
    }

    /// Role along the path (folder chain plus the file's own grants).
    pub fn path_role(&self, grantees: &[Uuid], t: Target) -> Option<Role> {
        let mut role = None;
        if let Some((fid, _)) = t.file {
            if let Some(gs) = self.file_grants.get(&fid) {
                role = self.max_grant(gs, grantees);
            }
        }
        let mut cur = Some(t.folder);
        while let Some(f) = cur {
            role = role.max(self.max_grant(&self.folder_grants[f as usize], grantees));
            cur = self.folders[f as usize].parent;
        }
        role
    }

    pub fn target_label(&self, t: Target) -> Option<Label> {
        match t.file {
            Some((_, own)) => own.or(self.folders[t.folder as usize].eff_label),
            None => self.folders[t.folder as usize].eff_label,
        }
    }

    /// Decision for one item without a full evaluation (O(depth)).
    pub fn item_dec(&self, s: &Subject, t: Target) -> Dec {
        let role = self.path_role(&s.grantees, t);
        self.decide(s, role, self.target_label(t), t.folder)
    }

    /// Target for an item id known to the snapshot (folders and single-file cells).
    pub fn target_of(&self, id: Uuid) -> Option<Target> {
        if let Some(&f) = self.folder_idx.get(&id) {
            return Some(Target { folder: f, file: None });
        }
        let &ci = self.file_cell.get(&id)?;
        let c = &self.cells[ci as usize];
        Some(Target { folder: c.folder, file: Some((id, c.own)) })
    }

    /// Strongest, nearest grant for the grantees on the path. Ties prefer the subject's own grant.
    pub fn best_grant(&self, grantees: &[Uuid], t: Target) -> Option<(&GrantRec, u32)> {
        let mut cands: Vec<(u32, u32)> = Vec::new();
        let mut dist = 0u32;
        if let Some((fid, _)) = t.file {
            cands.extend(self.file_grants.get(&fid).into_iter().flatten().map(|&gi| (gi, 0)));
            dist = 1;
        }
        let mut cur = Some(t.folder);
        while let Some(f) = cur {
            cands.extend(self.folder_grants[f as usize].iter().map(|&gi| (gi, dist)));
            dist += 1;
            cur = self.folders[f as usize].parent;
        }
        let own = grantees.first().copied().unwrap_or_default();
        cands
            .into_iter()
            .map(|(gi, d)| (&self.grants[gi as usize], d))
            .filter(|(g, _)| grantees.contains(&g.principal))
            .max_by_key(|(g, d)| (g.role, std::cmp::Reverse(*d), g.principal == own))
    }

    /// Principals (users, groups, agents) that reach an item. Used for `access_count`.
    pub fn access_count(&self, t: Target) -> i64 {
        let mut holders: Vec<Uuid> = Vec::new();
        let mut push_grants = |idxs: &[u32]| {
            for &gi in idxs {
                let p = self.grants[gi as usize].principal;
                if !holders.contains(&p) {
                    holders.push(p);
                }
            }
        };
        if let Some((fid, _)) = t.file {
            if let Some(gs) = self.file_grants.get(&fid) {
                push_grants(gs);
            }
        }
        let mut cur = Some(t.folder);
        while let Some(f) = cur {
            push_grants(&self.folder_grants[f as usize]);
            cur = self.folders[f as usize].parent;
        }
        let mut candidates: Vec<Uuid> = Vec::new();
        for h in &holders {
            if !candidates.contains(h) {
                candidates.push(*h);
            }
            for m in self.group_members.get(h).into_iter().flatten() {
                if !candidates.contains(m) {
                    candidates.push(*m);
                }
            }
        }
        let mut count = 0i64;
        let mut reached_users: Vec<Uuid> = Vec::new();
        for c in &candidates {
            if let Some(s) = self.subject(*c) {
                if self.item_dec(&s, t).reached {
                    count += 1;
                    if matches!(s.kind, SubjectKind::User { .. }) {
                        reached_users.push(*c);
                    }
                }
            }
        }
        for (aid, p) in &self.principals {
            if p.kind == PrincipalKind::Agent && p.owner.is_some_and(|o| reached_users.contains(&o)) {
                if let Some(s) = self.subject(*aid) {
                    if self.item_dec(&s, t).reached {
                        count += 1;
                    }
                }
            }
        }
        count
    }

    /// Link status at read time: revoked, expired, blocked (label rule), or active.
    pub fn link_status(&self, item: Uuid, expires_at: Option<DateTime<Utc>>, revoked: bool, now: DateTime<Utc>) -> (&'static str, Option<Block>) {
        if revoked {
            return ("revoked", None);
        }
        if expires_at.is_some_and(|e| e <= now) {
            return ("expired", None);
        }
        let label = self.target_of(item).and_then(|t| self.target_label(t));
        if self.rule(label).is_some_and(|r| r.links == Effect::Block) {
            return ("blocked", Some(block_of(BlockReason::LabelBlocksLinks, label)));
        }
        ("active", None)
    }

    /// Child folder tiles of a level (None = top-level folders of every source) and the folders whose
    /// direct files form a `files_here` tile.
    pub fn level(&self, folder: Option<u32>) -> (Vec<u32>, Vec<u32>) {
        match folder {
            Some(f) => {
                let here = if self.direct_cells(f).is_empty() { vec![] } else { vec![f] };
                (self.folders[f as usize].children.clone(), here)
            }
            None => {
                let mut kids = Vec::new();
                let mut here = Vec::new();
                for &r in &self.roots {
                    kids.extend(self.folders[r as usize].children.iter().copied());
                    if !self.direct_cells(r).is_empty() {
                        here.push(r);
                    }
                }
                (kids, here)
            }
        }
    }

    /// Cell range of a level: one folder's subtree, or everything.
    pub fn level_cells(&self, folder: Option<u32>) -> Range<usize> {
        match folder {
            Some(f) => self.subtree_cells(f),
            None => 0..self.cells.len(),
        }
    }

    /// Search classes per cell / folder: 0 reachable, 1 owner_lacks_access (or no access),
    /// 2 outside_agent_scope, 3 label_blocks_agents.
    pub fn classify(&self, s: &Subject, ev: &Eval) -> SearchClasses {
        let class = |d: &Dec| -> i32 {
            if d.reached {
                0
            } else {
                match d.block {
                    Some(BlockReason::OutsideAgentScope) => 2,
                    Some(BlockReason::LabelBlocksAgents) => 3,
                    _ => 1,
                }
            }
        };
        let mut out = SearchClasses::default();
        for (i, c) in self.cells.iter().enumerate() {
            let k = class(&ev.cells[i]);
            match c.file {
                Some(fid) => {
                    out.file_id.push(fid);
                    out.file_class.push(k);
                }
                None => {
                    out.bucket_folder.push(self.folders[c.folder as usize].id);
                    out.bucket_own.push(label_key(c.own).to_string());
                    out.bucket_class.push(k);
                }
            }
        }
        for (i, f) in self.folders.iter().enumerate() {
            let d = self.decide(s, ev.roles[i], f.eff_label, i as u32);
            out.folder_id.push(f.id);
            out.folder_class.push(class(&d));
        }
        out
    }
}

#[derive(Debug, Default)]
pub struct SearchClasses {
    pub bucket_folder: Vec<Uuid>,
    pub bucket_own: Vec<String>,
    pub bucket_class: Vec<i32>,
    pub file_id: Vec<Uuid>,
    pub file_class: Vec<i32>,
    pub folder_id: Vec<Uuid>,
    pub folder_class: Vec<i32>,
}

#[cfg(test)]
pub(crate) mod testkit {
    //! Builds snapshots in memory for engine unit tests.
    use super::*;

    pub struct Kit {
        pub snap: Snapshot,
    }

    impl Kit {
        /// Tree: root / {Finance(confidential) / Close, Public(public), Eng}.
        pub fn new() -> Kit {
            let mut snap = Snapshot {
                policy_version: 1,
                folders: vec![],
                folder_idx: HashMap::new(),
                roots: vec![0],
                cells: vec![],
                cell_start: vec![],
                file_cell: HashMap::new(),
                file_names: HashMap::new(),
                grants: vec![],
                folder_grants: vec![],
                file_grants: HashMap::new(),
                principals: HashMap::new(),
                user_groups: HashMap::new(),
                group_members: HashMap::new(),
                agent_scopes: HashMap::new(),
                rules: [
                    RuleRec { external: Effect::Allow, agents: Effect::Allow, links: Effect::Allow },
                    RuleRec { external: Effect::Allow, agents: Effect::Allow, links: Effect::Allow },
                    RuleRec { external: Effect::Block, agents: Effect::Allow, links: Effect::Block },
                    RuleRec { external: Effect::Block, agents: Effect::Block, links: Effect::Block },
                ],
                links: vec![],
            };
            // (name, parent, own label, end)
            let spec: [(&str, Option<u32>, Option<Label>, u32); 5] = [
                ("root", None, None, 5),
                ("Finance", Some(0), Some(Label::Confidential), 3),
                ("Close", Some(1), None, 3),
                ("Public", Some(0), Some(Label::Public), 4),
                ("Eng", Some(0), Some(Label::Internal), 5),
            ];
            for (i, (name, parent, own, end)) in spec.iter().enumerate() {
                let id = Uuid::new_v4();
                let path = match parent {
                    None => "/".to_string(),
                    Some(p) => crate::util::child_path(&snap.folders[*p as usize].path, name),
                };
                snap.folder_idx.insert(id, i as u32);
                snap.folders.push(Folder {
                    id,
                    parent: *parent,
                    source_id: Uuid::nil(),
                    name: name.to_string(),
                    key: String::new(),
                    path,
                    own_label: *own,
                    eff_label: None,
                    label_from: None,
                    end: *end,
                    children: vec![],
                });
                if let Some(p) = parent {
                    snap.folders[*p as usize].children.push(i as u32);
                }
            }
            snap.recompute_labels();
            // cells: Finance 10, Close 20 (+1 restricted), Public 5, Eng 30
            let cells = [(1u32, None, 10u64), (2, None, 20), (2, Some(Label::Restricted), 1), (3, None, 5), (4, None, 30)];
            for (f, own, n) in cells {
                snap.cells.push(Cell { folder: f, own, count: n, file: None });
            }
            snap.cell_start = vec![0, 0, 1, 3, 4, 5];
            snap.reindex_grants();
            Kit { snap }
        }

        pub fn folder(&self, name: &str) -> Uuid {
            self.snap.folders.iter().find(|f| f.name == name).map(|f| f.id).unwrap_or_default()
        }

        pub fn user(&mut self, name: &str, external: bool) -> Uuid {
            let id = Uuid::new_v4();
            self.snap.principals.insert(
                id,
                PInfo { kind: PrincipalKind::User, name: name.into(), external, is_admin: false, email: None, organization: None, owner: None },
            );
            id
        }

        pub fn group(&mut self, name: &str, members: &[Uuid]) -> Uuid {
            let id = Uuid::new_v4();
            self.snap.principals.insert(
                id,
                PInfo { kind: PrincipalKind::Group, name: name.into(), external: false, is_admin: false, email: None, organization: None, owner: None },
            );
            self.snap.group_members.insert(id, members.to_vec());
            for m in members {
                self.snap.user_groups.entry(*m).or_default().push(id);
            }
            id
        }

        pub fn agent(&mut self, name: &str, owner: Uuid, scope: &[Uuid]) -> Uuid {
            let id = Uuid::new_v4();
            self.snap.principals.insert(
                id,
                PInfo { kind: PrincipalKind::Agent, name: name.into(), external: false, is_admin: false, email: None, organization: None, owner: Some(owner) },
            );
            self.snap.agent_scopes.insert(id, scope.to_vec());
            id
        }

        pub fn grant(&mut self, principal: Uuid, item: Uuid, role: Role) -> Uuid {
            let kind = self.snap.principals[&principal].kind;
            let id = Uuid::new_v4();
            self.snap.grants.push(GrantRec { id, principal, principal_kind: kind, item, role });
            self.snap.reindex_grants();
            id
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testkit::Kit;
    use super::*;

    #[test]
    fn waterfall_strongest_wins_and_labels_inherit() {
        let mut k = Kit::new();
        let u = k.user("Ann", false);
        let g = k.group("Fin", &[u]);
        let root = k.folder("root");
        let fin = k.folder("Finance");
        k.grant(u, root, Role::Viewer);
        k.grant(g, fin, Role::Editor);
        let s = k.snap.subject(u).unwrap();
        let ev = k.snap.evaluate(&s);
        assert_eq!(ev.roles[2], Some(Role::Editor)); // Close inherits Editor from Finance via group
        assert_eq!(ev.roles[3], Some(Role::Viewer));
        let st = k.snap.stats(&ev, 0..k.snap.cells.len());
        assert_eq!(st.total, 66);
        assert_eq!(st.reached, 66);
        assert_eq!(k.snap.folders[2].eff_label, Some(Label::Confidential));
        assert_eq!(st.reached_by[Label::Restricted.idx()], 1);
    }

    #[test]
    fn guests_blocked_by_confidential_and_groups_partially() {
        let mut k = Kit::new();
        let guest = k.user("Maya", true);
        let staff = k.user("Sam", false);
        let contractors = k.group("Contractors", &[guest, staff]);
        let root = k.folder("root");
        k.grant(contractors, root, Role::Viewer);
        let sg = k.snap.subject(guest).unwrap();
        let ev = k.snap.evaluate(&sg);
        let st = k.snap.stats(&ev, 0..k.snap.cells.len());
        assert_eq!(st.reached, 35); // Public + Eng
        assert_eq!(st.blocked, 31); // Finance(10) + Close(20) + restricted file(1)
        let sgrp = k.snap.subject(contractors).unwrap();
        let ev = k.snap.evaluate(&sgrp);
        let st = k.snap.stats(&ev, 0..k.snap.cells.len());
        assert_eq!(st.reached, 66, "internal member reaches everything");
        assert_eq!(st.blocked, 31, "guest member is blocked on confidential/restricted");
    }

    #[test]
    fn agent_is_owner_reach_intersect_scope_minus_rules() {
        let mut k = Kit::new();
        let owner = k.user("Priya", false);
        let root = k.folder("root");
        let fin = k.folder("Finance");
        let public = k.folder("Public");
        k.grant(owner, fin, Role::Viewer);
        k.grant(owner, public, Role::Viewer);
        let a = k.agent("Bot", owner, &[fin, k.folder("Eng")]);
        let s = k.snap.subject(a).unwrap();
        let ev = k.snap.evaluate(&s);
        let classes = k.snap.classify(&s, &ev);
        // Finance 10 + Close 20 confidential are reachable (agents allowed); restricted file blocked by rule.
        let st = k.snap.stats(&ev, 0..k.snap.cells.len());
        assert_eq!(st.reached, 30);
        assert_eq!(st.blocked_by.get(&(BlockReason::LabelBlocksAgents, Some(Label::Restricted))), Some(&1));
        // Public: owner reaches, outside scope; Eng: in scope, owner lacks access.
        let pub_cell = k.snap.direct_cells(3).start;
        assert_eq!(ev.cells[pub_cell].block, Some(BlockReason::OutsideAgentScope));
        let eng_cell = k.snap.direct_cells(4).start;
        assert_eq!(ev.cells[eng_cell].block, Some(BlockReason::OwnerLacksAccess));
        assert_eq!(classes.bucket_class.iter().filter(|&&c| c == 0).count(), 2);
        let _ = root;
    }
}
