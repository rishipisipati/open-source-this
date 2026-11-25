//! Ingest pipeline: raw mailbox copies (generator or Maildir) -> normalize -> hash/dedupe ->
//! thread + inclusive -> near-dup -> privilege rules -> UNNEST bulk inserts (one transaction).
//! Ids are pre-allocated from the identity sequences so every row can be written in one statement.
//! Logs carry ids and counts only.

use std::collections::{BTreeSet, HashMap};

use sqlx::PgConnection;

use crate::domain::generator::{Corpus, RawMessage};
use crate::domain::normalize::{dedupe_key, normalize_body, sha256, subject_norm};
use crate::domain::{neardup, privilege, threading};
use crate::error::AppResult;

const SEP: &str = "\u{1f}";

struct Row {
    id: i64,
    kind: &'static str,
    family_id: i64,
    parent_id: Option<i64>,
    att_index: Option<i16>,
    custodian: usize,
    subject: String,
    subject_norm: String,
    from_addr: Option<String>,
    from_name: Option<String>,
    to: Vec<String>,
    cc: Vec<String>,
    bcc: Vec<String>,
    sent_at: Option<i64>,
    filename: Option<String>,
    mime: Option<String>,
    note: Option<String>,
    body: String,
    has_att: bool,
    message_id: Option<String>,
    in_reply_to: Option<String>,
    refs: Vec<String>,
    sha: [u8; 32],
    body_sha: [u8; 32],
    att_shas: Vec<[u8; 32]>,
    truth: Option<crate::domain::generator::Truth>,
    source_path: Option<String>,
}

async fn alloc(conn: &mut PgConnection, table: &str, n: usize) -> AppResult<Vec<i64>> {
    if n == 0 {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT nextval(pg_get_serial_sequence('{table}', 'id')) FROM generate_series(1, $1)"
    );
    Ok(sqlx::query_scalar::<_, i64>(&sql)
        .bind(n as i64)
        .fetch_all(&mut *conn)
        .await?)
}

fn join(v: &[String]) -> String {
    v.join(SEP)
}

