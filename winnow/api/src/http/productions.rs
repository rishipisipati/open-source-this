//! Productions: preview arithmetic, create + background build (zip written streaming to disk:
//! one text file per Bates number, loadfile.csv, privilege_log.csv), list, download.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::domain::bates::{self, csv_row, FamilyDocs};
use crate::error::{AppError, AppResult, FieldErrors};
use crate::http::auth::CurrentUser;
use crate::http::common::{audit, matter, Ctx};
use crate::http::{path_id, ApiJson, AppState};

#[derive(Debug, Clone, Deserialize)]
pub struct Source {
    kind: String,
    saved_search_id: Option<i64>,
    tag: Option<String>,
}

#[derive(Deserialize)]
pub struct PreviewReq {
    source: Source,
    bates_prefix: Option<String>,
    start_number: Option<i64>,
    name: Option<String>,
}

pub struct Plan {
    pub preview: Value,
    /// Families in production order (doc ids).
    pub families: Vec<FamilyDocs>,
    /// Withheld privileged documents.
    pub withheld: Vec<i64>,
    pub prefix: String,
    pub start: i64,
    pub count: i64,
}

fn validate(r: &PreviewReq, need_name: bool) -> AppResult<(String, i64)> {
    let mut e = FieldErrors::new();
    let prefix = r.bates_prefix.clone().unwrap_or_else(|| "WIN".into());
    let start = r.start_number.unwrap_or(1);
    if !bates::valid_prefix(&prefix) {
        e.add("bates_prefix", "2 to 10 uppercase letters.");
    }
    if !(1..=bates::MAX_BATES).contains(&start) {
        e.add("start_number", "From 1 to 999999.");
    }
    match r.source.kind.as_str() {
        "saved_search" if r.source.saved_search_id.is_none() => e.add(
            "source.saved_search_id",
            "Required for a saved_search source.",
        ),
        "tag"
            if r.source
                .tag
                .as_ref()
                .is_none_or(|t| t.is_empty() || t.len() > 40) =>
        {
            e.add("source.tag", "Required for a tag source (max 40).")
        }
        "saved_search" | "tag" => {}
        _ => e.add("source.kind", "Must be saved_search or tag."),
    }
    if need_name
        && r.name
            .as_ref()
            .is_none_or(|n| n.trim().is_empty() || n.chars().count() > 120)
    {
        e.add("name", "Name is required (at most 120 characters).");
    }
    e.check()?;
    Ok((prefix, start))
}

