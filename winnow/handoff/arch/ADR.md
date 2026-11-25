# ADR — Winnow architecture (frozen with openapi.yaml + schema.sql)

## 1. Boundaries
- One Rust process (Axum + Tokio + sqlx). Layers: `http/` (extract, authorize, map errors) → `store/` (SQL only)
  and `search/` (Tantivy only) → `domain/` (pure, no IO, unit-tested: normalize, threading, inclusive, hashing,
  MinHash/LSH, diff, privilege rules, model, elusion/Wilson, Bates, privilege-log lines, corpus generator).
  `jobs/` runs background tasks. The frontend renders server data only; it never recomputes scores, diffs,
  dedupe, intervals or Bates numbers.
- One active matter: every route resolves the matter server-side (lowest id, or `WINNOW_ACTIVE_MATTER`). The
  schema is multi-matter; ids from other matters return 404.
- Roles: `users.role` admin|reviewer (added in 0002). Admin-only: reindex, train, productions create, demo reviewer,
  validations create. Reviewers: search, code, privilege log, record validation items.
- New crates beyond the brief's list: none. MinHash uses `std` hashing with fixed seeds (SipHash keyed); `sha2`
  is already in the template for sessions.

## 2. Postgres vs Tantivy
- Postgres is the source of truth for everything (documents incl. body text, groups, codes, batches, scores,
  productions, audit). Tantivy (`WINNOW_INDEX_DIR/<matter_id>/`) is derived, rebuildable, never backed up.
- Index schema (one Tantivy doc per document copy): `doc_id` (u64 fast+indexed), `matter_id`, `custodian_id`
  (u64 fast, multi: all holders via doc_custodians), `is_primary` (bool fast), `is_inclusive`, `kind`,
  `has_attachment`, `month` (u64 fast YYYYMM), `sent_at` (date fast), text: `subject`, `body`, `from`, `to`,
  `cc`, `filename`, `custodian` (names); positions on, no stemming (exact legal terms), lowercase + ASCII-fold.
- Snippets/highlights: Tantivy `SnippetGenerator` needs stored text, so `body` IS stored (≈ 60 MB for 20k docs,
  acceptable). The server converts byte offsets to UTF-16 offsets before returning `highlights`. Document-pane
  highlights (`?q=`) are computed from the parsed query's terms against the Postgres body (no Tantivy call).
- Versioning: `const INDEX_SCHEMA_VERSION: u32` in code, written to `meta_winnow.json` in the index dir and to
  `matters.index_schema_version`. On start: missing dir, unreadable meta, version mismatch, or doc count ≠
  Postgres copy count → rebuild. Rebuild writes into `<dir>.building`, then atomic rename over the old dir, then
  reader reload. Searches keep using the old reader until the swap (no downtime).
- Rebuild throughput: stream `documents` in id order (keyset pages of 2,000, one query each), writer with 2
  threads and 200 MB heap, one commit at the end. Target < 20 s for 24k copies on 2 CPUs (budget 60 s).

## 3. How coding filters combine with search (and why)
- Codes are NOT indexed. Coding changes every few seconds per reviewer; indexing them would need a Tantivy
  commit + reader reload per save (tens of ms, single writer contention, facets stale until reload) and would
  make the index a second source of truth for decisions that must be auditable.
- Search request flow (≤ 2 SQL queries + 1 Tantivy search):
  1. If any coding filter (`coding_status`, `privileged`, `hot`, `tags`) is set: ONE SQL query returns the
     matching primary doc ids for the matter (`codes` indexes; `uncoded` = primaries NOT IN codes — computed as
     complement of the coded set). Build a `Vec<u64>` bitset over doc_id (20k docs = 2.5 KB).
  2. Tantivy query = parsed text query AND fast-field filters (custodian, date range, kind, has_attachment,
     `is_primary` when collapse_duplicates, `is_inclusive OR kind=attachment` when inclusive_only). A custom
     collector drops docs not in the bitset, collects top-K by BM25/date/score, and counts custodian / month /
     has_attachment facets from fast fields over the full filtered set.
  3. ONE SQL query for the page (≤ 200 ids): codes, scores, family/thread/dup counts, from/to/date, holders;
     the coding_status + tags facets are computed in the same statement over the full hit-id array
     (`WHERE document_id = ANY($1)` with ≤ 24k ids, measured < 15 ms) — copies map to their primary's codes.
