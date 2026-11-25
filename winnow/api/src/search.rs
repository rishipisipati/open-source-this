//! Tantivy full-text index (derived from Postgres, rebuildable) plus an in-memory per-document
//! filter table loaded from Postgres alongside it. Text matching and BM25 come from Tantivy;
//! field filters, coding filters, facets and sorting run in Rust over the matched ids (<= 24k),
//! so coding never touches the index (ADR §3). One writer at a time (`write_lock`); a rebuild
//! builds a fresh index (into `<dir>.building` on disk, then an atomic rename) and swaps it in.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use sqlx::PgPool;
use tantivy::collector::TopDocs;
use tantivy::query::{AllQuery, Query, QueryParser};
use tantivy::schema::{
    Field, IndexRecordOption, Schema, TextFieldIndexing, TextOptions, FAST, INDEXED, STORED,
};
use tantivy::tokenizer::{
    AsciiFoldingFilter, LowerCaser, RemoveLongFilter, SimpleTokenizer, TextAnalyzer,
};
use tantivy::{doc, Index, IndexReader, ReloadPolicy, Term};

use crate::error::{AppError, AppResult};

/// Bump when the Tantivy schema or tokenizer changes: the index is rebuilt on start.
pub const INDEX_SCHEMA_VERSION: i32 = 1;
const TOKENIZER: &str = "winnow";

#[derive(Clone, Copy)]
pub struct Fields {
    pub doc_id: Field,
    pub subject: Field,
    pub body: Field,
    pub from: Field,
    pub to: Field,
    pub cc: Field,
    pub filename: Field,
    pub custodian: Field,
}

fn schema() -> (Schema, Fields) {
    let mut sb = Schema::builder();
    let text = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(TOKENIZER)
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let f = Fields {
        doc_id: sb.add_u64_field("doc_id", INDEXED | FAST | STORED),
        subject: sb.add_text_field("subject", text.clone()),
        body: sb.add_text_field("body", text.clone()),
        from: sb.add_text_field("from", text.clone()),
        to: sb.add_text_field("to", text.clone()),
        cc: sb.add_text_field("cc", text.clone()),
        filename: sb.add_text_field("filename", text.clone()),
        custodian: sb.add_text_field("custodian", text),
    };
    (sb.build(), f)
}

fn analyzer() -> TextAnalyzer {
    TextAnalyzer::builder(SimpleTokenizer::default())
        .filter(RemoveLongFilter::limit(40))
        .filter(LowerCaser)
        .filter(AsciiFoldingFilter)
        .build()
}

/// Per-document filter/facet data (no text).
#[derive(Debug, Clone)]
pub struct Meta {
    pub primary: i64,
    pub is_primary: bool,
    pub inclusive: bool,
    pub attachment: bool,
    pub has_att: bool,
    pub sent_at: Option<i64>,
    /// YYYYMM
    pub month: u32,
    pub custodians: Vec<i64>,
    pub from: String,
    pub recipients: String,
    pub priv_hit: bool,
}

pub struct Live {
    pub matter_id: i64,
    pub index: Index,
    pub reader: IndexReader,
    pub f: Fields,
    pub meta: HashMap<i64, Meta>,
    pub custodian_names: Vec<(i64, String)>,
    pub months: Vec<u32>,
}

pub struct SearchIndex {
    pub dir: Option<PathBuf>,
    live: RwLock<Option<Arc<Live>>>,
    pub write_lock: tokio::sync::Mutex<()>,
}

#[derive(sqlx::FromRow)]
struct MetaRow {
    id: i64,
    primary_id: i64,
    is_primary: bool,
    is_inclusive: bool,
    kind: String,
    has_attachments: bool,
    sent_at: Option<chrono::DateTime<chrono::Utc>>,
    from_addr: Option<String>,
    recipients: String,
    holders: Vec<i64>,
    priv_hit: bool,
}

#[derive(sqlx::FromRow)]
struct TextRow {
    id: i64,
    subject: String,
    body_text: String,
    from_text: String,
    to_text: String,
    cc_text: String,
    filename: Option<String>,
    custodian_text: String,
}

fn month_of(t: Option<i64>) -> u32 {
    t.and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map_or(0, |d| d.format("%Y%m").to_string().parse().unwrap_or(0))
}

