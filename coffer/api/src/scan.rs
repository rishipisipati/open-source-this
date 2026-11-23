//! Index-in-place scan: merge the sorted bucket listing with the live items of the source.
//! New keys are added (folders created from prefixes), changed etags are re-hashed and re-extracted,
//! missing keys are soft-deleted (`removed_from_source`). Batches commit every 1,000 keys.

use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::audit;
use crate::dto;
use crate::error::{is_unique_violation, ApiError, ApiResult};
use crate::state::AppState;
use crate::storage::{ObjectInfo, Storage, FOLDER_MARKER};
use crate::types::ScanStatus;
use crate::util::{extract_text, mime_for, preview_kind, TEXT_CAP};

const BATCH: usize = 1000;

#[derive(Debug, Default, Clone, Copy)]
pub struct Counts {
    pub added: i64,
    pub changed: i64,
    pub removed: i64,
}

/// Inserts the `scans` row (409 scan_in_progress when one is running).
pub async fn begin(state: &AppState, source_id: Uuid, triggered_by: Option<Uuid>) -> ApiResult<dto::Scan> {
    let r = sqlx::query!(
        r#"INSERT INTO scans (source_id, triggered_by) VALUES ($1, $2)
           RETURNING id, status AS "status: ScanStatus", started_at, finished_at, added, changed, removed, error"#,
        source_id,
        triggered_by
    )
    .fetch_one(&state.db)
    .await
    .map_err(|e| if is_unique_violation(&e, Some("scans_one_running_key")) { ApiError::ScanInProgress } else { e.into() })?;
    Ok(dto::Scan {
        id: r.id,
        status: r.status,
        started_at: r.started_at,
        finished_at: r.finished_at,
        added: r.added as i64,
        changed: r.changed as i64,
        removed: r.removed as i64,
        error: r.error,
    })
}

/// Runs a started scan to completion and records the outcome on its row (and in the audit log).
pub async fn run(state: &AppState, source_id: Uuid, scan_id: Uuid, actor: Option<(Uuid, String)>) -> ApiResult<Counts> {
    let result = scan(state, source_id, scan_id).await;
    let (status, err, counts) = match &result {
        Ok(c) => ("succeeded", None, *c),
        Err(e) => {
            tracing::warn!(?e, %source_id, "scan failed");
            ("failed", Some(e.code().to_string()), Counts::default())
        }
    };
    let error_text = err.map(|c| if c == "internal" { "The scan failed; see the API logs.".to_string() } else { c });
    sqlx::query!(
        "UPDATE scans SET status = $2::text::scan_status, finished_at = now(), error = $3 WHERE id = $1",
        scan_id,
        status,
        error_text
    )
    .execute(&state.db)
    .await?;
    let name = sqlx::query_scalar!("SELECT name FROM sources WHERE id = $1", source_id).fetch_one(&state.db).await?;
    audit::record(
        &state.db,
        audit::Event {
            actor_id: actor.as_ref().map(|a| a.0),
            actor_display: actor.as_ref().map(|a| a.1.as_str()),
            action: "source.scan",
            target_kind: "source",
            target_id: Some(source_id),
            target_display: &name,
            summary: match &result {
                Ok(c) => format!("Scanned {name}: {} added, {} changed, {} removed", c.added, c.changed, c.removed),
                Err(_) => format!("Scan of {name} failed"),
            },
            detail: serde_json::json!({"scan_id": scan_id, "status": status, "added": counts.added, "changed": counts.changed, "removed": counts.removed}),
        },
    )
    .await?;
    result
}

/// Starts a scan in the background.
pub async fn spawn(state: &AppState, source_id: Uuid, actor: (Uuid, String)) -> ApiResult<dto::Scan> {
    state.storage(source_id)?;
    let s = begin(state, source_id, Some(actor.0)).await?;
    let st = state.clone();
    let id = s.id;
    tokio::spawn(async move {
        if let Err(e) = run(&st, source_id, id, Some(actor)).await {
            tracing::warn!(?e, "background scan ended with error");
        }
    });
    Ok(s)
}

