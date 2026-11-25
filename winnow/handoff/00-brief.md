# 00 — Brief: Winnow (slug `winnow`)

An open-source alternative inspired by **hosted e-discovery review platforms**. Never use any vendor's name,
logo, branding or copy.

## The core experience
A litigation support team at a small firm or a company's legal department runs one **matter** (a lawsuit or
investigation) through this loop:
1. **Ingest.** A custodian's mailbox (one person's email) is loaded. Every message and attachment becomes a
   document; an email plus its attachments is a **family**. Exact duplicates across custodians collapse to one
   reviewable copy that lists every custodian who held it.
2. **Organise.** Messages are grouped into **threads**. Within a thread, **inclusive** messages (ones whose text
   contains every earlier message they reply to) are marked, so reviewers can read the last message instead of
   all twenty. **Near-duplicates** (the same text with small changes: a forward, an edited draft, a different
   signature) are grouped with a similarity score.
3. **Search.** Full-text search with phrases, boolean operators, field filters (from, to, custodian, date range,
   has attachment, tag) and facet counts. A search can be saved and used as a review batch.
4. **Review.** A reviewer moves through documents with the keyboard and codes each one: Responsive / Not
   responsive, Privileged (attorney-client, work product) or not, Hot (key document), plus a short note.
   Coding a parent can apply to the whole family.
5. **Prioritize and validate.** A relevance model learns from the codes and reorders the queue so likely
   responsive documents come first. When the team wants to stop, an **elusion test** samples the unreviewed,
   predicted-not-responsive pile and estimates recall with a confidence interval.
6. **Produce.** The responsive, non-privileged set is exported with Bates numbers (sequential page/document
   stamps like `WIN000001`), a load file (CSV) and a **privilege log** (one line per withheld document: date,
   author, recipients, basis, description).

What customers pay for in the inspiring category: hosting and processing (priced per gigabyte per month),
search, review speed, defensible prioritized review, and production exports.

## Why the open-source version is better (the three promises)
1. **Your evidence, your disk, no per-gigabyte meter.** Everything lives in your Postgres plus a local search
   index you can rebuild from it. Storage cost is your disk. The data model, the coding history and every export
   are open and documented; nothing needs a vendor to read it back.
2. **Every grouping and flag explains itself.** Why is this in the thread (Message-ID / In-Reply-To chain, or
   subject + participants fallback)? Why is it a near-duplicate (shared shingles, Jaccard score, a word-level
   diff against the group's pivot)? Why is it flagged as possibly privileged (which counsel address, which
   phrase, which rule)? Why is it ranked here (the model's top contributing terms for this document)? Each has a
   "Why" panel with the actual inputs. Suggestions never code a document; a person does.
3. **A stop decision you can defend.** The elusion test shows its arithmetic: null-set size, sample size, hits
   found in the sample, elusion rate with a Wilson 95% interval, and the resulting recall range. On the built-in
   fictional corpus the true labels are known, so the Matter screen can also show actual recall next to the
   estimate, labelled "demo corpus only".

## Data: the fictional corpus is the default
- A deterministic generator (fixed seed, `WINNOW_CORPUS_SEED=42`, size `WINNOW_CORPUS_SIZE`, default 20000
  messages) builds one fictional matter: **"Harrow Bay Freight v. Coldwater Logistics"**, a contract and
  delayed-shipment dispute, over 18 months, ~24 custodians at the fictional company Coldwater Logistics.
- Every address uses a reserved `.example` domain (`coldwater.example`, `harrowbay.example`, outside counsel at
  `pellmaw-law.example`, vendors at other `.example` domains). Names are generated from neutral first/last name
  lists. No real person, company or address appears anywhere.
- The generator must produce, with known ground truth stored in a `corpus_truth` table (demo only, never shown
  in the review UI):
  - **Threads** of 2–25 messages with replies, reply-alls and forwards that quote earlier text, correct
    Message-ID / In-Reply-To / References headers on most, and ~10% with headers stripped (subject fallback).
  - **Exact duplicates**: the same message in several custodians' mailboxes (cc'd people), ~25% of messages.
  - **Near-duplicates**: draft versions of the same memo, forwards with a one-line note, signature changes.
  - **Attachments**: ~15% of messages carry 1–3 text-bearing attachments (`.txt`, `.csv`, `.md`, and
    "contract drafts" stored as extracted text with a `.docx` filename and a note that binary extraction is out
    of scope). Some attachments recur across families.
  - **Privileged threads**: ~3% of messages are with outside counsel or the in-house legal custodian, some
    marked "Privileged & Confidential", some not marked (so rules miss some), plus a few false-positive traps
    (a newsletter from a law firm, an email that says "legal" in an unrelated sense).
  - **Responsiveness**: ~12% of messages are truly responsive (about the shipment delays, the contract's
    penalty clause, the disputed invoices), from several topic templates with varied wording; the rest is
    ordinary business noise (lunch, IT tickets, HR announcements, unrelated customers).
  - **Hot documents**: ~40 planted key messages.