async fn load_meta(
    pool: &PgPool,
    matter_id: i64,
) -> AppResult<(HashMap<i64, Meta>, Vec<(i64, String)>, Vec<u32>)> {
    let rows: Vec<MetaRow> = sqlx::query_as(
        "SELECT d.id, g.primary_document_id AS primary_id, d.is_primary, d.is_inclusive, d.kind, d.has_attachments, d.sent_at, d.from_addr, \
           array_to_string(d.to_addrs || d.cc_addrs || d.bcc_addrs, ' ') AS recipients, \
           CASE WHEN d.is_primary THEN COALESCE((SELECT array_agg(dc.custodian_id ORDER BY dc.custodian_id) FROM doc_custodians dc WHERE dc.document_id = d.id), ARRAY[d.custodian_id]) \
                ELSE ARRAY[d.custodian_id] END AS holders, \
           EXISTS (SELECT 1 FROM privilege_hits h WHERE h.document_id = g.primary_document_id) AS priv_hit \
         FROM documents d JOIN dup_groups g ON g.id = d.dup_group_id WHERE d.matter_id = $1",
    )
    .bind(matter_id)
    .fetch_all(pool)
    .await?;
    let mut meta = HashMap::with_capacity(rows.len());
    for r in rows {
        let t = r.sent_at.map(|d| d.timestamp());
        meta.insert(
            r.id,
            Meta {
                primary: r.primary_id,
                is_primary: r.is_primary,
                inclusive: r.is_inclusive,
                attachment: r.kind == "attachment",
                has_att: r.has_attachments,
                sent_at: t,
                month: month_of(t),
                custodians: r.holders,
                from: r.from_addr.unwrap_or_default(),
                recipients: r.recipients,
                priv_hit: r.priv_hit,
            },
        );
    }
    let names: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, name FROM custodians WHERE matter_id = $1 ORDER BY name, id")
            .bind(matter_id)
            .fetch_all(pool)
            .await?;
    let mut months = Vec::new();
    let present: Vec<u32> = meta.values().map(|m| m.month).filter(|m| *m > 0).collect();
    if let (Some(&lo), Some(&hi)) = (present.iter().min(), present.iter().max()) {
        let (mut y, mut m) = (lo / 100, lo % 100);
        while y * 100 + m <= hi {
            months.push(y * 100 + m);
            m += 1;
            if m > 12 {
                m = 1;
                y += 1;
            }
        }
    }
    Ok((meta, names, months))
}

#[derive(serde::Serialize, serde::Deserialize)]
struct MetaFile {
    schema_version: i32,
    doc_count: i64,
    matter_id: i64,
}

impl SearchIndex {
    pub fn new(dir: Option<PathBuf>) -> Self {
        SearchIndex {
            dir,
            live: RwLock::new(None),
            write_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub fn live(&self) -> AppResult<Arc<Live>> {
        self.live
            .read()
            .map_err(|_| AppError::internal("index lock poisoned"))?
            .clone()
            .ok_or_else(|| AppError::internal("search index is not ready"))
    }

    pub fn is_ready_for(&self, matter_id: i64) -> bool {
        self.live
            .read()
            .ok()
            .and_then(|l| l.as_ref().map(|l| l.matter_id == matter_id))
            .unwrap_or(false)
    }

    fn matter_dir(&self, matter_id: i64) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(matter_id.to_string()))
    }

