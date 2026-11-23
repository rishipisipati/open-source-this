//! Read-side views over a snapshot: reach summary + exposures, trace, access list.

use chrono::Utc;
use uuid::Uuid;

use super::*;
use crate::dto::{self, BlockCount, Decision, Exposure, ItemRef, ItemRefKind, ReachTile, ReachTotals, TraceStep};
use crate::util::reach_pct;

pub struct AccessRow {
    pub principal: Uuid,
    pub role: Option<Role>,
    pub source: &'static str,
    pub why: String,
    pub granted_on: Option<Uuid>,
    pub grant_id: Option<Uuid>,
    pub block: Option<Block>,
}

pub fn blocked_list(st: &Stats) -> Vec<BlockCount> {
    st.blocked_by.iter().map(|(&(reason, label), &n)| BlockCount { reason, label, count: n as i64 }).collect()
}

fn is_sensitive(l: Option<Label>) -> bool {
    l.is_some_and(Label::is_sensitive)
}

impl Snapshot {
    pub fn item_ref(&self, id: Uuid) -> ItemRef {
        ItemRef { id, path: self.item_path(id).unwrap_or_else(|| "/".into()) }
    }

    pub fn decision_dto(&self, d: &Dec, label: Option<Label>) -> Decision {
        Decision { reached: d.reached, role: d.effective_role(), blocked: d.block.map(|r| block_of(r, label)) }
    }

    pub fn totals(&self, st: &Stats) -> ReachTotals {
        ReachTotals {
            total_files: st.total as i64,
            reached_files: st.reached as i64,
            reach_pct: reach_pct(st.reached, st.total),
            reached_by_label: dto::LabelCounts::from_array(st.reached_by),
            blocked_files: st.blocked as i64,
            blocked: blocked_list(st),
        }
    }

    /// Tiles of a level for an evaluated subject, largest first.
    pub fn tiles(&self, ev: &Eval, level: Option<u32>) -> Vec<(ReachTile, Stats)> {
        let (kids, here) = self.level(level);
        let mut tiles: Vec<(ReachTile, Stats)> = Vec::new();
        for f in kids {
            let st = self.stats(ev, self.subtree_cells(f));
            let fo = &self.folders[f as usize];
            tiles.push((self.tile(fo, "folder", !fo.children.is_empty(), &st), st));
        }
        for f in here {
            let st = self.stats(ev, self.direct_cells(f));
            let fo = &self.folders[f as usize];
            tiles.push((self.tile(fo, "files_here", false, &st), st));
        }
        tiles.sort_by(|a, b| b.1.total.cmp(&a.1.total).then_with(|| a.0.name.to_lowercase().cmp(&b.0.name.to_lowercase())));
        tiles
    }

    fn tile(&self, fo: &Folder, kind: &str, has_children: bool, st: &Stats) -> ReachTile {
        ReachTile {
            folder_id: fo.id,
            kind: kind.into(),
            name: if kind == "files_here" { format!("Files in {}", fo.name) } else { fo.name.clone() },
            path: fo.path.clone(),
            label: fo.eff_label,
            has_children,
            file_count: st.total as i64,
            reached_files: st.reached as i64,
            reach_pct: reach_pct(st.reached, st.total),
            blocked_files: st.blocked as i64,
            blocked: blocked_list(st),
        }
    }