- Tests use `WINNOW_CORPUS_SIZE=400` so the per-test template DB stays small.

## Optional real-data import (Enron), never bundled
- A CLI subcommand `winnow-api import-maildir <path> --matter <name>` ingests a Maildir tree (one folder per
  custodian), and `scripts/import-enron.sh <path-to-extracted-maildir>` wraps it.
- The build never downloads, bundles, commits or fixtures any Enron data. Tests use a tiny fictional Maildir
  fixture (a dozen `.example` messages). The README section says the user supplies the public dataset
  themselves, that it contains real people's personal email, and that the elusion "actual recall" panel does
  not exist for imported data (no ground truth).

## Architecture (domain logic in ONE place: the Rust API)
- One Rust process (template's Axum + sqlx + Postgres 16). **Postgres is the source of truth** for documents,
  families, threads, duplicate groups, codes, batches, productions and the audit log.
- **Tantivy** (embedded Rust search library) holds the full-text index in `WINNOW_INDEX_DIR` (a Docker volume).
  It is derived data: on start, if the index is missing or its schema version differs, rebuild it from Postgres
  (20k documents must rebuild in well under a minute on 2 CPUs). Index writes happen only in the ingest path and
  in a single-writer task; coding changes do not reindex text (tags/codes filter through Postgres ids or a
  small fast-field update, ARCH decides and records why).
- `domain/` (pure, unit-tested, no IO): text normalization, threading, inclusive detection, exact-dup hashing
  (SHA-256 of normalized body + attachment hashes), near-dup (MinHash over 5-word shingles, LSH banding,
  threshold Jaccard ≥ 0.80, pivot = longest member), word-level diff for the near-dup "Why", privilege rules
  (counsel domains/addresses list, phrase list, participant rule; each hit records which rule fired), the
  relevance model (logistic regression trained by SGD on hashed unigram+bigram TF-IDF features, deterministic,
  retrained on demand or every 50 new codes; per-document explanation = top weighted terms), elusion sampling
  and Wilson intervals, Bates numbering, privilege-log line building, corpus generator.
- The frontend never re-implements any of this; it renders and formats.
- **Demo reviewer (simulator):** `POST /api/demo/auto-review {count, error_rate}` codes the next N queue
  documents from `corpus_truth` with the given error rate, so the demo can show the model learning and the
  elusion test without a person clicking a thousand documents. Available only for the generated corpus; the UI
  labels it "Demo reviewer". Its codes are recorded in the audit log as `demo-reviewer`.

## Screens (5 + sign-in)
1. **Search** — query bar (syntax help popover), facets on the left (custodian, year/month histogram, has
   attachment, coding status, tags), result list with highlighted snippets, family and thread counts per hit,
   "collapse duplicates" and "inclusive only" toggles, save search, "Review these" (creates a batch).
2. **Review** (signature) — three panes: queue on the left (batch or prioritized queue, with score), the
   document in the middle (headers, body with search-term highlights, attachments as tabs), coding panel on
   the right. Under the coding panel: **Thread** (tree with inclusive markers; click to jump), **Near-dups**
   (siblings with score; open a diff view), **Why** (privilege rule hits, ranking terms). Keyboard: `j`/`k`
   next/previous, `r` responsive, `n` not responsive, `p` privileged (then `a`/`w` basis), `h` hot, `f` toggle
   apply-to-family, `/` focus note, `t` thread pane, `d` diff with pivot, Enter save-and-next. Saving is
   optimistic with rollback and a toast on failure.
3. **Privilege** — the possibly-privileged queue (rule hits not yet confirmed), confirmed privileged documents,
   and the privilege log editor (per line: basis, description; date/author/recipients come from the document and
   are read-only), export privilege log as CSV.
4. **Productions** — create a production from a saved search or tag: preview counts (responsive, minus
   privileged, plus family members, minus duplicates) with the arithmetic shown; Bates prefix and start number;
   build runs as a background job with progress; download a zip with one text file per document named by Bates
   number, `loadfile.csv` (Bates begin/end, custodian, date, from, to, subject, family Bates range, hash) and
   `privilege_log.csv`. A production is immutable once built.
5. **Matter** — ingest summary (messages, attachments, families, threads, exact-dup savings %, near-dup groups,
   per-custodian counts), reindex button, relevance model card (codes trained on, last trained, score
   histogram, top positive/negative terms), **Validation** tab (run an elusion test: sample size picker,
   sampled docs go to a validation batch, then the result card with the full arithmetic), Demo reviewer
   controls (generated corpus only), and the audit log (who coded what, when; filter by user/action).

## SCOPE BOX (hard caps)
- ≤ 40 API endpoints (expect ~28). 5 screens + sign-in. ONE signature interaction: keyboard coding on Review
  with the Thread / Near-dup / Why panes.
- Text only: email bodies and text-bearing attachments. No OCR, no PDF/Office binary extraction, no image
  rendering, no native-file viewer, no redaction.
- One organisation, many matters in the schema but the UI may assume one active matter (matter switcher in
  the top bar only if it is cheap). Roles: admin and reviewer (seeded); no user-management UI.
- Productions are text + CSV load file + privilege log; no PDF/TIFF imaging, no Bates stamping on images.
- Seed: demo admin and two demo reviewers (`.env.example`), the generated corpus, a few saved searches, one
  batch partly coded by the demo reviewer, one finished production.
- OUT of scope: OCR, redaction, foreign-language detection or translation, audio/video, chat/Slack import,
  PST import (Maildir and the generator only), legal holds and custodian notices, any real LLM or embeddings
  (document in the README how an agent could use the REST API), multi-tenancy, SSO, real-time collaboration,
  email sending, billing.
- Not legal advice: the UI and README say Winnow suggests, people decide; privilege calls and the stop decision
  belong to the reviewing lawyers.

## Quality bar
Distinctive, calm, reading-first UI (this product is read for hours): generous line height for the document
pane, dense tables elsewhere, full light and dark themes, keyboard-first, axe clean, visible focus,
reduced motion respected. Performance targets on the 20k corpus, measured and written in the README honestly:
search p95 < 150 ms, next-document in Review < 100 ms, full reindex < 60 s, corpus generation + ingest < 3 min.
Security checklist as in the template and REVIEW lane. The Tantivy index volume is the only new storage:
DEPLOY_AWS.md uses one ECS task with the index on the task's ephemeral storage, rebuilt on start (say so).

## Stack
Rust (Axum + Tokio, sqlx, Tantivy) · Svelte 5 runes + TS strict + Tailwind 4 (Vite) · Postgres 16 ·
docker compose (api, web, db, index volume) · AWS deploy docs. Allowed new Rust crates: `tantivy`,
`mail-parser` (Maildir import), `rand_chacha` (deterministic generator), `zip` (production export),
`similar` (diffs). Anything else needs a line in ADR.md saying why.
