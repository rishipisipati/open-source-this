# Winnow

> A self-hosted legal e-discovery review workbench for small litigation teams: ingest a custodian's email,
> deduplicate and thread it, search it, code it with the keyboard, and produce the responsive set with Bates
> numbers and a privilege log.

To winnow is to separate grain from chaff. Winnow suggests; people decide. Privilege calls and the decision to
stop reviewing belong to the reviewing lawyers. Nothing here is legal advice.

## What it is
A litigation support team runs one **matter** (a lawsuit or investigation) through a loop:
1. **Ingest** a mailbox. Every message and attachment becomes a document, and an email plus its attachments is a *family*.
2. **Organise** it. Exact duplicates collapse to one copy that lists every holder, messages are grouped into threads with *inclusive* messages marked, and near-duplicates are grouped with a similarity score.
3. **Search** with phrases, boolean operators, field filters and facets.
4. **Review** with the keyboard. Code each document Responsive / Not responsive, Privileged (attorney-client or work product) and Hot, and add a note.
5. **Prioritize and validate.** A relevance model reorders the queue, and an **elusion test** estimates recall before you stop.
6. **Produce.** Export a Bates-numbered text production with a CSV load file and a privilege log.

The built-in demo is a deterministic, entirely fictional matter, *Harrow Bay Freight v. Coldwater Logistics*: 20,000 messages from 24 custodians, all on `.example` domains.

## Inspiration
Category: hosted e-discovery review platforms, the ones that host, process, search and produce litigation
documents and are typically priced per gigabyte per month. Winnow is an open-source alternative inspired by that
category. It is not affiliated with any vendor and uses none of their names, branding or copy.

## The three promises
1. **Your evidence, your disk, no per-gigabyte meter.** Everything lives in your Postgres plus a local Tantivy
   search index that is derived data. The index is rebuilt from Postgres on start whenever it is missing or out
   of date, which takes about 0.5 s for 22k documents. The schema (`api/migrations/0002_domain.sql`), the
   append-only coding history (`code_events`) and every export are open and documented.
2. **Every grouping and flag explains itself.** The Review screen's *Why* pane answers four questions with the
   actual inputs:
   - **Thread:** why the message is in the thread, by Message-ID / In-Reply-To chain or by the subject + participants fallback.
   - **Near-duplicate:** why it is a near-duplicate, with shared shingles, the Jaccard score, and a word-level diff against the group's pivot (`d`).
   - **Privilege:** why it is flagged as possibly privileged, naming the counsel address, phrase or participant rule that fired.
   - **Ranking:** why it is ranked where it is, from the model's top contributing terms.

   Suggestions never code a document.
3. **A stop decision you can defend.** The elusion test (Matter → Validation) shows its arithmetic: null-set size,
   sample size, hits in the sample, the elusion rate with a Wilson 95% interval, and the resulting recall range.
   On the demo corpus the true labels are known, so the actual recall is shown next to the estimate, labelled
   *demo corpus only*.

## Screenshots
| Light | Dark |
|---|---|
| ![Review](docs/screenshots/review-light.png) | ![Review](docs/screenshots/review-dark.png) |
| ![Search](docs/screenshots/search-light.png) | ![Search](docs/screenshots/search-dark.png) |
| ![Privilege](docs/screenshots/privilege-light.png) | ![Privilege](docs/screenshots/privilege-dark.png) |
| ![Productions](docs/screenshots/productions-light.png) | ![Productions](docs/screenshots/productions-dark.png) |
| ![Matter](docs/screenshots/matter-light.png) | ![Matter](docs/screenshots/matter-dark.png) |
| ![Sign in](docs/screenshots/signin-light.png) | ![Sign in](docs/screenshots/signin-dark.png) |

Review keys: `j`/`k` next/previous, `r` responsive, `n` not responsive, `p` privileged (then `a`/`w` for the
basis), `h` hot, `f` apply to family, `/` note, `t` thread, `d` diff with pivot, Enter save-and-next, `?` all keys.