    /// Open the on-disk index when it is current, else rebuild. Returns true when rebuilt.
    pub async fn open_or_rebuild(&self, pool: &PgPool, matter_id: i64) -> AppResult<bool> {
        let _g = self.write_lock.lock().await;
        let pg_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM documents WHERE matter_id = $1")
                .bind(matter_id)
                .fetch_one(pool)
                .await?;
        if let Some(dir) = self.matter_dir(matter_id) {
            let meta: Option<MetaFile> = std::fs::read(dir.join("meta_winnow.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok());
            if let Some(m) = meta.filter(|m| {
                m.schema_version == INDEX_SCHEMA_VERSION
                    && m.doc_count == pg_count
                    && m.matter_id == matter_id
            }) {
                if let Ok(index) = Index::open_in_dir(&dir) {
                    index.tokenizers().register(TOKENIZER, analyzer());
                    let (_, f) = schema();
                    let reader = index
                        .reader_builder()
                        .reload_policy(ReloadPolicy::Manual)
                        .try_into()
                        .map_err(AppError::internal)?;
                    let (meta, names, months) = load_meta(pool, matter_id).await?;
                    self.swap(Live {
                        matter_id,
                        index,
                        reader,
                        f,
                        meta,
                        custodian_names: names,
                        months,
                    })?;
                    tracing::info!(matter_id, docs = m.doc_count, "search index opened");
                    return Ok(false);
                }
            }
        }
        self.rebuild_locked(pool, matter_id).await?;
        Ok(true)
    }

    /// Full rebuild from Postgres (single writer).
    pub async fn rebuild(
        &self,
        pool: &PgPool,
        matter_id: i64,
        progress: Option<&(dyn Fn(i64, i64) + Sync)>,
    ) -> AppResult<i64> {
        let _g = self.write_lock.lock().await;
        self.rebuild_inner(pool, matter_id, progress).await
    }

    async fn rebuild_locked(&self, pool: &PgPool, matter_id: i64) -> AppResult<i64> {
        self.rebuild_inner(pool, matter_id, None).await
    }

    async fn rebuild_inner(
        &self,
        pool: &PgPool,
        matter_id: i64,
        progress: Option<&(dyn Fn(i64, i64) + Sync)>,
    ) -> AppResult<i64> {
        let t0 = std::time::Instant::now();
        let (sch, f) = schema();
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM documents WHERE matter_id = $1")
            .bind(matter_id)
            .fetch_one(pool)
            .await?;
        let building = self
            .matter_dir(matter_id)
            .map(|d| d.with_extension("building"));
        let index = match &building {
            Some(b) => {
                let _ = std::fs::remove_dir_all(b);
                std::fs::create_dir_all(b).map_err(AppError::internal)?;
                Index::create_in_dir(b, sch).map_err(AppError::internal)?
            }
            None => Index::create_in_ram(sch),
        };
        index.tokenizers().register(TOKENIZER, analyzer());
        let writer: tantivy::IndexWriter = index
            .writer_with_num_threads(2, 200_000_000)
            .map_err(AppError::internal)?;
        let mut last = 0i64;
        let mut done = 0i64;
        loop {
            let page: Vec<TextRow> = sqlx::query_as(
                "SELECT d.id, d.subject, d.body_text, \
                   COALESCE(d.from_name, '') || ' ' || COALESCE(d.from_addr, '') AS from_text, \
                   array_to_string(d.to_addrs || d.cc_addrs || d.bcc_addrs, ' ') AS to_text, array_to_string(d.cc_addrs, ' ') AS cc_text, \
                   d.filename, COALESCE((SELECT string_agg(c.name, ' ') FROM doc_custodians dc JOIN custodians c ON c.id = dc.custodian_id \
                      WHERE dc.document_id = d.id), (SELECT c.name FROM custodians c WHERE c.id = d.custodian_id)) AS custodian_text \
                 FROM documents d WHERE d.matter_id = $1 AND d.id > $2 ORDER BY d.id LIMIT 2000",
            )
            .bind(matter_id)
            .bind(last)
            .fetch_all(pool)
            .await?;
            let Some(l) = page.last() else { break };
            last = l.id;
            done += page.len() as i64;
            for r in page {
                writer
                    .add_document(doc!(
                        f.doc_id => r.id as u64,
                        f.subject => r.subject,
                        f.body => r.body_text,
                        f.from => r.from_text,
                        f.to => r.to_text,
                        f.cc => r.cc_text,
                        f.filename => r.filename.unwrap_or_default(),
                        f.custodian => r.custodian_text,
                    ))
                    .map_err(AppError::internal)?;
            }
            if let Some(p) = progress {
                p(done, total);
            }
        }
        let writer = tokio::task::spawn_blocking(move || {
            let mut w = writer;
            w.commit().map(|_| w)
        })
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::internal)?;
        tokio::task::spawn_blocking(move || writer.wait_merging_threads())
            .await
            .map_err(AppError::internal)?
            .map_err(AppError::internal)?;
        let index = match (&building, self.matter_dir(matter_id)) {
            (Some(b), Some(dest)) => {
                std::fs::write(
                    b.join("meta_winnow.json"),
                    serde_json::to_vec(&MetaFile {
                        schema_version: INDEX_SCHEMA_VERSION,
                        doc_count: done,
                        matter_id,
                    })
                    .map_err(AppError::internal)?,
                )
                .map_err(AppError::internal)?;
                let old = dest.with_extension("old");
                let _ = std::fs::remove_dir_all(&old);
                if dest.exists() {
                    std::fs::rename(&dest, &old).map_err(AppError::internal)?;
                }
                std::fs::rename(b, &dest).map_err(AppError::internal)?;
                let _ = std::fs::remove_dir_all(&old);
                let i = Index::open_in_dir(&dest).map_err(AppError::internal)?;
                i.tokenizers().register(TOKENIZER, analyzer());
                i
            }
            _ => index,
        };
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()
            .map_err(AppError::internal)?;
        let (meta, names, months) = load_meta(pool, matter_id).await?;
        self.swap(Live {
            matter_id,
            index,
            reader,
            f,
            meta,
            custodian_names: names,
            months,
        })?;
        sqlx::query("UPDATE matters SET index_schema_version = $2, index_built_at = now(), index_doc_count = $3 WHERE id = $1")
            .bind(matter_id)
            .bind(INDEX_SCHEMA_VERSION)
            .bind(done as i32)
            .execute(pool)
            .await?;
        tracing::info!(
            matter_id,
            docs = done,
            ms = t0.elapsed().as_millis() as u64,
            "search index rebuilt"
        );
        Ok(done)
    }

    fn swap(&self, l: Live) -> AppResult<()> {
        *self
            .live
            .write()
            .map_err(|_| AppError::internal("index lock poisoned"))? = Some(Arc::new(l));
        Ok(())
    }
}

impl Live {
    fn parser(&self) -> QueryParser {
        let mut p = QueryParser::for_index(
            &self.index,
            vec![self.f.subject, self.f.body, self.f.filename],
        );
        p.set_conjunction_by_default();
        p
    }