- Sort `score` uses Postgres doc_scores (current run) loaded into an in-memory `HashMap<doc_id, f32>` cached per
  model run (refreshed after train), so ranking by score stays inside the collector.
- Cursor for search = base64 `offset:N` (results are recomputed per page; stable enough because codes don't
  change ranking); for lists = base64 of the last keyset tuple.

## 4. Single-writer index task
- One `IndexWriter` per matter owned by a Tokio task; others send `IndexCmd::{Upsert(Vec<DocRow>), Rebuild,
  Shutdown}` over an mpsc channel (capacity 8). Only ingest and reindex send commands; coding never does.
  The task commits after each batch and reloads the shared `IndexReader` (`ReloadPolicy::Manual`).

## 5. Background jobs
- In-process Tokio tasks, one table `jobs` for progress (polled via `GET /api/jobs/{id}`). Progress updates are
  throttled (every 2% or 500 ms). At most one running job per (matter, kind): checked inside the INSERT
  transaction with `SELECT ... FOR UPDATE` on the matter row → 409 otherwise. On startup, `running|queued` jobs
  are marked `failed` with error "interrupted by restart" (productions in `building` → `failed`).
- Kinds: `ingest` (generator/Maildir → normalize → hash/dedupe → thread → near-dup → privilege rules → bulk
  UNNEST inserts → index), `reindex`, `train` (also auto-triggered when `codes_since_train` reaches 50),
  `production` (select, Bates-number, write zip to `WINNOW_EXPORT_DIR/<prod_id>.zip` streaming, sha256,
  flip status to complete in one statement), `auto_review` (demo reviewer, codes via the same store function
  as PUT codes with actor `demo-reviewer`).
- Productions are immutable once `complete` (DB trigger blocks UPDATE). Bates ranges must not overlap another
  production with the same prefix (checked at create, 409).

## 6. Domain rules and numerics
- Dedupe key: SHA-256 over normalized body (NFC, CRLF→LF, trailing whitespace trimmed, signature kept) +
  subject_norm + sorted attachment SHA-256s. Primary copy = lowest document id of the group. Codes attach to the
  primary; copies read their primary's codes; queues, batches, model, elusion and productions use primaries only.
- Threading: Message-ID / In-Reply-To / References first; else subject_norm + participant overlap ≥ 1 + within
  30 days (`subject_fallback`). Inclusive = no later message in the thread quotes all of its text, or it has an
  attachment no later message carries.
- Near-dup: 5-word shingles, 128 MinHash permutations, LSH 32 bands × 4 rows, candidates verified by EXACT
  Jaccard ≥ 0.80 vs the pivot (= longest member); stored score is the exact Jaccard; shared/union counts stored.
- Relevance model: hashed (2^18) unigram+bigram TF-IDF, logistic regression, SGD 8 epochs, L2 1e-4, seed fixed,
  examples ordered by doc id → deterministic. Doc explanation = top 8 |w·x| contributions. Scores stored in
  doc_scores; only current + previous run kept.