fn ts(t: Option<i64>) -> Option<chrono::DateTime<chrono::Utc>> {
    t.and_then(|s| chrono::DateTime::from_timestamp(s, 0))
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct IngestStats {
    pub matter_id: i64,
    pub documents: usize,
    pub messages: usize,
    pub unique: usize,
    pub threads: usize,
    pub near_dup_groups: usize,
    pub privilege_hits: usize,
}

/// Ingest a whole corpus as a new matter inside the caller's transaction.
pub async fn ingest(
    conn: &mut PgConnection,
    corpus: &Corpus,
    is_demo: bool,
    seed: Option<i64>,
) -> AppResult<IngestStats> {
    let matter_id: i64 = sqlx::query_scalar(
        "INSERT INTO matters (name, is_demo, corpus_seed) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(&corpus.matter_name)
    .bind(is_demo)
    .bind(seed)
    .fetch_one(&mut *conn)
    .await?;
    let names: Vec<String> = corpus.custodians.iter().map(|c| c.name.clone()).collect();
    let emails: Vec<String> = corpus
        .custodians
        .iter()
        .map(|c| c.email.to_lowercase())
        .collect();
    let cust_ids: Vec<i64> = sqlx::query_scalar(
        "INSERT INTO custodians (matter_id, name, email) SELECT $1, n, e FROM UNNEST($2::text[], $3::text[]) WITH ORDINALITY AS u(n, e, o) ORDER BY o RETURNING id",
    )
    .bind(matter_id)
    .bind(&names)
    .bind(&emails)
    .fetch_all(&mut *conn)
    .await?;
    let n_docs: usize = corpus
        .messages
        .iter()
        .map(|m| 1 + m.attachments.len())
        .sum();
    let ids = alloc(conn, "documents", n_docs).await?;
    let rows = prepare(&corpus.messages, &ids);
    insert_all(conn, matter_id, &cust_ids, rows).await
}

fn prepare(msgs: &[RawMessage], ids: &[i64]) -> Vec<Row> {
    let mut rows = Vec::with_capacity(ids.len());
    let mut next = ids.iter().copied();
    let lower = |v: &[crate::domain::generator::Person]| {
        v.iter().map(|p| p.email.to_lowercase()).collect::<Vec<_>>()
    };
    for m in msgs {
        let Some(id) = next.next() else { break };
        let body = normalize_body(&m.body);
        let sn = subject_norm(&m.subject);
        let mut att_rows = Vec::new();
        for (i, a) in m.attachments.iter().enumerate() {
            let Some(aid) = next.next() else { break };
            let text = normalize_body(&a.text);
            let body_sha = sha256(text.as_bytes());
            let fname = a.filename.to_lowercase();
            let sha = dedupe_key(&text, &fname, &[]);
            att_rows.push(Row {
                id: aid,
                kind: "attachment",
                family_id: id,
                parent_id: Some(id),
                att_index: Some(i as i16),
                custodian: m.custodian,
                subject: String::new(),
                subject_norm: fname,
                from_addr: None,
                from_name: None,
                to: vec![],
                cc: vec![],
                bcc: vec![],
                sent_at: m.date,
                filename: Some(a.filename.clone()),
                mime: Some(a.mime.clone()),
                note: a.note.clone(),
                body: text,
                has_att: false,
                message_id: None,
                in_reply_to: None,
                refs: vec![],
                sha,
                body_sha,
                att_shas: vec![],
                truth: m.truth.clone(),
                source_path: None,
            });
        }
        let att_shas: Vec<[u8; 32]> = att_rows.iter().map(|r| r.sha).collect();
        rows.push(Row {
            id,
            kind: "message",
            family_id: id,
            parent_id: None,
            att_index: None,
            custodian: m.custodian,
            subject: m.subject.clone(),
            sha: dedupe_key(&body, &sn, &att_shas),
            body_sha: sha256(body.as_bytes()),
            subject_norm: sn,
            from_addr: m.from.as_ref().map(|p| p.email.to_lowercase()),
            from_name: m
                .from
                .as_ref()
                .map(|p| p.name.clone())
                .filter(|n| !n.is_empty()),
            to: lower(&m.to),
            cc: lower(&m.cc),
            bcc: lower(&m.bcc),
            sent_at: m.date,
            filename: None,
            mime: Some("message/rfc822".into()),
            note: None,
            body,
            has_att: !att_rows.is_empty(),
            message_id: m.message_id.clone(),
            in_reply_to: m.in_reply_to.clone(),
            refs: m.references.clone(),
            att_shas,
            truth: m.truth.clone(),
            source_path: m.source_path.clone(),
        });
        rows.extend(att_rows);
    }
    rows
}

async fn insert_all(
    conn: &mut PgConnection,
    matter_id: i64,
    cust_ids: &[i64],
    rows: Vec<Row>,
) -> AppResult<IngestStats> {
    let t0 = std::time::Instant::now();
    // Exact dups: group by dedupe hash; primary = lowest id (rows are in id order).
    let mut groups: Vec<([u8; 32], Vec<usize>)> = Vec::new();
    let mut gix: HashMap<[u8; 32], usize> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        let g = *gix.entry(r.sha).or_insert_with(|| {
            groups.push((r.sha, Vec::new()));
            groups.len() - 1
        });
        groups[g].1.push(i);
    }
    let group_ids = alloc(conn, "dup_groups", groups.len()).await?;
    let mut row_group = vec![0usize; rows.len()];
    for (g, (_, members)) in groups.iter().enumerate() {
        for &i in members {
            row_group[i] = g;
        }
    }
    let primary_of = |i: usize| groups[row_group[i]].1[0];
    let is_primary: Vec<bool> = (0..rows.len()).map(|i| primary_of(i) == i).collect();

    // Threading over unique messages.
    let prim_msgs: Vec<usize> = (0..rows.len())
        .filter(|&i| is_primary[i] && rows[i].kind == "message")
        .collect();
    let tin: Vec<threading::ThreadInput> = prim_msgs
        .iter()
        .map(|&i| {
            let r = &rows[i];
            let mut participants: BTreeSet<String> = r.to.iter().chain(&r.cc).cloned().collect();
            participants.extend(r.from_addr.clone());
            threading::ThreadInput {
                doc_id: r.id,
                message_id: r.message_id.clone(),
                in_reply_to: r.in_reply_to.clone(),
                references: r.refs.clone(),
                subject_norm: r.subject_norm.clone(),
                participants,
                sent_at: r.sent_at.unwrap_or(0),
                body: r.body.clone(),
                attachments: r.att_shas.clone(),
            }
        })
        .collect();
    let th = threading::thread(&tin);
    let thread_ids = alloc(conn, "threads", th.threads.len()).await?;
    let mut tinfo: HashMap<i64, &threading::ThreadOut> = HashMap::new();
    for o in &th.messages {
        tinfo.insert(o.doc_id, o);
    }

    // Near-dups over unique documents.
    let nd_in: Vec<neardup::NearDupInput> = (0..rows.len())
        .filter(|&i| is_primary[i])
        .map(|i| neardup::NearDupInput {
            doc_id: rows[i].id,
            text: rows[i].body.clone(),
        })
        .collect();
    let nd = neardup::group(&nd_in);
    let nd_ids = alloc(conn, "near_dup_groups", nd.len()).await?;
    let mut ndinfo: HashMap<i64, (i64, &neardup::Member)> = HashMap::new();
    for (g, grp) in nd.iter().enumerate() {
        for m in &grp.members {
            ndinfo.insert(m.doc_id, (nd_ids[g], m));
        }
    }

    // Privilege rules over unique documents.
    let rules = privilege::Rules::default();
    let (mut ph_doc, mut ph_rule, mut ph_detail, mut ph_field, mut ph_ev, mut ph_s, mut ph_e) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    for i in (0..rows.len()).filter(|&i| is_primary[i]) {
        let r = &rows[i];
        let subj = if r.kind == "attachment" {
            r.filename.clone().unwrap_or_default()
        } else {
            r.subject.clone()
        };
        for h in privilege::evaluate(
            &rules,
            &privilege::PrivInput {
                from: r.from_addr.as_deref(),
                to: &r.to,
                cc: &r.cc,
                bcc: &r.bcc,
                subject: &subj,
                body: &r.body,
            },
        ) {
            ph_doc.push(r.id);
            ph_rule.push(h.rule.to_string());
            ph_detail.push(h.rule_detail);
            ph_field.push(h.field.to_string());
            ph_ev.push(h.evidence.chars().take(200).collect::<String>());
            ph_s.push(h.start);
            ph_e.push(h.end);
        }
    }

    // ---- writes
    let t_ids: Vec<i64> = thread_ids.clone();
    let t_method: Vec<String> = th.threads.iter().map(|t| t.method.to_string()).collect();
    let t_subj: Vec<String> = th.threads.iter().map(|t| t.subject_norm.clone()).collect();
    let t_root: Vec<Option<String>> = th
        .threads
        .iter()
        .map(|t| t.root_message_id.clone())
        .collect();
    let t_mc: Vec<i32> = th.threads.iter().map(|t| t.message_count).collect();
    let t_ic: Vec<i32> = th.threads.iter().map(|t| t.inclusive_count).collect();
    sqlx::query(
        "INSERT INTO threads (id, matter_id, method, subject_norm, root_message_id, message_count, inclusive_count) OVERRIDING SYSTEM VALUE \
         SELECT i, $1, m, s, r, mc, ic FROM UNNEST($2::int8[], $3::text[], $4::text[], $5::text[], $6::int4[], $7::int4[]) AS u(i, m, s, r, mc, ic)",
    )
    .bind(matter_id)
    .bind(&t_ids)
    .bind(&t_method)
    .bind(&t_subj)
    .bind(&t_root)
    .bind(&t_mc)
    .bind(&t_ic)
    .execute(&mut *conn)
    .await?;

    let g_sha: Vec<Vec<u8>> = groups.iter().map(|g| g.0.to_vec()).collect();
    let g_prim: Vec<i64> = groups.iter().map(|g| rows[g.1[0]].id).collect();
    let g_cnt: Vec<i32> = groups.iter().map(|g| g.1.len() as i32).collect();
    sqlx::query(
        "INSERT INTO dup_groups (id, matter_id, sha256, primary_document_id, copy_count) OVERRIDING SYSTEM VALUE \
         SELECT i, $1, s, p, c FROM UNNEST($2::int8[], $3::bytea[], $4::int8[], $5::int4[]) AS u(i, s, p, c)",
    )
    .bind(matter_id)
    .bind(&group_ids)
    .bind(&g_sha)
    .bind(&g_prim)
    .bind(&g_cnt)
    .execute(&mut *conn)
    .await?;

    let n_pivot: Vec<i64> = nd.iter().map(|g| g.pivot).collect();
    let n_cnt: Vec<i32> = nd.iter().map(|g| g.members.len() as i32).collect();
    sqlx::query(
        "INSERT INTO near_dup_groups (id, matter_id, pivot_document_id, member_count, threshold) OVERRIDING SYSTEM VALUE \
         SELECT i, $1, p, c, $4 FROM UNNEST($2::int8[], $3::int8[], $5::int4[]) AS u(i, p, c)",
    )
    .bind(matter_id)
    .bind(&nd_ids)
    .bind(&n_pivot)
    .bind(neardup::THRESHOLD as f32)
    .bind(&n_cnt)
    .execute(&mut *conn)
    .await?;

    // documents: one UNNEST statement (array columns passed as unit-separator-joined text).
    let n = rows.len();
    let mut c = DocCols::with_capacity(n);
    for (i, r) in rows.iter().enumerate() {
        let p = primary_of(i);
        let prim_id = rows[p].id;
        // Copies inherit their primary's thread placement.
        let t = if r.kind == "message" {
            tinfo.get(&prim_id).copied()
        } else {
            None
        };
        c.id.push(r.id);
        c.custodian.push(cust_ids[r.custodian]);
        c.kind.push(r.kind.to_string());
        c.family.push(r.family_id);
        c.parent.push(r.parent_id);
        c.att_index.push(r.att_index);
        c.thread
            .push(t.and_then(|t| t.thread).map(|x| thread_ids[x]));
        let in_thread = t.is_some_and(|t| t.thread.is_some());
        c.thread_parent
            .push(t.and_then(|t| t.parent).filter(|_| in_thread));
        c.thread_reason
            .push(t.map(|t| t.reason.as_str().to_string()));
        c.thread_pos
            .push(t.filter(|_| in_thread).map(|t| t.position));
        c.thread_depth
            .push(t.filter(|_| in_thread).map(|t| t.depth));
        c.inclusive.push(t.is_none_or(|t| t.inclusive));
        c.inclusive_reason
            .push(t.and_then(|t| t.inclusive_reason.clone()));
        c.dup_group.push(group_ids[row_group[i]]);
        c.is_primary.push(is_primary[i]);
        let nd = if is_primary[i] {
            ndinfo.get(&r.id)
        } else {
            None
        };
        c.nd_group.push(nd.map(|x| x.0));
        c.nd_score.push(nd.map(|x| x.1.jaccard as f32));
        c.nd_shared.push(nd.map(|x| x.1.shared));
        c.nd_union.push(nd.map(|x| x.1.union));
        c.sha.push(r.sha.to_vec());
        c.body_sha.push(r.body_sha.to_vec());
        c.message_id.push(r.message_id.clone());
        c.in_reply_to.push(r.in_reply_to.clone());
        c.refs.push(join(&r.refs));
        c.subject.push(r.subject.clone());
        c.from_addr.push(r.from_addr.clone());
        c.from_name.push(r.from_name.clone());
        c.to.push(join(&r.to));
        c.cc.push(join(&r.cc));
        c.bcc.push(join(&r.bcc));
        c.sent_at.push(ts(r.sent_at));
        c.filename.push(r.filename.clone());
        c.mime.push(r.mime.clone());
        c.note.push(r.note.clone());
        c.size.push(r.body.len() as i32);
        c.has_att.push(r.has_att);
        c.source.push(r.source_path.clone());
        c.body.push(r.body.clone());
    }
    sqlx::query(
        "INSERT INTO documents (id, matter_id, custodian_id, kind, family_id, parent_id, attachment_index, thread_id, thread_parent_id, \
           thread_reason, thread_position, thread_depth, is_inclusive, inclusive_reason, dup_group_id, is_primary, near_dup_group_id, \
           near_dup_score, near_dup_shared_shingles, near_dup_union_shingles, sha256, body_sha256, message_id, in_reply_to, references_ids, \
           subject, from_addr, from_name, to_addrs, cc_addrs, bcc_addrs, sent_at, filename, mime_type, extraction_note, size_bytes, \
           has_attachments, source_path, body_text) \
         SELECT id, $1, cu, k, fa, pa, ai, th, tp, tr, tpos, td, inc, ir, dg, ip, ng, ns, nsh, nun, sh, bsh, mid, irt, \
           string_to_array(refs, chr(31)), su, fa2, fn, string_to_array(t, chr(31)), string_to_array(c, chr(31)), string_to_array(b, chr(31)), \
           sa, fname, mi, nt, sz, ha, src, body \
         FROM UNNEST($2::int8[], $3::int8[], $4::text[], $5::int8[], $6::int8[], $7::int2[], $8::int8[], $9::int8[], $10::text[], $11::int4[], \
           $12::int2[], $13::bool[], $14::text[], $15::int8[], $16::bool[], $17::int8[], $18::float4[], $19::int4[], $20::int4[], $21::bytea[], \
           $22::bytea[], $23::text[], $24::text[], $25::text[], $26::text[], $27::text[], $28::text[], $29::text[], $30::text[], $31::text[], \
           $32::timestamptz[], $33::text[], $34::text[], $35::text[], $36::int4[], $37::bool[], $38::text[], $39::text[]) \
         AS u(id, cu, k, fa, pa, ai, th, tp, tr, tpos, td, inc, ir, dg, ip, ng, ns, nsh, nun, sh, bsh, mid, irt, refs, su, fa2, fn, t, c, b, \
           sa, fname, mi, nt, sz, ha, src, body)",
    )
    .bind(matter_id)
    .bind(&c.id)
    .bind(&c.custodian)
    .bind(&c.kind)
    .bind(&c.family)
    .bind(&c.parent)
    .bind(&c.att_index)
    .bind(&c.thread)
    .bind(&c.thread_parent)
    .bind(&c.thread_reason)
    .bind(&c.thread_pos)
    .bind(&c.thread_depth)
    .bind(&c.inclusive)
    .bind(&c.inclusive_reason)
    .bind(&c.dup_group)
    .bind(&c.is_primary)
    .bind(&c.nd_group)
    .bind(&c.nd_score)
    .bind(&c.nd_shared)
    .bind(&c.nd_union)
    .bind(&c.sha)
    .bind(&c.body_sha)
    .bind(&c.message_id)
    .bind(&c.in_reply_to)
    .bind(&c.refs)
    .bind(&c.subject)
    .bind(&c.from_addr)
    .bind(&c.from_name)
    .bind(&c.to)
    .bind(&c.cc)
    .bind(&c.bcc)
    .bind(&c.sent_at)
    .bind(&c.filename)
    .bind(&c.mime)
    .bind(&c.note)
    .bind(&c.size)
    .bind(&c.has_att)
    .bind(&c.source)
    .bind(&c.body)
    .execute(&mut *conn)
    .await?;

    // Holders: every custodian with a copy of each primary.
    let (mut dc_doc, mut dc_cust, mut dc_src) = (Vec::new(), Vec::new(), Vec::new());
    for (_, members) in &groups {
        let prim = rows[members[0]].id;
        let mut seen = BTreeSet::new();
        for &i in members {
            if seen.insert(rows[i].custodian) {
                dc_doc.push(prim);
                dc_cust.push(cust_ids[rows[i].custodian]);
                dc_src.push(rows[i].id);
            }
        }
    }
    sqlx::query("INSERT INTO doc_custodians (document_id, custodian_id, source_document_id) SELECT * FROM UNNEST($1::int8[], $2::int8[], $3::int8[])")
        .bind(&dc_doc)
        .bind(&dc_cust)
        .bind(&dc_src)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO privilege_hits (document_id, rule, rule_detail, field, evidence, start_offset, end_offset) \
         SELECT * FROM UNNEST($1::int8[], $2::text[], $3::text[], $4::text[], $5::text[], $6::int4[], $7::int4[])",
    )
    .bind(&ph_doc)
    .bind(&ph_rule)
    .bind(&ph_detail)
    .bind(&ph_field)
    .bind(&ph_ev)
    .bind(&ph_s)
    .bind(&ph_e)
    .execute(&mut *conn)
    .await?;
    let truth: Vec<&Row> = rows.iter().filter(|r| r.truth.is_some()).collect();
    if !truth.is_empty() {
        let tid: Vec<i64> = truth.iter().map(|r| r.id).collect();
        let tt = |f: fn(&crate::domain::generator::Truth) -> bool| {
            truth
                .iter()
                .map(|r| r.truth.as_ref().is_some_and(f))
                .collect::<Vec<bool>>()
        };
        let topic: Vec<String> = truth
            .iter()
            .map(|r| r.truth.as_ref().map_or("", |t| t.topic).to_string())
            .collect();
        let tk: Vec<Option<String>> = truth
            .iter()
            .map(|r| r.truth.as_ref().and_then(|t| t.thread_key.clone()))
            .collect();
        let nk: Vec<Option<String>> = truth
            .iter()
            .map(|r| r.truth.as_ref().and_then(|t| t.near_dup_key.clone()))
            .collect();
        sqlx::query(
            "INSERT INTO corpus_truth (document_id, matter_id, responsive, privileged, hot, topic, thread_key, near_dup_key) \
             SELECT d, $1, r, p, h, t, tk, nk FROM UNNEST($2::int8[], $3::bool[], $4::bool[], $5::bool[], $6::text[], $7::text[], $8::text[]) AS u(d, r, p, h, t, tk, nk)",
        )
        .bind(matter_id)
        .bind(&tid)
        .bind(tt(|t| t.responsive))
        .bind(tt(|t| t.privileged))
        .bind(tt(|t| t.hot))
        .bind(&topic)
        .bind(&tk)
        .bind(&nk)
        .execute(&mut *conn)
        .await?;
    }
    let stats = IngestStats {
        matter_id,
        documents: n,
        messages: rows.iter().filter(|r| r.kind == "message").count(),
        unique: groups.len(),
        threads: th.threads.len(),
        near_dup_groups: nd.len(),
        privilege_hits: ph_doc.len(),
    };
    sqlx::query("INSERT INTO audit_log (matter_id, actor, action, target_kind, target_id, detail) VALUES ($1, 'system', 'ingest', 'matter', $1, $2)")
        .bind(matter_id)
        .bind(serde_json::to_value(stats).unwrap_or_default())
        .execute(&mut *conn)
        .await?;
    tracing::info!(
        matter_id,
        documents = n,
        unique = stats.unique,
        threads = stats.threads,
        near_dup_groups = stats.near_dup_groups,
        ms = t0.elapsed().as_millis() as u64,
        "ingest complete"
    );
    Ok(stats)
}

