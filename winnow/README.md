# Winnow

Winnow is an e-discovery review workbench for small litigation teams. You load a custodian's email, and it deduplicates and threads the messages, lets you search them and code them from the keyboard, then produces the responsive set with Bates numbers and a privilege log. It's self-hosted, an open-source alternative inspired by hosted e-discovery review platforms (the ones that host, process, search and produce litigation documents, typically priced per gigabyte per month). It isn't affiliated with any vendor and uses none of their names, branding or copy.

To winnow is to separate grain from chaff. Winnow suggests and people decide: privilege calls and the decision to stop reviewing belong to the reviewing lawyers. Nothing here is legal advice.

![Review](docs/screenshots/review-light.png)

## Why

A request for production lands, and the client's mailbox has twenty thousand messages, plenty of them copies of each other. A hosted platform will sort it out and bill you for every gigabyte, every month, for as long as the matter runs. I wanted something a small team could run on its own disk, where every suggestion shows its inputs and the decision to stop reviewing comes with arithmetic you can defend.

## What it does

A team works one matter (a lawsuit or investigation) at a time. When you ingest a mailbox, every message and attachment becomes a document, and an email plus its attachments is a family. Exact duplicates collapse to one copy that lists every holder. Messages are grouped into threads with the inclusive ones marked, and near-duplicates are grouped with a similarity score. Search supports phrases, boolean operators, field filters and facets.

Review is done with the keyboard. You code each document Responsive or Not responsive, Privileged (attorney-client or work product) and Hot, and add a note. The keys: `j`/`k` next/previous, `r` responsive, `n` not responsive, `p` privileged (then `a`/`w` for the basis), `h` hot, `f` apply to family, `/` note, `t` thread, `d` diff with pivot, Enter save-and-next, `?` all keys.

The Review screen's *Why* pane shows the actual inputs behind every grouping and flag:

- Why a message is in its thread: the Message-ID / In-Reply-To chain, or the subject + participants fallback.
- Why it's a near-duplicate: the shared shingles, the Jaccard score, and a word-level diff against the group's pivot (`d`).
- Why it's flagged as possibly privileged: the counsel address, phrase or participant rule that fired.
- Why it's ranked where it is: the model's top contributing terms.

Suggestions never code a document.

A relevance model reorders the queue. Before you stop, an elusion test (Matter → Validation) estimates recall and shows its arithmetic: null-set size, sample size, hits in the sample, the elusion rate with a Wilson 95% interval, and the resulting recall range. On the demo corpus the true labels are known, so the actual recall sits next to the estimate, labeled *demo corpus only*. At the end you export a Bates-numbered text production with a CSV load file and a privilege log.

Everything lives in your Postgres plus a local Tantivy search index. The index is derived data: it's rebuilt from Postgres on start whenever it's missing or out of date, which takes about 0.5 s for 22k documents. There's no per-gigabyte meter. The schema (`api/migrations/0002_domain.sql`), the append-only coding history (`code_events`) and every export are open and documented.

The built-in demo is an entirely fictional matter, *Harrow Bay Freight v. Coldwater Logistics*, generated from a fixed seed: 20,000 messages from 24 custodians, all on `.example` domains.

| Light | Dark |
|---|---|
| ![Review](docs/screenshots/review-light.png) | ![Review](docs/screenshots/review-dark.png) |
| ![Search](docs/screenshots/search-light.png) | ![Search](docs/screenshots/search-dark.png) |
| ![Privilege](docs/screenshots/privilege-light.png) | ![Privilege](docs/screenshots/privilege-dark.png) |
| ![Productions](docs/screenshots/productions-light.png) | ![Productions](docs/screenshots/productions-dark.png) |
| ![Matter](docs/screenshots/matter-light.png) | ![Matter](docs/screenshots/matter-dark.png) |
| ![Sign in](docs/screenshots/signin-light.png) | ![Sign in](docs/screenshots/signin-dark.png) |

### Using it from an agent

Winnow has no LLM or embeddings built in. An agent can drive the same REST API a person uses: sign in for a session cookie, then `POST /api/search`, `GET /api/queue/next`, `GET /api/documents/{id}/why` and `PUT /api/documents/{id}/codes`. Every code it writes is attributed to its user in the audit log, so give it its own reviewer account and have a person check its codes.

## Running it

```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080  (admin@winnow.dev / see .env)
```

The first start generates the 20k-message demo corpus, ingests it, builds the index, trains the model and builds production *Volume 001*. That took about 10 s on the machine it was measured on.

### Without Docker