    fn exposed_kind(&self, s: &Subject, d: &Dec, label: Option<Label>) -> Option<&'static str> {
        if !is_sensitive(label) {
            return None;
        }
        match &s.kind {
            SubjectKind::User { external: true } if d.reached => Some("guest"),
            SubjectKind::Group { has_guest: true, .. }
                if d.role.is_some() && self.rule(label).is_some_and(|r| r.external == Effect::Allow) =>
            {
                Some("guest")
            }
            SubjectKind::Agent { .. } if d.reached => Some("agent"),
            _ => None,
        }
    }

    /// Exposures: Confidential/Restricted content the subject reaches through a guest, agent or active
    /// link path, aggregated at the highest such item. Returns (total count, first 50).
    pub fn exposures(&self, s: &Subject, ev: &Eval, level: Option<u32>) -> (i64, Vec<Exposure>) {
        let (start, end) = match level {
            Some(f) => (f as usize, self.folders[f as usize].end as usize),
            None => (0, self.folders.len()),
        };
        let who = self.display(s.id);
        let mut out: Vec<Exposure> = Vec::new();
        let mut i = start;
        while i < end {
            let fo = &self.folders[i];
            if is_sensitive(fo.eff_label) {
                let mut n = 0u64;
                let mut kind = None;
                for ci in self.subtree_cells(i as u32) {
                    let c = &self.cells[ci];
                    if let Some(k) = self.exposed_kind(s, &ev.cells[ci], self.cell_label(c)) {
                        n += c.count;
                        kind = Some(k);
                    }
                }
                if let (Some(k), Some(l)) = (kind, fo.eff_label) {
                    out.push(self.exposure(fo.id, ItemKind::Folder, l, n, k, &who));
                }
                i = fo.end as usize;
                continue;
            }
            for ci in self.direct_cells(i as u32) {
                let c = &self.cells[ci];
                if let (Some(k), Some(l)) = (self.exposed_kind(s, &ev.cells[ci], c.own), c.own) {
                    match c.file {
                        Some(fid) => out.push(self.exposure(fid, ItemKind::File, l, 1, k, &who)),
                        None => out.push(self.exposure(fo.id, ItemKind::Folder, l, c.count, k, &who)),
                    }
                }
            }
            i += 1;
        }
        let now = Utc::now();
        for link in &self.links {
            let Some(t) = self.target_of(link.item) else { continue };
            if (t.folder as usize) < start || (t.folder as usize) >= end {
                continue;
            }
            let label = self.target_label(t);
            let Some(l) = label.filter(|l| l.is_sensitive()) else { continue };
            if self.link_status(link.item, link.expires_at, false, now).0 != "active" {
                continue;
            }
            if self.path_role(&s.grantees, t).is_none() {
                continue;
            }
            let (kind, n) = match t.file {
                Some(_) => (ItemKind::File, 1),
                None => (ItemKind::Folder, self.subtree_file_count(t.folder)),
            };
            let access = match link.access {
                LinkAccess::Org => "organization",
                LinkAccess::Anyone => "anyone",
            };
            let path = self.item_path(link.item).unwrap_or_default();
            out.push(Exposure {
                item: ItemRefKind { id: link.item, path: path.clone(), kind, label },
                label: l,
                file_count: n as i64,
                path_kind: "link".into(),
                detail: format!("Active {access} link on {path} ({} {})", n, l.title()),
            });
        }
        let total = out.len() as i64;
        out.truncate(50);
        (total, out)
    }

    fn exposure(&self, id: Uuid, kind: ItemKind, label: Label, n: u64, path_kind: &str, who: &str) -> Exposure {
        let path = self.item_path(id).unwrap_or_default();
        let detail = match path_kind {
            "guest" => format!("Guests reach {n} {} files in {path}", label.title()),
            _ => format!("{who} reaches {n} {} files in {path}", label.title()),
        };
        Exposure {
            item: ItemRefKind { id, path, kind, label: Some(label) },
            label,
            file_count: n as i64,
            path_kind: path_kind.into(),
            detail,
        }
    }

    fn scope_paths(&self, agent: Uuid) -> String {
        let paths: Vec<String> = self.agent_scopes.get(&agent).into_iter().flatten().filter_map(|f| self.item_path(*f)).collect();
        if paths.is_empty() {
            "no folders".into()
        } else {
            paths.join(", ")
        }
    }

    /// Ordered trace steps and the decision for (subject, item).
    pub fn trace(&self, s: &Subject, t: Target, item_path: &str) -> (Vec<TraceStep>, Decision) {
        let mut steps = Vec::new();
        let name = self.display(s.id);
        let step = |kind: &str, title: &str, detail: String, blocked: bool| TraceStep {
            kind: kind.into(),
            title: title.into(),
            detail,
            item: None,
            role: None,
            label: None,
            blocked,
        };
        let mut member = s.id;
        if let SubjectKind::Agent { owner, .. } = &s.kind {
            member = *owner;
            steps.push(step("owner", "Owner", format!("{name} acts with the access of its owner {}", self.display(*owner)), false));
        }
        let dec = self.item_dec(s, t);
        let label = self.target_label(t);
        match self.best_grant(&s.grantees, t) {
            Some((g, dist)) => {
                let gpath = self.item_path(g.item).unwrap_or_default();
                let via_group = g.principal != member && g.principal_kind == PrincipalKind::Group;
                if via_group {
                    steps.push(step(
                        "membership",
                        "Membership",
                        format!("{} is a member of {}", self.display(member), self.display(g.principal)),
                        false,
                    ));
                }
                let mut detail = format!("{} has {} on {gpath}", self.display(g.principal), g.role.title());
                if via_group {
                    detail.push_str(&format!(" ({} is a member)", self.display(member)));
                }
                let mut gs = step("grant", "Grant", detail, false);
                gs.item = Some(ItemRef { id: g.item, path: gpath.clone() });
                gs.role = Some(g.role);
                steps.push(gs);
                if dist > 0 {
                    let mut is = step("inherited", "Inherited", format!("{item_path} inherits {} from {gpath}", g.role.title()), false);
                    is.item = Some(ItemRef { id: g.item, path: gpath });
                    is.role = Some(g.role);
                    steps.push(is);
                }
            }
            None => {
                let who = self.display(member);
                steps.push(step("grant", "Grant", format!("No grant gives {who} access to {item_path} or its parent folders"), true));
            }
        }
        if let Some(l) = label {
            let rule = self.rules[l.idx()];
            let deciding = dec.label_block().is_some();
            let detail = match &s.kind {
                SubjectKind::User { external: true } | SubjectKind::Group { has_guest: true, .. } => {
                    if rule.external == Effect::Block {
                        let mut d = format!("{} blocks external guests", l.title());
                        if matches!(s.kind, SubjectKind::Group { .. }) {
                            d.push_str(" (applies to its guest members)");
                        }
                        d
                    } else {
                        format!("{} allows external guests", l.title())
                    }
                }
                SubjectKind::Agent { .. } => {
                    if rule.agents == Effect::Block {
                        format!("{} blocks AI agents", l.title())
                    } else {
                        format!("{} allows AI agents", l.title())
                    }
                }
                _ => format!("{} rules do not restrict internal members", l.title()),
            };
            let mut ls = step("label_rule", "Label rule", detail, deciding);
            ls.label = Some(l);
            steps.push(ls);
        }
        if let SubjectKind::Agent { .. } = &s.kind {
            let outside = dec.block == Some(BlockReason::OutsideAgentScope);
            let scope = self.scope_paths(s.id);
            let detail = if outside { format!("Outside the agent scope ({scope})") } else { format!("Inside the agent scope ({scope})") };
            steps.push(step("agent_scope", "Agent scope", detail, outside));
        }
        let (title, detail) = match (dec.reached, dec.block, dec.effective_role()) {
            (true, Some(r), Some(role)) => (
                format!("{} access", role.title()),
                format!("Internal members reach it as {}; guest members are blocked ({})", role.title(), r.detail(label)),
            ),
            (true, _, Some(role)) => (format!("{} access", role.title()), format!("Reaches {item_path} as {}", role.title())),
            (_, Some(BlockReason::OwnerLacksAccess), _) => ("No access".into(), BlockReason::OwnerLacksAccess.detail(label)),
            (_, Some(BlockReason::OutsideAgentScope), _) => ("No access".into(), BlockReason::OutsideAgentScope.detail(label)),
            (_, Some(_), _) => ("No access".into(), format!("Blocked by {} rule", label.map(Label::title).unwrap_or("label"))),
            _ => ("No access".into(), "No grant covers this item".into()),
        };
        let mut rs = step("result", &title, detail, !dec.reached);
        rs.role = dec.effective_role();
        steps.push(rs);
        (steps, self.decision_dto(&dec, label))
    }

    /// One row per principal that reaches (or is blocked from) an item, strongest first, blocked last.
    pub fn access_list(&self, item_id: Uuid, t: Target) -> Vec<AccessRow> {
        let mut holders: Vec<Uuid> = Vec::new();
        let add = |p: Uuid, v: &mut Vec<Uuid>| {
            if !v.contains(&p) {
                v.push(p);
            }
        };
        if let Some((fid, _)) = t.file {
            for &gi in self.file_grants.get(&fid).into_iter().flatten() {
                add(self.grants[gi as usize].principal, &mut holders);
            }
        }
        let mut cur = Some(t.folder);
        while let Some(f) = cur {
            for &gi in &self.folder_grants[f as usize] {
                add(self.grants[gi as usize].principal, &mut holders);
            }
            cur = self.folders[f as usize].parent;
        }
        let mut candidates: Vec<Uuid> = Vec::new();
        for h in &holders {
            add(*h, &mut candidates);
            for m in self.group_members.get(h).into_iter().flatten() {
                add(*m, &mut candidates);
            }
        }
        let users: Vec<Uuid> = candidates.clone();
        let mut agents: Vec<Uuid> = self
            .principals
            .iter()
            .filter(|(_, p)| p.kind == PrincipalKind::Agent && p.owner.is_some_and(|o| users.contains(&o)))
            .map(|(id, _)| *id)
            .collect();
        agents.sort();
        candidates.extend(agents);
        let label = self.target_label(t);
        let mut rows = Vec::new();
        for c in candidates {
            let Some(s) = self.subject(c) else { continue };
            let dec = self.item_dec(&s, t);
            if dec.role.is_none() {
                continue;
            }
            let Some((g, dist)) = self.best_grant(&s.grantees, t) else { continue };
            let gpath = self.item_path(g.item).unwrap_or_default();
            let role = g.role.title();
            let (source, why) = match &s.kind {
                SubjectKind::Agent { owner, .. } => (
                    "agent_owner",
                    format!("{role} through owner {}, scope {}", self.display(*owner), self.scope_paths(c)),
                ),
                _ if g.principal == c && dist == 0 => ("direct", format!("{role}, granted directly on this item")),
                _ if g.principal == c => ("inherited", format!("{role}, inherited from {gpath}")),
                _ => ("group", format!("{role} via group {}, granted on {gpath}", self.display(g.principal))),
            };
            let grant_id = self.grants.iter().find(|x| x.principal == c && x.item == item_id).map(|x| x.id);
            rows.push(AccessRow {
                principal: c,
                role: dec.effective_role(),
                source,
                why,
                granted_on: Some(g.item),
                grant_id,
                block: dec.block.map(|r| block_of(r, label)),
            });
        }
        rows.sort_by(|a, b| {
            let blocked_last = a.role.is_none().cmp(&b.role.is_none());
            blocked_last.then(b.role.cmp(&a.role)).then_with(|| self.display(a.principal).to_lowercase().cmp(&self.display(b.principal).to_lowercase()))
        });
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit::Kit;
    use super::*;

    #[test]
    fn trace_shows_group_grant_inheritance_and_rule_block() {
        let mut k = Kit::new();
        let guest = k.user("Maya", true);
        let g = k.group("Contractors", &[guest]);
        let fin = k.folder("Finance");
        k.grant(g, fin, Role::Viewer);
        let s = k.snap.subject(guest).unwrap();
        let t = Target { folder: 2, file: None };
        let (steps, res) = k.snap.trace(&s, t, "/Finance/Close");
        let kinds: Vec<&str> = steps.iter().map(|s| s.kind.as_str()).collect();
        assert_eq!(kinds, ["membership", "grant", "inherited", "label_rule", "result"]);
        assert!(!res.reached);
        assert_eq!(res.blocked.unwrap().reason, BlockReason::LabelBlocksExternal);
        assert!(steps[3].blocked && steps[4].blocked);
    }

    #[test]
    fn access_list_rows_and_exposures() {
        let mut k = Kit::new();
        let ann = k.user("Ann", false);
        let guest = k.user("Maya", true);
        let g = k.group("Contractors", &[guest, ann]);
        let root = k.folder("root");
        let fin = k.folder("Finance");
        let gid = k.grant(ann, fin, Role::Manager);
        k.grant(g, root, Role::Viewer);
        let bot = k.agent("Bot", ann, &[fin]);
        let rows = k.snap.access_list(fin, Target { folder: 1, file: None });
        let by = |id: Uuid| rows.iter().find(|r| r.principal == id).unwrap();
        assert_eq!(by(ann).source, "direct");
        assert_eq!(by(ann).grant_id, Some(gid));
        assert_eq!(by(guest).source, "group");
        assert!(by(guest).role.is_none() && by(guest).block.is_some());
        assert_eq!(by(bot).source, "agent_owner");
        assert_eq!(rows.last().unwrap().principal, guest, "blocked rows last");
        // Opening Confidential to guests creates a guest exposure for the group.
        k.snap.rules[Label::Confidential.idx()].external = Effect::Allow;
        let s = k.snap.subject(g).unwrap();
        let ev = k.snap.evaluate(&s);
        let (n, ex) = k.snap.exposures(&s, &ev, None);
        assert_eq!(n, 1);
        assert_eq!(ex[0].path_kind, "guest");
        assert_eq!(ex[0].file_count, 30); // Finance 10 + Close 20 (the restricted file stays blocked)
    }
}