#[derive(Default)]
struct DocCols {
    id: Vec<i64>,
    custodian: Vec<i64>,
    kind: Vec<String>,
    family: Vec<i64>,
    parent: Vec<Option<i64>>,
    att_index: Vec<Option<i16>>,
    thread: Vec<Option<i64>>,
    thread_parent: Vec<Option<i64>>,
    thread_reason: Vec<Option<String>>,
    thread_pos: Vec<Option<i32>>,
    thread_depth: Vec<Option<i16>>,
    inclusive: Vec<bool>,
    inclusive_reason: Vec<Option<String>>,
    dup_group: Vec<i64>,
    is_primary: Vec<bool>,
    nd_group: Vec<Option<i64>>,
    nd_score: Vec<Option<f32>>,
    nd_shared: Vec<Option<i32>>,
    nd_union: Vec<Option<i32>>,
    sha: Vec<Vec<u8>>,
    body_sha: Vec<Vec<u8>>,
    message_id: Vec<Option<String>>,
    in_reply_to: Vec<Option<String>>,
    refs: Vec<String>,
    subject: Vec<String>,
    from_addr: Vec<Option<String>>,
    from_name: Vec<Option<String>>,
    to: Vec<String>,
    cc: Vec<String>,
    bcc: Vec<String>,
    sent_at: Vec<Option<chrono::DateTime<chrono::Utc>>>,
    filename: Vec<Option<String>>,
    mime: Vec<Option<String>>,
    note: Vec<Option<String>>,
    size: Vec<i32>,
    has_att: Vec<bool>,
    source: Vec<Option<String>>,
    body: Vec<String>,
}