    /// Parse the user query; Err(message) on a syntax error. Empty = all documents.
    pub fn parse(&self, q: &str) -> Result<Box<dyn Query>, String> {
        let q = q.trim();
        if q.is_empty() {
            return Ok(Box::new(AllQuery));
        }
        // Tantivy reads "a AND NOT b" as an empty conjunction; "a NOT b" is the same intent.
        let q = q.replace(" AND NOT ", " NOT ");
        self.parser()
            .parse_query(&q)
            .map_err(|e| format!("Could not parse the query: {e}"))
    }

    /// Matching (doc_id, bm25) for a parsed query (every match, unordered).
    pub fn matches(&self, query: &dyn Query, empty: bool) -> AppResult<Vec<(i64, f32)>> {
        if empty {
            return Ok(self.meta.keys().map(|&id| (id, 0.0)).collect());
        }
        let searcher = self.reader.searcher();
        let n = (searcher.num_docs() as usize).max(1);
        let top = searcher
            .search(query, &TopDocs::with_limit(n))
            .map_err(AppError::internal)?;
        let mut cols = HashMap::new();
        let mut out = Vec::with_capacity(top.len());
        for (score, addr) in top {
            let col = match cols.entry(addr.segment_ord) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(v) => v.insert(
                    searcher
                        .segment_reader(addr.segment_ord)
                        .fast_fields()
                        .u64("doc_id")
                        .map_err(AppError::internal)?,
                ),
            };
            if let Some(id) = col.first(addr.doc_id) {
                out.push((id as i64, score));
            }
        }
        Ok(out)
    }

    /// Term texts of the query that apply to body/subject/filename (for highlighting).
    pub fn highlight_terms(&self, query: &dyn Query) -> HashSet<String> {
        let mut out = HashSet::new();
        let fields = [self.f.body, self.f.subject, self.f.filename];
        query.query_terms(&mut |t: &Term, _| {
            if fields.contains(&t.field()) {
                if let Some(s) = t.value().as_str() {
                    out.insert(s.to_string());
                }
            }
        });
        out
    }

    /// UTF-16 [start, end) ranges of tokens of `text` whose normalized form is in `terms`.
    pub fn highlight(&self, text: &str, terms: &HashSet<String>) -> Vec<(usize, usize)> {
        if terms.is_empty() {
            return Vec::new();
        }
        let mut an = analyzer();
        let mut ts = an.token_stream(text);
        let mut ranges = Vec::new();
        while ts.advance() {
            let t = ts.token();
            if terms.contains(&t.text) {
                ranges.push((t.offset_from, t.offset_to));
            }
        }
        crate::domain::byte_ranges_to_utf16(text, &ranges)
    }