pub async fn plan(
    st: &AppState,
    ctx: &Ctx,
    src: &Source,
    prefix: &str,
    start: i64,
) -> AppResult<Plan> {
    let source: Vec<i64> = if src.kind == "saved_search" {
        let sid = src.saved_search_id.unwrap_or_default();
        let r = crate::http::searching::saved_request(st, ctx.id, sid).await?;
        crate::http::searching::primaries(&crate::http::searching::execute(st, ctx, &r).await?)
    } else {
        sqlx::query_scalar("SELECT document_id FROM codes WHERE matter_id = $1 AND $2 = ANY(tags) ORDER BY document_id")
            .bind(ctx.id)
            .bind(src.tag.as_deref().unwrap_or(""))
            .fetch_all(&st.pool)
            .await?
    };
    let coded: Vec<(i64, Option<String>)> = sqlx::query_as(
        "SELECT document_id, privileged FROM codes WHERE document_id = ANY($1) AND responsive",
    )
    .bind(&source)
    .fetch_all(&st.pool)
    .await?;
    let responsive = coded.len() as i64;
    let withheld: Vec<i64> = coded
        .iter()
        .filter(|c| c.1.is_some())
        .map(|c| c.0)
        .collect();
    let set: HashSet<i64> = coded
        .iter()
        .filter(|c| c.1.is_none())
        .map(|c| c.0)
        .collect();
    let ids: Vec<i64> = set.iter().copied().collect();
    // Every member of the families of the produced documents.
    let members: Vec<(i64, i64, bool, i64, Option<String>, Option<chrono::DateTime<chrono::Utc>>, i16)> = sqlx::query_as(
        "SELECT d.id, d.family_id, d.is_primary, g.primary_document_id, c.privileged, p.sent_at, COALESCE(d.attachment_index, -1)::int2 \
         FROM documents d JOIN dup_groups g ON g.id = d.dup_group_id LEFT JOIN codes c ON c.document_id = g.primary_document_id \
         JOIN documents p ON p.id = d.family_id \
         WHERE d.family_id IN (SELECT family_id FROM documents WHERE id = ANY($1))",
    )
    .bind(&ids)
    .fetch_all(&st.pool)
    .await?;
    let added: Vec<&(
        i64,
        i64,
        bool,
        i64,
        Option<String>,
        Option<chrono::DateTime<chrono::Utc>>,
        i16,
    )> = members
        .iter()
        .filter(|m| !set.contains(&m.0) && m.4.is_none())
        .collect();
    let mut included: HashSet<i64> = set.clone();
    included.extend(added.iter().filter(|m| m.2).map(|m| m.0));
    let dups: HashSet<i64> = added
        .iter()
        .filter(|m| !m.2 && included.contains(&m.3))
        .map(|m| m.0)
        .collect();
    let produce: HashSet<i64> = set
        .iter()
        .copied()
        .chain(added.iter().map(|m| m.0).filter(|id| !dups.contains(id)))
        .collect();
    // Families ordered by parent date, parent id; parent then attachments by index.
    let mut fam: BTreeMap<(i64, i64), Vec<(i16, i64)>> = BTreeMap::new();
    for m in members.iter().filter(|m| produce.contains(&m.0)) {
        fam.entry((m.5.map_or(i64::MAX, |t| t.timestamp()), m.1))
            .or_default()
            .push((m.6, m.0));
    }
    let families: Vec<FamilyDocs> = fam
        .into_values()
        .map(|mut v| {
            v.sort_unstable();
            v.dedup();
            FamilyDocs {
                doc_ids: v.into_iter().map(|x| x.1).collect(),
            }
        })
        .collect();
    let count: i64 = families.iter().map(|f| f.doc_ids.len() as i64).sum();
    let (total, lines) = bates::arithmetic(
        responsive,
        withheld.len() as i64,
        added.len() as i64,
        dups.len() as i64,
    );
    debug_assert_eq!(total, count);
    if count > 0 && start + count - 1 > bates::MAX_BATES {
        return Err(AppError::field(
            "start_number",
            format!(
                "{count} documents from {start} would pass {}.",
                bates::MAX_BATES
            ),
        ));
    }
    let preview = json!({
        "responsive_in_source": responsive, "privileged_removed": withheld.len(), "family_added": added.len(), "duplicates_removed": dups.len(),
        "to_produce": count,
        "bates_begin": (count > 0).then(|| bates::bates(prefix, start)),
        "bates_end": (count > 0).then(|| bates::bates(prefix, start + count - 1)),
        "lines": lines,
    });
    Ok(Plan {
        preview,
        families,
        withheld,
        prefix: prefix.to_string(),
        start,
        count,
    })
}

pub async fn preview(
    State(st): State<AppState>,
    _me: CurrentUser,
    ApiJson(r): ApiJson<PreviewReq>,
) -> AppResult<Json<Value>> {
    let (prefix, start) = validate(&r, false)?;
    let ctx = matter(&st).await?;
    Ok(Json(
        plan(&st, &ctx, &r.source, &prefix, start).await?.preview,
    ))
}

const PROD_JSON: &str = "json_build_object('id', p.id, 'name', p.name, 'status', p.status, \
    'source', json_build_object('kind', p.source_kind, 'saved_search_id', p.saved_search_id, 'tag', p.tag), 'bates_prefix', p.bates_prefix, \
    'start_number', p.start_number, 'bates_begin', p.bates_begin, 'bates_end', p.bates_end, 'doc_count', p.doc_count, 'zip_bytes', p.zip_bytes, \
    'job_id', p.job_id, 'created_at', p.created_at, 'built_at', p.built_at)";