/// Marks scans left running by a previous process as failed.
pub async fn fail_interrupted(state: &AppState) -> ApiResult<()> {
    sqlx::query!("UPDATE scans SET status = 'failed', finished_at = now(), error = 'Interrupted by an API restart' WHERE status = 'running'")
        .execute(&state.db)
        .await?;
    Ok(())
}

fn valid_segment(s: &str) -> bool {
    !s.is_empty() && s.len() <= 255 && s != "." && s != ".." && !s.chars().any(|c| c == '\\' || c.is_control())
}

/// Hashes an object while streaming it; keeps the first 256 KiB of indexable text.
pub async fn read_object(st: &dyn Storage, key: &str, name: &str) -> ApiResult<(Vec<u8>, Option<(String, bool)>, ObjectInfo)> {
    let (info, mut stream) = st.get(key).await?;
    let indexable = preview_kind(name) != "none";
    let mut hasher = Sha256::new();
    let mut buf: Vec<u8> = Vec::new();
    let mut total = 0usize;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        hasher.update(&chunk);
        total += chunk.len();
        if indexable && buf.len() < TEXT_CAP + 4 {
            let take = (TEXT_CAP + 4 - buf.len()).min(chunk.len());
            buf.extend_from_slice(&chunk[..take]);
        }
    }
    let text = if indexable {
        extract_text(name, &buf).map(|(t, trunc)| (t, trunc || total > TEXT_CAP))
    } else {
        None
    };
    Ok((hasher.finalize().to_vec(), text, info))
}

#[derive(Default)]
struct FileBatch {
    id: Vec<Uuid>,
    parent: Vec<Uuid>,
    name: Vec<String>,
    key: Vec<String>,
    size: Vec<i64>,
    mime: Vec<String>,
    etag: Vec<Option<String>>,
    hash: Vec<Vec<u8>>,
    text: Vec<Option<String>>,
    trunc: Vec<bool>,
    modified: Vec<DateTime<Utc>>,
}

impl FileBatch {
    fn len(&self) -> usize {
        self.id.len()
    }
    #[allow(clippy::too_many_arguments)]
    fn push(&mut self, id: Uuid, parent: Uuid, name: &str, o: &ObjectInfo, hash: Vec<u8>, text: Option<(String, bool)>) {
        self.id.push(id);
        self.parent.push(parent);
        self.name.push(name.to_string());
        self.key.push(o.key.clone());
        self.size.push(o.size as i64);
        self.mime.push(mime_for(name).to_string());
        self.etag.push(o.etag.clone());
        self.hash.push(hash);
        let (t, tr) = match text {
            Some((t, tr)) => (Some(t), tr),
            None => (None, false),
        };
        self.text.push(t);
        self.trunc.push(tr);
        self.modified.push(o.modified);
    }
}

async fn insert_files(state: &AppState, source_id: Uuid, b: &FileBatch) -> ApiResult<()> {
    if b.len() == 0 {
        return Ok(());
    }
    sqlx::query!(
        r#"INSERT INTO items (id, source_id, parent_id, kind, name, key, size_bytes, mime, etag, content_hash,
                              text_content, text_truncated, modified_at, indexed_at)
           SELECT u.id, $1, u.parent_id, 'file', u.name, u.key, u.size, u.mime, u.etag, u.hash, u.txt, u.trunc, u.modified, now()
           FROM unnest($2::uuid[], $3::uuid[], $4::text[], $5::text[], $6::int8[], $7::text[], $8::text[], $9::bytea[],
                       $10::text[], $11::bool[], $12::timestamptz[])
                AS u(id, parent_id, name, key, size, mime, etag, hash, txt, trunc, modified)"#,
        source_id,
        &b.id,
        &b.parent,
        &b.name,
        &b.key,
        &b.size,
        &b.mime,
        &b.etag as &[Option<String>],
        &b.hash,
        &b.text as &[Option<String>],
        &b.trunc,
        &b.modified
    )
    .execute(&state.db)
    .await?;
    Ok(())
}