## Architecture
All domain logic lives in one place, the Rust API. The frontend renders and formats, and never re-implements a rule.
- **api/**: Rust (Axum 0.8, Tokio, sqlx 0.8, Postgres 16, Tantivy).
  - Plumbing: cookie sessions (argon2id, sliding expiry), Origin-check CSRF, a login rate limit, and problem+json errors.
  - Contract: `handoff/arch/openapi.yaml` (39 operations). Every operation has happy and error tests whose response bodies are validated against it.
  - `src/domain/`: pure and unit-tested. It covers:
    - text normalization;
    - threading and inclusive detection;
    - exact-dup hashing (SHA-256 of normalized body + attachment hashes);
    - near-dup (MinHash over 5-word shingles, LSH banding, Jaccard ≥ 0.80, pivot = longest member);
    - word diff;
    - privilege rules (counsel domains/addresses, phrases, participants; each hit records its rule);
    - the relevance model (logistic regression by SGD on hashed unigram+bigram TF-IDF, deterministic, with per-document top terms);
    - elusion sampling and Wilson intervals;
    - Bates numbering (`PREFIX` + 6 digits);
    - privilege-log lines;
    - the seeded corpus generator.
  - `ingest.rs`: bulk `UNNEST` inserts.
  - `search.rs`: a single-writer Tantivy index, versioned and rebuilt into a fresh directory and then swapped. Coding state is never indexed: code filters become a Postgres id set applied inside the Tantivy collector, so saving a code never triggers a reindex.
  - Background jobs (reindex, train, production build, demo reviewer) run in-process with progress in a `jobs` table.
- **web/**: Svelte 5 (runes) + TypeScript strict + Tailwind 4 (Vite), with a typed client generated from the
  contract. Light and dark themes, a book-serif reading pane with a 72-character measure, keyboard-first, and axe-checked.
- **Design and decisions**: `handoff/design/spec.md`, `handoff/arch/ADR.md`.
- **Deploy**: docker compose locally (api, web, db, and an index volume). On AWS, one ECS task keeps the index on the
  task's ephemeral storage and rebuilds it from RDS on start (see `DEPLOY_AWS.md`).

### Using it from an agent
Winnow has no LLM or embeddings built in. An agent can drive the same REST API a person uses: sign in for a
session cookie, `POST /api/search`, `GET /api/queue/next`, `GET /api/documents/{id}/why`, and
`PUT /api/documents/{id}/codes`. Every code it writes is attributed to its user in the audit log, so give it its
own reviewer account and have a person check its codes.

## Run it
### Docker compose
```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080  (admin@winnow.dev / see .env)
```
The first start generates the 20k-message demo corpus, ingests it, builds the index, trains the model and builds
production *Volume 001*. This takes about 10 s on the machine it was measured on.

### Native
```bash
createdb winnow
cd api && DATABASE_URL=postgres://localhost/winnow SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@winnow.dev DEMO_ADMIN_PASSWORD=winnow-demo-2026 \
  WINNOW_INDEX_DIR=./data/index WINNOW_EXPORT_DIR=./data/exports \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run --release
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

## Importing a real mailbox (Enron, optional, never bundled)
`winnow-api import-maildir <path> --matter <name>` ingests a Maildir tree with one folder per custodian.
`scripts/import-enron.sh <path-to-extracted-maildir>` wraps it for the public Enron email dataset.
- **You supply the dataset yourself.** Winnow never downloads, bundles or ships any of it. The tests use a
  12-message fictional Maildir fixture.
- **It is real people's personal email.** Handle it with that in mind.
- **Imported data has no ground truth,** so the elusion test's *actual recall* panel and the Demo reviewer do not
  exist for it. You get the estimate only, which is the honest situation in a real matter.

## Performance
These were measured on the 20k-message corpus (22,165 documents) with a release build in a Linux container on a
**10-CPU** Docker host, not the 2-CPU target box, so expect slower numbers there. Latencies include a host → container port-forward.

| Path | Measured | Target |
|---|---|---|
| Search p95 | 17 ms (server-side 12 ms) | < 150 ms |
| Next document in Review (p95) | 18 ms | < 100 ms |
| Full reindex | 0.4–0.6 s | < 60 s |
| Corpus generation + ingest | 0.4 s + 5.1 s | < 3 min |

## Tests
```bash
cd api && cargo test                 # domain unit tests + API integration (bodies validated vs openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # e2e flows + axe (light + dark) vs Prism mock
SMOKE_BASE_URL=http://localhost:8080 npm run test:smoke          # against the real stack
```

## What's rough / next
- **Roles:** only reindex is admin-only. Training, productions, validations and the Demo reviewer are open to any
  signed-in reviewer, which the design intended to be admin-only. The contract needs 403 responses first.
- **Production download:** the zip is built as a streaming job to disk, but the download reads it into memory in
  one go. That is fine for text productions of this size, but not for large ones.
- **Validations list:** it issues one extra query per validation. The list is small, so the cost is minor. All
  review findings are in `handoff/review.md`.
- **Demo corpus duplicates:** exact-duplicate savings come out at 35.4%, against a design target of about 25%.
- **Review layout:** below 1180 px the right-hand panel does not collapse into a drawer.
- **Interaction gaps:** the thread tree can't be collapsed with arrow keys, and the month facet is click-only (no drag-select).
- **Text only:** no OCR, no PDF/Office binary extraction (`.docx` attachments are stored as extracted text), no
  redaction, no image or TIFF productions, no PST import.
- **Scale:** the login rate limit is in memory, per process. One API process owns the index writer, so you can't
  scale out without a shared index.
- **Measurement:** performance was measured on a 10-CPU host, and the 2-CPU numbers are unmeasured.
- **Review:** this was built by an LLM in one automated run and reviewed by a human. Treat it as a strong
  prototype, not audited legal software.

## License
MIT. See `LICENSE`.