    /// Snippet around the first highlight (or the start), with UTF-16 highlight ranges.
    pub fn snippet(&self, text: &str, terms: &HashSet<String>) -> (String, Vec<(usize, usize)>) {
        let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut an = analyzer();
        let mut ts = an.token_stream(&flat);
        let mut ranges = Vec::new();
        while ts.advance() {
            let t = ts.token();
            if terms.contains(&t.text) {
                ranges.push((t.offset_from, t.offset_to));
            }
        }
        let first = ranges.first().map_or(0, |r| r.0);
        let mut start = first.saturating_sub(60);
        while !flat.is_char_boundary(start) {
            start -= 1;
        }
        // Begin at a word boundary.
        if start > 0 {
            if let Some(sp) = flat[start..].find(' ') {
                if start + sp < first {
                    start += sp + 1;
                }
            }
        }
        let mut end = (start + 220).min(flat.len());
        while !flat.is_char_boundary(end) {
            end += 1;
        }
        let frag = &flat[start..end];
        let rel: Vec<(usize, usize)> = ranges
            .iter()
            .filter(|r| r.0 >= start && r.1 <= end)
            .map(|r| (r.0 - start, r.1 - start))
            .collect();
        let prefix = if start > 0 { "…" } else { "" };
        let suffix = if end < flat.len() { "…" } else { "" };
        let text_out = format!("{prefix}{frag}{suffix}");
        let shift = crate::domain::utf16_len(prefix);
        let hl = crate::domain::byte_ranges_to_utf16(frag, &rel)
            .into_iter()
            .map(|(a, b)| (a + shift, b + shift))
            .collect();
        (text_out, hl)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ram_live() -> Live {
        let (sch, f) = schema();
        let index = Index::create_in_ram(sch);
        index.tokenizers().register(TOKENIZER, analyzer());
        let mut w: tantivy::IndexWriter = index.writer_with_num_threads(1, 15_000_000).unwrap();
        for (id, s, b) in [
            (
                1u64,
                "Penalty clause",
                "The penalty clause applies to late containers",
            ),
            (2, "Lunch", "Pizza on Friday"),
            (3, "Delay", "Containers held at the port, café closed"),
        ] {
            w.add_document(
                doc!(f.doc_id => id, f.subject => s, f.body => b, f.from => "a@coldwater.example"),
            )
            .unwrap();
        }
        w.commit().unwrap();
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()
            .unwrap();
        Live {
            matter_id: 1,
            index,
            reader,
            f,
            meta: HashMap::new(),
            custodian_names: vec![],
            months: vec![],
        }
    }

    #[test]
    fn query_syntax_and_highlights() {
        let l = ram_live();
        let ids = |q: &str| {
            let p = l.parse(q).unwrap();
            let mut v: Vec<i64> = l
                .matches(&*p, false)
                .unwrap()
                .into_iter()
                .map(|x| x.0)
                .collect();
            v.sort_unstable();
            v
        };
        assert_eq!(ids("containers"), vec![1, 3]);
        assert_eq!(ids("\"penalty clause\""), vec![1]);
        assert_eq!(ids("containers NOT penalty"), vec![3]);
        assert_eq!(ids("containers AND NOT penalty"), vec![3]);
        assert_eq!(ids("(pizza OR penalty) AND late"), vec![1]);
        assert_eq!(ids("subject:lunch"), vec![2]);
        assert_eq!(ids("from:coldwater"), vec![1, 2, 3]);
        assert_eq!(ids("CAFE"), vec![3], "ascii folding");
        assert!(l.parse("subject:(").is_err() || l.parse("nosuchfield:x").is_err());
        let p = l.parse("penalty containers").unwrap();
        let terms = l.highlight_terms(&*p);
        let text = "Late containers — penalty!";
        let hl = l.highlight(text, &terms);
        assert_eq!(hl, vec![(5, 15), (18, 25)]);
        let (snip, sh) = l.snippet(text, &terms);
        assert_eq!(snip, text);
        assert_eq!(sh, hl);
    }
}