impl DocCols {
    fn with_capacity(_n: usize) -> Self {
        Self::default()
    }
}

// ------------------------------------------------------------------ Maildir import

/// Read a Maildir tree: one top-level folder per custodian; every regular file below it is a
/// message (cur/, new/, or any nested folder such as Enron's `sent_items/`).
pub fn read_maildir(root: &std::path::Path, matter: &str) -> std::io::Result<Corpus> {
    use crate::domain::generator::{Person, RawAttachment};
    use mail_parser::MimeHeaders;
    let mut custodians = Vec::new();
    let mut messages = Vec::new();
    let mut dirs: Vec<_> = std::fs::read_dir(root)?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for dir in dirs {
        let folder = dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut files = Vec::new();
        let mut stack = vec![dir.clone()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d)?.filter_map(Result::ok) {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.is_file()
                    && !p
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                {
                    files.push(p);
                }
            }
        }
        files.sort();
        let ci = custodians.len();
        let mut from_counts: HashMap<String, usize> = HashMap::new();
        let mut from_names: HashMap<String, String> = HashMap::new();
        for f in files {
            let raw = std::fs::read(&f)?;
            let Some(msg) = mail_parser::MessageParser::default().parse(&raw) else {
                continue;
            };
            let conv = |a: Option<&mail_parser::Address>| -> Vec<Person> {
                a.map(|a| {
                    a.iter()
                        .filter_map(|x| {
                            x.address().map(|e| Person {
                                name: x.name().map(str::to_string).unwrap_or_default(),
                                email: e.to_lowercase(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
            };
            let from = conv(msg.from()).into_iter().next();
            if let Some(p) = &from {
                *from_counts.entry(p.email.clone()).or_default() += 1;
                if !p.name.is_empty() {
                    from_names
                        .entry(p.email.clone())
                        .or_insert_with(|| p.name.clone());
                }
            }
            let mut attachments = Vec::new();
            for part in msg.attachments() {
                let fname = part
                    .attachment_name()
                    .unwrap_or("attachment.txt")
                    .to_string();
                let ctype = part
                    .content_type()
                    .map(|c| format!("{}/{}", c.ctype(), c.subtype().unwrap_or("plain")))
                    .unwrap_or_else(|| "text/plain".into());
                let text = part.text_contents().map(str::to_string);
                attachments.push(RawAttachment {
                    filename: fname,
                    mime: ctype,
                    note: text
                        .is_none()
                        .then(|| "binary attachment: text extraction is out of scope".to_string()),
                    text: text.unwrap_or_default(),
                });
            }
            let refs: Vec<String> = msg
                .references()
                .as_text_list()
                .map(|l| l.iter().map(|s| format!("<{s}>")).collect())
                .unwrap_or_default();
            messages.push(RawMessage {
                custodian: ci,
                message_id: msg.message_id().map(|s| format!("<{s}>")),
                in_reply_to: msg.in_reply_to().as_text().map(|s| format!("<{s}>")),
                references: refs,
                subject: msg.subject().unwrap_or("").to_string(),
                from,
                to: conv(msg.to()),
                cc: conv(msg.cc()),
                bcc: conv(msg.bcc()),
                date: msg.date().map(|d| d.to_timestamp()),
                body: msg.body_text(0).map(|b| b.to_string()).unwrap_or_default(),
                attachments,
                truth: None,
                source_path: f
                    .strip_prefix(root)
                    .ok()
                    .map(|p| p.to_string_lossy().to_string()),
            });
        }
        // Custodian address: the most frequent sender in their own mailbox.
        let email = from_counts
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .map(|(e, _)| e.clone())
            .unwrap_or_else(|| format!("{}@maildir.invalid", folder.to_lowercase()));
        let name = from_names
            .get(&email)
            .cloned()
            .unwrap_or_else(|| folder.clone());
        custodians.push(Person { name, email });
    }
    Ok(Corpus {
        matter_name: matter.to_string(),
        custodians,
        messages,
    })
}