async fn update_files(state: &AppState, b: &FileBatch) -> ApiResult<()> {
    if b.len() == 0 {
        return Ok(());
    }
    sqlx::query!(
        r#"UPDATE items i SET size_bytes = u.size, mime = u.mime, etag = u.etag, content_hash = u.hash,
                  text_content = u.txt, text_truncated = u.trunc, modified_at = u.modified, indexed_at = now()
           FROM unnest($1::uuid[], $2::int8[], $3::text[], $4::text[], $5::bytea[], $6::text[], $7::bool[], $8::timestamptz[])
                AS u(id, size, mime, etag, hash, txt, trunc, modified)
           WHERE i.id = u.id"#,
        &b.id,
        &b.size,
        &b.mime,
        &b.etag as &[Option<String>],
        &b.hash,
        &b.text as &[Option<String>],
        &b.trunc,
        &b.modified
    )
    .execute(&state.db)
    .await?;
    Ok(())
}

async fn progress(state: &AppState, scan_id: Uuid, c: Counts) -> ApiResult<()> {
    sqlx::query!(
        "UPDATE scans SET added = $2, changed = $3, removed = $4 WHERE id = $1",
        scan_id,
        c.added as i32,
        c.changed as i32,
        c.removed as i32
    )
    .execute(&state.db)
    .await?;
    Ok(())
}