pub async fn list(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Value>> {
    let ctx = matter(&st).await?;
    let rows: Vec<Value> = sqlx::query_scalar(&format!(
        "SELECT {PROD_JSON} FROM productions p WHERE p.matter_id = $1 ORDER BY p.id DESC"
    ))
    .bind(ctx.id)
    .fetch_all(&st.pool)
    .await?;
    Ok(Json(Value::Array(rows)))
}

/// Insert the production + job rows (checks Bates overlap and a running build). Returns (production id, job id).
pub async fn insert(
    conn: &mut sqlx::PgConnection,
    ctx: &Ctx,
    name: &str,
    src: &Source,
    p: &Plan,
    user: Option<i64>,
) -> AppResult<(i64, i64)> {
    let job = crate::jobs::create(conn, ctx.id, "production", user).await?;
    let ranges: Vec<(i32, i32)> = sqlx::query_as(
        "SELECT start_number, start_number + GREATEST(doc_count, (preview->>'to_produce')::int) - 1 FROM productions WHERE matter_id = $1 AND bates_prefix = $2 AND status <> 'failed'",
    )
    .bind(ctx.id)
    .bind(&p.prefix)
    .fetch_all(&mut *conn)
    .await?;
    let mine = (p.start, p.start + p.count.max(1) - 1);
    if let Some(r) = ranges
        .iter()
        .find(|r| bates::overlaps(mine, (i64::from(r.0), i64::from(r.1))))
    {
        return Err(AppError::conflict(
            "bates-overlap",
            "Bates range overlaps",
            format!(
                "{}{:06}–{:06} overlaps an existing production.",
                p.prefix, r.0, r.1
            ),
        ));
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO productions (matter_id, name, source_kind, saved_search_id, tag, bates_prefix, start_number, job_id, preview, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id",
    )
    .bind(ctx.id)
    .bind(name.trim())
    .bind(&src.kind)
    .bind(if src.kind == "saved_search" { src.saved_search_id } else { None })
    .bind(if src.kind == "tag" { src.tag.clone() } else { None })
    .bind(&p.prefix)
    .bind(p.start as i32)
    .bind(job)
    .bind(&p.preview)
    .bind(user)
    .fetch_one(&mut *conn)
    .await?;
    audit(
        &mut *conn,
        ctx.id,
        user,
        "user",
        "production_create",
        Some("production"),
        Some(id),
        json!({"to_produce": p.count, "prefix": p.prefix}),
    )
    .await?;
    Ok((id, job))
}

#[derive(sqlx::FromRow)]
struct DocOut {
    id: i64,
    custodian: String,
    sent_at: Option<chrono::DateTime<chrono::Utc>>,
    from_text: String,
    to_text: String,
    cc_text: String,
    subject: String,
    filename: Option<String>,
    extraction_note: Option<String>,
    body_text: String,
    sha: String,
}

/// Build: production_docs rows, the zip on disk, then flip to complete in one statement.
pub async fn build(
    pool: &sqlx::PgPool,
    export_dir: &std::path::Path,
    matter_id: i64,
    prod_id: i64,
    p: Plan,
    job: Option<i64>,
) -> AppResult<String> {
    let numbered = bates::number(&p.prefix, p.start, &p.families).map_err(AppError::internal)?;
    let ids: Vec<i64> = numbered.iter().map(|n| n.doc_id).collect();
    let nums: Vec<i32> = numbered.iter().map(|n| n.number as i32).collect();
    let bates_s: Vec<String> = numbered.iter().map(|n| n.bates.clone()).collect();
    let fb: Vec<String> = numbered.iter().map(|n| n.family_begin.clone()).collect();
    let fe: Vec<String> = numbered.iter().map(|n| n.family_end.clone()).collect();
    sqlx::query(
        "INSERT INTO production_docs (production_id, bates_number, document_id, bates, family_bates_begin, family_bates_end) \
         SELECT $1, * FROM UNNEST($2::int4[], $3::int8[], $4::text[], $5::text[], $6::text[])",
    )
    .bind(prod_id)
    .bind(&nums)
    .bind(&ids)
    .bind(&bates_s)
    .bind(&fb)
    .bind(&fe)
    .execute(pool)
    .await?;
    let docs: Vec<DocOut> = sqlx::query_as(
        "SELECT d.id, c.name AS custodian, d.sent_at, CASE WHEN d.from_addr IS NULL THEN '' WHEN COALESCE(d.from_name, '') = '' THEN d.from_addr ELSE d.from_name || ' <' || d.from_addr || '>' END AS from_text, \
           array_to_string(d.to_addrs, '; ') AS to_text, array_to_string(d.cc_addrs, '; ') AS cc_text, d.subject, d.filename, d.extraction_note, d.body_text, \
           encode(d.sha256, 'hex') AS sha FROM documents d JOIN custodians c ON c.id = d.custodian_id WHERE d.id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    let by_id: HashMap<i64, DocOut> = docs.into_iter().map(|d| (d.id, d)).collect();
    let priv_lines = crate::http::privilege::lines(pool, matter_id, Some(&p.withheld)).await?;
    let privlog = crate::http::privilege::csv(&priv_lines);
    std::fs::create_dir_all(export_dir).map_err(AppError::internal)?;
    let path = export_dir.join(format!("{prod_id}.zip"));
    let tmp = export_dir.join(format!("{prod_id}.zip.part"));
    let (pool2, total) = (pool.clone(), numbered.len() as i64);
    let rt = tokio::runtime::Handle::current();
    let tmp2 = tmp.clone();
    let (sha, bytes) = tokio::task::spawn_blocking(move || -> Result<(Vec<u8>, i64), String> {
        let f = std::fs::File::create(&tmp2).map_err(|e| e.to_string())?;
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(f));
        let opt = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut load = csv_row(&[
            "bates_begin",
            "bates_end",
            "custodian",
            "date",
            "from",
            "to",
            "subject",
            "family_bates_begin",
            "family_bates_end",
            "sha256",
        ]);
        for (i, n) in numbered.iter().enumerate() {
            let Some(d) = by_id.get(&n.doc_id) else {
                continue;
            };
            let date = d.sent_at.map(|t| t.to_rfc3339()).unwrap_or_default();
            let subject = d.filename.clone().unwrap_or_else(|| d.subject.clone());
            z.start_file(format!("{}.txt", n.bates), opt)
                .map_err(|e| e.to_string())?;
            let mut text = format!(
                "Bates: {}\nCustodian: {}\nDate: {date}\nFrom: {}\nTo: {}\n",
                n.bates, d.custodian, d.from_text, d.to_text
            );
            if !d.cc_text.is_empty() {
                text.push_str(&format!("Cc: {}\n", d.cc_text));
            }
            text.push_str(&format!("Subject: {subject}\n"));
            if let Some(note) = &d.extraction_note {
                text.push_str(&format!("Note: {note}\n"));
            }
            text.push('\n');
            text.push_str(&d.body_text);
            text.push('\n');
            z.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            load.push_str(&csv_row(&[
                &n.bates,
                &n.bates,
                &d.custodian,
                &date,
                &d.from_text,
                &d.to_text,
                &subject,
                &n.family_begin,
                &n.family_end,
                &d.sha,
            ]));
            if let Some(j) = job.filter(|_| i % 500 == 499) {
                let p = pool2.clone();
                rt.spawn(async move { crate::jobs::progress(&p, j, i as i64 + 1, total).await });
            }
        }
        z.start_file("loadfile.csv", opt)
            .map_err(|e| e.to_string())?;
        z.write_all(load.as_bytes()).map_err(|e| e.to_string())?;
        z.start_file("privilege_log.csv", opt)
            .map_err(|e| e.to_string())?;
        z.write_all(privlog.as_bytes()).map_err(|e| e.to_string())?;
        z.finish()
            .map_err(|e| e.to_string())?
            .flush()
            .map_err(|e| e.to_string())?;
        let data = std::fs::read(&tmp2).map_err(|e| e.to_string())?;
        Ok((
            crate::domain::normalize::sha256(&data).to_vec(),
            data.len() as i64,
        ))
    })
    .await
    .map_err(AppError::internal)?
    .map_err(AppError::internal)?;
    std::fs::rename(&tmp, &path).map_err(AppError::internal)?;
    let (begin, end) = (bates_s.first().cloned(), bates_s.last().cloned());
    sqlx::query(
        "UPDATE productions SET status = 'complete', doc_count = $2, bates_begin = $3, bates_end = $4, zip_path = $5, zip_sha256 = $6, zip_bytes = $7, built_at = now() WHERE id = $1",
    )
    .bind(prod_id)
    .bind(ids.len() as i32)
    .bind(begin)
    .bind(end)
    .bind(path.file_name().map(|f| f.to_string_lossy().to_string()))
    .bind(sha)
    .bind(bytes)
    .execute(pool)
    .await?;
    Ok(format!("production {prod_id}: {} documents", ids.len()))
}

pub async fn create(
    State(st): State<AppState>,
    me: CurrentUser,
    ApiJson(r): ApiJson<PreviewReq>,
) -> AppResult<Response> {
    let (prefix, start) = validate(&r, true)?;
    let ctx = matter(&st).await?;
    let p = plan(&st, &ctx, &r.source, &prefix, start).await?;
    let mut tx = st.pool.begin().await?;
    let (id, job) = insert(
        &mut tx,
        &ctx,
        r.name.as_deref().unwrap_or(""),
        &r.source,
        &p,
        Some(me.user.id),
    )
    .await?;
    tx.commit().await?;
    let (pool, dir) = (st.pool.clone(), st.cfg.export_dir.clone());
    crate::jobs::spawn(st.pool.clone(), job, async move {
        let res = build(&pool, &dir, ctx.id, id, p, Some(job)).await;
        if res.is_err() {
            let _ = sqlx::query(
                "UPDATE productions SET status = 'failed' WHERE id = $1 AND status = 'building'",
            )
            .bind(id)
            .execute(&pool)
            .await;
        }
        res
    });
    let prod: Value = sqlx::query_scalar(&format!(
        "SELECT {PROD_JSON} FROM productions p WHERE p.id = $1"
    ))
    .bind(id)
    .fetch_one(&st.pool)
    .await?;
    let job = crate::jobs::get(&st.pool, ctx.id, job)
        .await?
        .unwrap_or(Value::Null);
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({"production": prod, "job": job})),
    )
        .into_response())
}