- Elusion: null set N = uncoded primaries with score < cutoff (0.5) at creation; simple random sample of n
  (ChaCha seeded, seed stored). p = x/n. Wilson 95% (z = 1.96):
  `(p + z²/2n ± z·sqrt(p(1−p)/n + z²/4n²)) / (1 + z²/n)`. Missed = N·p (low/high from the CI, rounded to nearest
  integer). R = primaries coded responsive at creation. Recall point = R/(R+N·p); range [R/(R+N·hi), R/(R+N·lo)].
  Reference values (tests): N=15204, n=385, x=7, R=2190 → p 1.818%, CI 0.883–3.705%, missed 134–563 (design copy
  says 564: use the computed, rounded 563), recall 79.5–94.2%. Actual recall (demo only) = R_true_found /
  responsive in corpus_truth, labelled "demo corpus only".
- Bates: `PREFIX` (`^[A-Z]{2,10}$`, default `WIN`) + 6-digit zero-padded number, e.g. `WIN000001`; one number per
  produced document; order = family order (parent then attachments by index) by parent sent_at, id. Family range
  = first..last Bates of the family. Max 999999 → 422 if exceeded.
- Production arithmetic: responsive_in_source (primaries in source coded responsive) − privileged + family
  members (non-privileged parents/attachments of those) − duplicates (members that are copies of an included
  primary) = to_produce. Privileged documents go to privilege_log.csv.
- Privilege log line auto-created (default description by basis) when a document is coded privileged; deleted
  only explicitly. CSV columns: date, author, recipients, basis, description, doc_id. All CSVs: RFC 4180, UTF-8,
  cells starting with `= + - @` prefixed with `'` (formula injection).

## 7. Performance budget (20k corpus, 2 CPUs)
| Hot path | Budget p95 | Queries |
|---|---|---|
| POST /api/search | 150 ms | 1 Tantivy + ≤ 2 SQL (coding-filter ids; page hydrate + coding facets) |
| GET /api/queue/next | 100 ms (server ≤ 25 ms) | 3 SQL: next row (batch_items PK / doc_scores rank idx), document+codes+custodian (PK), family+holders (one UNION query) |
| GET /api/documents/{id} | 50 ms | 2 SQL (+ in-memory highlight) |
| GET thread / near-dups / why | 30 ms each | 1–2 SQL each (thread idx, near_dup idx, privilege_hits idx + doc_scores PK) |
| PUT codes (family ≤ 10) | 50 ms | 1 tx: SELECT FOR UPDATE, UPSERT codes (UNNEST), INSERT code_events (UNNEST), INSERT audit, UPDATE matter counter |
| GET /api/batches/{id}/queue | 50 ms | 2 SQL (page + coded/total counts) |
| Full reindex | 60 s (target 20 s) | keyset pages of 2,000 |
| Generate + ingest 20k | 3 min | UNNEST bulk inserts in 5,000-row chunks, one transaction per stage |
| Train | 10 s | 1 SQL read training set, 1 COPY-style UNNEST insert of scores |
The frontend prefetches the next 2 documents via `/api/queue/next` (design spec).

## 8. Risks
- `ANY($ids)` with 24k ids for coding facets: measured target < 15 ms; fallback = compute facets from the
  in-memory bitsets (one per status, rebuilt per search from the step-1 query).
- Stored body in Tantivy doubles text storage (~60 MB): acceptable; documented in README.
- Startup rebuild on ECS ephemeral storage delays readiness by the rebuild time; healthcheck reports "indexing"
  (healthcheck stays unhealthy until the first index is ready; later rebuilds swap atomically with no downtime).
- Highlight offset units: UTF-16 chosen for direct JS slicing; BACKEND must convert from Tantivy byte offsets.
- Contract deviations from design/spec.md (FRONTEND note): snippets are `{text, highlights[]}` not `snippet_html`;
  privilege log keyed `/api/privilege/log/{docId}` with JSON or `?format=csv`; suggestions/confirmed are one
  endpoint with `status`; coding write is `PUT /api/documents/{id}/codes`; privileged values are
  `attorney_client|work_product` (not ac/wp); elusion is `POST /api/validations`; audit uses `cursor` not `before`;
  next-document is `GET /api/queue/next`; display ids like `WIN-DOC-004812` are formatted client-side from `id`.