async fn scan(state: &AppState, source_id: Uuid, scan_id: Uuid) -> ApiResult<Counts> {
    let st = state.storage(source_id)?;
    let listing = st.list().await?;

    let root_id = sqlx::query_scalar!(
        "SELECT id FROM items WHERE source_id = $1 AND parent_id IS NULL AND deleted_at IS NULL",
        source_id
    )
    .fetch_one(&state.db)
    .await?;
    let live = sqlx::query!(
        r#"SELECT id, key, kind = 'folder' AS "is_folder!", etag FROM items
           WHERE source_id = $1 AND deleted_at IS NULL AND parent_id IS NOT NULL ORDER BY key"#,
        source_id
    )
    .fetch_all(&state.db)
    .await?;
    let trashed: HashSet<String> = sqlx::query_scalar!(
        "SELECT key FROM items WHERE source_id = $1 AND deleted_reason = 'trashed'",
        source_id
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .collect();

    let mut folders: HashMap<String, Uuid> = HashMap::new();
    folders.insert(String::new(), root_id);
    let mut files: HashMap<String, (Uuid, Option<String>)> = HashMap::new();
    for r in live {
        if r.is_folder {
            folders.insert(r.key, r.id);
        } else {
            files.insert(r.key, (r.id, r.etag));
        }
    }
    // Guard against tombstoning the whole tree when the bucket is unreachable or
    // mis-mounted: an empty listing over a non-empty index is treated as a failure.
    if listing.is_empty() && !files.is_empty() {
        return Err(ApiError::Internal(format!(
            "storage listing was empty; refusing to remove {} indexed files (check the source root)",
            files.len()
        )));
    }
    let is_trashed = |key: &str| -> bool {
        if trashed.contains(key) {
            return true;
        }
        let mut idx = 0;
        while let Some(p) = key[idx..].find('/') {
            idx += p + 1;
            if trashed.contains(&key[..idx]) {
                return true;
            }
        }
        false
    };

    // Objects -> folder prefixes and file objects (skipping invalid keys and Coffer-trashed content).
    let mut prefixes: BTreeSet<String> = BTreeSet::new();
    let mut objects: Vec<ObjectInfo> = Vec::new();
    for o in listing {
        let segs: Vec<&str> = o.key.split('/').collect();
        if !segs.iter().all(|s| valid_segment(s)) {
            tracing::warn!(key = %o.key, "skipping object with an unsupported key");
            continue;
        }
        let live_file = files.contains_key(&o.key);
        if !live_file && is_trashed(&o.key) {
            continue;
        }
        let mut acc = String::new();
        for s in &segs[..segs.len() - 1] {
            acc.push_str(s);
            acc.push('/');
            prefixes.insert(acc.clone());
        }
        if segs.last() != Some(&FOLDER_MARKER) {
            objects.push(o);
        }
    }

    // New folders: ids generated here so one multi-row insert can reference parents created with it.
    let mut new_ids: Vec<Uuid> = Vec::new();
    let mut new_parents: Vec<Uuid> = Vec::new();
    let mut new_names: Vec<String> = Vec::new();
    let mut new_keys: Vec<String> = Vec::new();
    for p in &prefixes {
        if folders.contains_key(p) {
            continue;
        }
        let trimmed = &p[..p.len() - 1];
        let (parent_key, name) = match trimmed.rsplit_once('/') {
            Some((pk, n)) => (format!("{pk}/"), n),
            None => (String::new(), trimmed),
        };
        let Some(&parent) = folders.get(&parent_key) else { continue };
        let id = Uuid::new_v4();
        folders.insert(p.clone(), id);
        new_ids.push(id);
        new_parents.push(parent);
        new_names.push(name.to_string());
        new_keys.push(p.clone());
    }
    for chunk in (0..new_ids.len()).collect::<Vec<_>>().chunks(BATCH) {
        let (a, b) = (chunk[0], chunk[chunk.len() - 1] + 1);
        sqlx::query!(
            r#"INSERT INTO items (id, source_id, parent_id, kind, name, key)
               SELECT u.id, $1, u.parent_id, 'folder', u.name, u.key
               FROM unnest($2::uuid[], $3::uuid[], $4::text[], $5::text[]) AS u(id, parent_id, name, key)"#,
            source_id,
            &new_ids[a..b],
            &new_parents[a..b],
            &new_names[a..b],
            &new_keys[a..b]
        )
        .execute(&state.db)
        .await?;
    }

    let mut c = Counts::default();
    let mut adds = FileBatch::default();
    let mut changes = FileBatch::default();
    let mut seen: HashSet<String> = HashSet::with_capacity(objects.len());
    for o in &objects {
        seen.insert(o.key.clone());
        let (parent_key, name) = match o.key.rsplit_once('/') {
            Some((pk, n)) => (format!("{pk}/"), n.to_string()),
            None => (String::new(), o.key.clone()),
        };
        match files.get(&o.key) {
            Some((id, etag)) => {
                let unchanged = o.etag.is_some() && etag.as_ref() == o.etag.as_ref();
                if !unchanged {
                    let (hash, text, info) = read_object(st.as_ref(), &o.key, &name).await?;
                    changes.push(*id, Uuid::nil(), &name, &ObjectInfo { key: o.key.clone(), ..info }, hash, text);
                    c.changed += 1;
                }
            }
            None => {
                let Some(&parent) = folders.get(&parent_key) else { continue };
                let (hash, text, info) = read_object(st.as_ref(), &o.key, &name).await?;
                adds.push(Uuid::new_v4(), parent, &name, &ObjectInfo { key: o.key.clone(), ..info }, hash, text);
                c.added += 1;
            }
        }
        if adds.len() >= BATCH {
            insert_files(state, source_id, &adds).await?;
            adds = FileBatch::default();
            progress(state, scan_id, c).await?;
        }
        if changes.len() >= BATCH {
            update_files(state, &changes).await?;
            changes = FileBatch::default();
            progress(state, scan_id, c).await?;
        }
    }
    insert_files(state, source_id, &adds).await?;
    update_files(state, &changes).await?;

    let mut gone: Vec<Uuid> = files.iter().filter(|(k, _)| !seen.contains(*k)).map(|(_, v)| v.0).collect();
    c.removed = gone.len() as i64;
    gone.extend(folders.iter().filter(|(k, _)| !k.is_empty() && !prefixes.contains(*k)).map(|(_, id)| *id));
    for chunk in gone.chunks(BATCH) {
        sqlx::query!(
            "UPDATE items SET deleted_at = now(), deleted_reason = 'removed_from_source' WHERE id = ANY($1) AND deleted_at IS NULL",
            chunk
        )
        .execute(&state.db)
        .await?;
    }
    progress(state, scan_id, c).await?;
    Ok(c)
}