pub async fn download(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
) -> AppResult<Response> {
    let id = path_id(&raw, "Production")?;
    let ctx = matter(&st).await?;
    let row: Option<(String, Option<String>, String, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT status, zip_path, bates_prefix, bates_begin, bates_end FROM productions WHERE id = $1 AND matter_id = $2")
            .bind(id)
            .bind(ctx.id)
            .fetch_optional(&st.pool)
            .await?;
    let (status, file, prefix, begin, end) =
        row.ok_or_else(|| AppError::NotFound(format!("Production {id} does not exist.")))?;
    if status != "complete" {
        return Err(AppError::conflict(
            "not-built",
            "Not ready",
            format!("Production {id} is {status}."),
        ));
    }
    let file = file.ok_or_else(|| AppError::internal("complete production without zip"))?;
    // zip_path is a server-generated file name inside WINNOW_EXPORT_DIR (never user input).
    let data = tokio::fs::read(st.cfg.export_dir.join(&file))
        .await
        .map_err(|_| {
            AppError::NotFound(format!(
                "The zip for production {id} is missing from the export directory."
            ))
        })?;
    audit(
        &st.pool,
        ctx.id,
        Some(me.user.id),
        "user",
        "production_download",
        Some("production"),
        Some(id),
        json!({"bytes": data.len()}),
    )
    .await?;
    let strip = |b: Option<String>| {
        b.map(|s| s.trim_start_matches(&prefix).to_string())
            .unwrap_or_default()
    };
    let name = format!("{prefix}_{}-{}.zip", strip(begin), strip(end));
    let mut res = data.into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        res.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    Ok(res)
}
