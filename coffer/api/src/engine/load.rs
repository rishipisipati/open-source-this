//! Loads a [`Snapshot`] in one REPEATABLE READ read-only transaction.

use std::collections::HashMap;

use sqlx::PgPool;
use uuid::Uuid;

use super::*;
use crate::error::ApiResult;

struct FolderRow {
    id: Uuid,
    parent_id: Option<Uuid>,
    source_id: Uuid,
    name: String,
    key: String,
    label: Option<Label>,
}

impl Snapshot {
    /// Loads the snapshot. `extra_split` files become single-file cells (preview targets).
    pub async fn load(db: &PgPool, extra_split: &[Uuid]) -> ApiResult<Snapshot> {
        let mut tx = db.begin().await?;
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY").execute(&mut *tx).await?;

        let policy_version = sqlx::query_scalar!("SELECT policy_version FROM org_state").fetch_one(&mut *tx).await?;

        let rows = sqlx::query_as!(
            FolderRow,
            r#"SELECT id, parent_id, source_id, name, key, label AS "label: Label"
               FROM items WHERE kind = 'folder' AND deleted_at IS NULL"#
        )
        .fetch_all(&mut *tx)
        .await?;

        let agg = sqlx::query!(
            r#"SELECT parent_id AS "parent_id!", label AS "label: Label", count(*) AS "n!"
               FROM items WHERE kind = 'file' AND deleted_at IS NULL
               GROUP BY 1, 2"#
        )
        .fetch_all(&mut *tx)
        .await?;

        let split = sqlx::query!(
            r#"SELECT i.id, i.parent_id AS "parent_id!", i.name, i.label AS "label: Label"
               FROM items i
               WHERE i.kind = 'file' AND i.deleted_at IS NULL AND i.id IN (
                   SELECT item_id FROM grants
                   UNION SELECT item_id FROM share_links WHERE revoked_at IS NULL
                   UNION SELECT unnest($1::uuid[]))"#,
            extra_split
        )
        .fetch_all(&mut *tx)
        .await?;

        let grants = sqlx::query!(
            r#"SELECT g.id, g.principal_id, g.principal_kind AS "principal_kind: PrincipalKind", g.item_id,
                      g.role AS "role: Role"
               FROM grants g JOIN items i ON i.id = g.item_id AND i.deleted_at IS NULL"#
        )
        .fetch_all(&mut *tx)
        .await?;

        let users = sqlx::query!(
            r#"SELECT p.id, p.name, u.email, u.is_external, u.is_admin, u.organization
               FROM principals p JOIN users u ON u.principal_id = p.id"#
        )
        .fetch_all(&mut *tx)
        .await?;
        let groups = sqlx::query!(r#"SELECT p.id, p.name FROM principals p JOIN groups g ON g.principal_id = p.id"#)
            .fetch_all(&mut *tx)
            .await?;
        let agents = sqlx::query!(r#"SELECT p.id, p.name, a.owner_id FROM principals p JOIN agents a ON a.principal_id = p.id"#)
            .fetch_all(&mut *tx)
            .await?;
        let members = sqlx::query!("SELECT group_id, user_id FROM group_members").fetch_all(&mut *tx).await?;
        let scopes = sqlx::query!("SELECT agent_id, folder_id FROM agent_scopes").fetch_all(&mut *tx).await?;
        let rules = sqlx::query!(
            r#"SELECT label AS "label: Label", external_access AS "external_access: Effect",
                      agent_access AS "agent_access: Effect", share_links AS "share_links: Effect"
               FROM label_rules"#
        )
        .fetch_all(&mut *tx)
        .await?;
        let links = sqlx::query!(
            r#"SELECT l.id, l.item_id, l.access AS "access: LinkAccess", l.expires_at
               FROM share_links l JOIN items i ON i.id = l.item_id AND i.deleted_at IS NULL
               WHERE l.revoked_at IS NULL"#
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        let mut snap = build_tree(policy_version, rows);

        // Cells: buckets per (folder, own label) minus split files; single-file cells after them.
        let mut split_by: HashMap<(u32, Option<Label>), u64> = HashMap::new();
        let mut singles: Vec<(u32, Option<Label>, Uuid, String)> = Vec::new();
        for s in split {
            if let Some(&f) = snap.folder_idx.get(&s.parent_id) {
                *split_by.entry((f, s.label)).or_default() += 1;
                singles.push((f, s.label, s.id, s.name));
            }
        }
        let mut buckets: Vec<(u32, Option<Label>, u64)> = agg
            .into_iter()
            .filter_map(|r| {
                let f = *snap.folder_idx.get(&r.parent_id)?;
                let n = (r.n.max(0) as u64).saturating_sub(split_by.get(&(f, r.label)).copied().unwrap_or(0));
                (n > 0).then_some((f, r.label, n))
            })
            .collect();
        buckets.sort_by_key(|b| (b.0, label_slot(b.1)));
        singles.sort_by_key(|a| (a.0, a.3.to_lowercase()));
        let mut cells = Vec::with_capacity(buckets.len() + singles.len());
        let (mut bi, mut si) = (0, 0);
        let mut cell_start = vec![0u32; snap.folders.len() + 1];
        for f in 0..snap.folders.len() as u32 {
            cell_start[f as usize] = cells.len() as u32;
            while bi < buckets.len() && buckets[bi].0 == f {
                cells.push(Cell { folder: f, own: buckets[bi].1, count: buckets[bi].2, file: None });
                bi += 1;
            }
            while si < singles.len() && singles[si].0 == f {
                let (_, own, id, ref name) = singles[si];
                snap.file_cell.insert(id, cells.len() as u32);
                snap.file_names.insert(id, name.clone());
                cells.push(Cell { folder: f, own, count: 1, file: Some(id) });
                si += 1;
            }
        }
        cell_start[snap.folders.len()] = cells.len() as u32;
        snap.cells = cells;
        snap.cell_start = cell_start;

        snap.grants = grants
            .into_iter()
            .map(|g| GrantRec { id: g.id, principal: g.principal_id, principal_kind: g.principal_kind, item: g.item_id, role: g.role })
            .collect();
        snap.reindex_grants();

        for u in users {
            snap.principals.insert(
                u.id,
                PInfo {
                    kind: PrincipalKind::User,
                    name: u.name,
                    external: u.is_external,
                    is_admin: u.is_admin,
                    email: Some(u.email),
                    organization: u.organization,
                    owner: None,
                },
            );
        }
        for g in groups {
            snap.principals.insert(
                g.id,
                PInfo { kind: PrincipalKind::Group, name: g.name, external: false, is_admin: false, email: None, organization: None, owner: None },
            );
        }
        for a in agents {
            snap.principals.insert(
                a.id,
                PInfo { kind: PrincipalKind::Agent, name: a.name, external: false, is_admin: false, email: None, organization: None, owner: Some(a.owner_id) },
            );
        }
        for m in members {
            snap.group_members.entry(m.group_id).or_default().push(m.user_id);
            snap.user_groups.entry(m.user_id).or_default().push(m.group_id);
        }
        for s in scopes {
            snap.agent_scopes.entry(s.agent_id).or_default().push(s.folder_id);
        }
        for r in rules {
            snap.rules[r.label.idx()] = RuleRec { external: r.external_access, agents: r.agent_access, links: r.share_links };
        }
        snap.links = links
            .into_iter()
            .map(|l| LinkRec { id: l.id, item: l.item_id, access: l.access, expires_at: l.expires_at })
            .collect();
        Ok(snap)
    }
}

/// Arranges folder rows in pre-order (children by case-insensitive name) and resolves labels and paths.
fn build_tree(policy_version: i64, rows: Vec<FolderRow>) -> Snapshot {
    let mut kids: HashMap<Uuid, Vec<usize>> = HashMap::new();
    let mut roots: Vec<usize> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        match r.parent_id {
            Some(p) => kids.entry(p).or_default().push(i),
            None => roots.push(i),
        }
    }
    let by_name = |v: &mut Vec<usize>| v.sort_by(|&a, &b| rows[a].name.to_lowercase().cmp(&rows[b].name.to_lowercase()).then(rows[a].id.cmp(&rows[b].id)));
    by_name(&mut roots);
    for v in kids.values_mut() {
        by_name(v);
    }
    let permissive = RuleRec { external: Effect::Allow, agents: Effect::Allow, links: Effect::Allow };
    let mut snap = Snapshot {
        policy_version,
        folders: Vec::with_capacity(rows.len()),
        folder_idx: HashMap::with_capacity(rows.len()),
        roots: Vec::new(),
        cells: Vec::new(),
        cell_start: Vec::new(),
        file_cell: HashMap::new(),
        file_names: HashMap::new(),
        grants: Vec::new(),
        folder_grants: Vec::new(),
        file_grants: HashMap::new(),
        principals: HashMap::new(),
        user_groups: HashMap::new(),
        group_members: HashMap::new(),
        agent_scopes: HashMap::new(),
        rules: [permissive; 4],
        links: Vec::new(),
    };
    // Iterative DFS: (row index, parent arena index). Post-visit markers close subtree ranges.
    enum Step {
        Enter(usize, Option<u32>),
        Exit(u32),
    }
    let mut stack: Vec<Step> = roots.iter().rev().map(|&r| Step::Enter(r, None)).collect();
    while let Some(step) = stack.pop() {
        match step {
            Step::Enter(ri, parent) => {
                let r = &rows[ri];
                let idx = snap.folders.len() as u32;
                let path = match parent {
                    None => "/".to_string(),
                    Some(p) => crate::util::child_path(&snap.folders[p as usize].path, &r.name),
                };
                snap.folders.push(Folder {
                    id: r.id,
                    parent,
                    source_id: r.source_id,
                    name: r.name.clone(),
                    key: r.key.clone(),
                    path,
                    own_label: r.label,
                    eff_label: None,
                    label_from: None,
                    end: idx + 1,
                    children: Vec::new(),
                });
                snap.folder_idx.insert(r.id, idx);
                match parent {
                    Some(p) => snap.folders[p as usize].children.push(idx),
                    None => snap.roots.push(idx),
                }
                stack.push(Step::Exit(idx));
                for &k in kids.get(&r.id).into_iter().flatten().rev() {
                    stack.push(Step::Enter(k, Some(idx)));
                }
            }
            Step::Exit(idx) => {
                snap.folders[idx as usize].end = snap.folders.len() as u32;
            }
        }
    }
    snap.recompute_labels();
    snap.folder_grants = vec![Vec::new(); snap.folders.len()];
    snap
}