```bash
createdb winnow
cd api && DATABASE_URL=postgres://localhost/winnow SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@winnow.dev DEMO_ADMIN_PASSWORD=winnow-demo-2026 \
  WINNOW_INDEX_DIR=./data/index WINNOW_EXPORT_DIR=./data/exports \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run --release
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

### Importing a real mailbox (Enron, optional, never bundled)

`winnow-api import-maildir <path> --matter <name>` ingests a Maildir tree with one folder per custodian, and `scripts/import-enron.sh <path-to-extracted-maildir>` wraps it for the public Enron email dataset. You supply the dataset yourself; Winnow never downloads, bundles or ships any of it, and the tests use a 12-message fictional Maildir fixture. Keep in mind that it's real people's personal email. Imported data has no ground truth, so the elusion test's *actual recall* panel and the Demo reviewer don't exist for it. You get the estimate only, which is all you'd have in a real matter anyway.

## Performance

Measured on the 20k-message corpus (22,165 documents) with a release build in a Linux container on a **10-CPU** Docker host. The target box has 2 CPUs, so expect slower numbers there. Latencies include a host → container port-forward.

| Path | Measured | Target |
|---|---|---|
| Search p95 | 17 ms (server-side 12 ms) | < 150 ms |
| Next document in Review (p95) | 18 ms | < 100 ms |
| Full reindex | 0.4–0.6 s | < 60 s |
| Corpus generation + ingest | 0.4 s + 5.1 s | < 3 min |

## How it's built

All domain logic lives in the Rust API. The frontend renders and formats, and never re-implements a rule.

The API uses Axum 0.8, Tokio, sqlx 0.8, Postgres 16 and Tantivy, with cookie sessions (argon2id, sliding expiry), an Origin check against CSRF, a login rate limit and problem+json errors. The OpenAPI spec is `handoff/arch/openapi.yaml` (39 operations), and every operation has happy-path and error tests whose response bodies are validated against it.

`src/domain/` is pure and unit-tested. It covers text normalization; threading and inclusive detection; exact-dup hashing (SHA-256 of normalized body + attachment hashes); near-dup (MinHash over 5-word shingles, LSH banding, Jaccard ≥ 0.80, pivot = longest member); word diff; privilege rules (counsel domains/addresses, phrases, participants, with each hit recording its rule); the relevance model (logistic regression by SGD on hashed unigram+bigram TF-IDF, repeatable run to run, with per-document top terms); elusion sampling and Wilson intervals; Bates numbering (`PREFIX` + 6 digits); privilege-log lines; and the seeded corpus generator.

`ingest.rs` does bulk `UNNEST` inserts. `search.rs` runs a single-writer Tantivy index that's versioned, rebuilt into a fresh directory and then swapped in. Coding state is never indexed: code filters become a Postgres id set applied inside the Tantivy collector, so saving a code never triggers a reindex. Background jobs (reindex, train, production build, demo reviewer) run in-process and report progress in a `jobs` table.

The web app is Svelte 5 (runes), TypeScript strict and Tailwind 4 (Vite), with a typed client generated from the OpenAPI spec. It has light and dark themes, a book-serif reading pane with a 72-character measure, keyboard-first controls and axe checks. Design notes are in `handoff/design/spec.md` and `handoff/arch/ADR.md`.

Locally it runs under docker compose (api, web, db and an index volume). On AWS, one ECS task keeps the index on the task's ephemeral storage and rebuilds it from RDS on start (see `DEPLOY_AWS.md`).

## Tests

```bash
cd api && cargo test                 # domain unit tests + API integration (bodies validated vs openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # e2e flows + axe (light + dark) vs Prism mock
SMOKE_BASE_URL=http://localhost:8080 npm run test:smoke          # against the real stack
```

## Known gaps

- Only reindex is admin-only. Training, productions, validations and the Demo reviewer are open to any signed-in reviewer, though the design meant them to be admin-only. The OpenAPI spec needs 403 responses first.
- Productions are built to disk as a streaming job, but the download reads the zip into memory in one go. That's fine for text productions of this size and won't be for large ones.
- The validations list issues one extra query per validation. The list is small, so the cost is minor. All review findings are in `handoff/review.md`.
- In the demo corpus, exact-duplicate savings come out at 35.4%, against a design target of about 25%.
- Below 1180 px, the Review screen's right-hand panel doesn't collapse into a drawer.
- The thread tree can't be collapsed with arrow keys, and the month facet is click-only (no drag-select).
- It's text only: no OCR, no PDF/Office binary extraction (`.docx` attachments are stored as extracted text), no redaction, no image or TIFF productions and no PST import.
- The login rate limit is in memory, per process. One API process owns the index writer, so you can't scale out without a shared index.
- Performance was measured on a 10-CPU host. The 2-CPU numbers are unmeasured.
- Winnow was built by an LLM in one automated run and reviewed by a human. Treat it as a strong prototype that hasn't been audited as legal software.

## License

MIT. See `LICENSE`.
