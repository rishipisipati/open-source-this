# Coffer

Coffer governs the files you already keep in your own bucket. It indexes the bucket in place, layers collaboration grants, classification labels and share links on top, and tells you who (person, guest or AI agent) can reach any file, and why. It's an open-source alternative inspired by enterprise content clouds, built with Rust, Svelte 5 and Postgres, and MIT-licensed.

![Reach map: dragging the Contractors group onto Legal previews the blast radius before anything changes](docs/screenshots/reach-preview-light.png)

## Why

Someone asks if contractors can see the Legal folder, and the next hour goes into group memberships, inherited grants and a share link nobody remembers making. Now add an AI assistant searching on someone's behalf.

Enterprise content clouds ask you to move your files into them before they'll secure them or let AI use them. I wanted to leave the files where they are and put the policy layer on top.

## What it does

Your bytes stay in your bucket, on local disk or in S3 with the `s3` cargo feature. Coffer keeps an index and a policy layer, and a scan picks up what was added, changed or removed. Keys never leave your account, so your compliance story is your cloud's story.

The Reach engine works out effective access for any principal, with a step-by-step trace (membership → grant → inheritance → label rule). Before a grant or label-rule change commits, you see its blast radius: files gained and lost by label, who is affected, and what a rule keeps out.

An AI agent is an identity owned by a user, with a folder scope. It reaches what its owner reaches inside that scope, minus labels that block agents, computed by the same engine. Agents query through a bearer-token API (`POST /api/agent-api/search`, ready for an LLM or MCP client). Every query writes a receipt listing what came back and how many files were withheld, grouped by reason.

- Reach: pick any person, guest, group or agent, and a squarified treemap shows how much of each folder they reach, with label-blocked files hatched. Drag a principal onto a tile (or Space, then Enter) for a live preview; commit with Ctrl/⌘+Enter. Click a tile for its trace.
- Files: tree, keyboard-driven grid, and a drawer with Preview / Access (who and why) / Label / Links. Upload, new folder, rename, trash, and Share with a live preview.
- Agents: create scoped agents (token shown once), run queries as an agent, see withheld counts, browse receipts and copy the curl snippet.
- Audit: a filterable event log with cursor paging and a JSON detail drawer.
- Policy: a matrix of labels against the external, agent and link rules, with the impact previewed before you save. Also sources, with Scan now.

![Files in dark mode](docs/screenshots/files-dark.png)
![Reach preview in dark mode](docs/screenshots/reach-preview-dark.png)

`/` searches, `g f` `g r` `g a` `g l` `g p` jump between screens, and `?` lists all shortcuts. Light, dark and system themes.

## Running it

```bash
docker compose up --build
# open http://localhost:8080 — sign in as admin@fernhill.example / fernhill-demo-2026 (demo seed)
```

The seed creates Fernhill Labs, a made-up company with 40 users (6 of them external guests), 8 groups and 3 agents. About 2,400 text, Markdown and CSV files are written to a local bucket and indexed by a real scan, plus share links, 300 audit events and 20 receipts. Set `COFFER_SEED=` (empty) to start clean. `.env.example` lists every setting.

### Without Docker

```bash
# Postgres 16 running locally; then
cd api
DATABASE_URL=postgres://coffer:coffer@127.0.0.1:5432/coffer \
COFFER_SOURCES="Fernhill bucket=local:/tmp/coffer-bucket" COFFER_SEED=fernhill \
COFFER_PUBLIC_ORIGIN=http://127.0.0.1:4173 COFFER_BIND=127.0.0.1:8081 cargo run

cd ../web && npm ci && npm run build
COFFER_API_URL=http://127.0.0.1:8081 COFFER_PUBLIC_ORIGIN=http://127.0.0.1:4173 npx vite preview --port 4173
```

For frontend work without a backend: `npx @stoplight/prism-cli mock handoff/arch/openapi.yaml -p 4010` and `npm run dev`.

## How it's built

```
web (Svelte 5 runes, TS strict, Tailwind 4)  ──/api──▶  api (Rust: Axum, Tokio, sqlx)  ──▶  Postgres 16
   typed client generated from openapi.yaml                │  Reach engine · label rules · previews
   treemap layout only; no access logic                    │  agent search + receipts · scan · audit
                                                           └──▶  Storage trait: local FS | S3 (feature `s3`)
```

All domain logic lives in the API. The frontend asks for computed results (previews are debounced by about 150 ms) and never re-implements access rules.

Per request, the Reach engine takes a read-only snapshot of the folder tree, grants, labels and rules at REPEATABLE READ. It evaluates per folder with file-level overrides, and previews apply changes to a cloned snapshot without writing. A `policy_version`, bumped by database triggers, guards every commit against a stale preview (409 `stale_policy`).

Agent search is Postgres full-text search, filtered in SQL by the same decisions. Each withheld file is counted once, under the first check it fails (owner lacks access → outside scope → label blocks agents), and never leaves the database.

For security: argon2id passwords, server-side sessions in an HttpOnly cookie with sliding expiry, an Origin check against CSRF, a fail-closed login rate limit, hashed agent and link tokens, a read-only "view as" (GET only), path-safe storage keys, nosniff downloads, and strict security headers in nginx.

The design history (brief, design spec, mockup, OpenAPI spec, ADR, review) is in [`handoff/`](handoff/). For AWS (ECS Fargate, RDS, S3 and CloudFront), see [DEPLOY_AWS.md](DEPLOY_AWS.md).

## Tests

```bash
cd api && DATABASE_URL=postgres://… cargo test          # 19 unit + 70 integration (every endpoint: happy + error path, contract test vs openapi.yaml)
cargo clippy --all-targets -- -D warnings && SQLX_OFFLINE=true cargo build
cd web && npx svelte-check --fail-on-warnings && npx eslint . && npx playwright test   # 19 flows + 14 axe scans against the mock
COFFER_E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test -c playwright.integration.config.ts   # smoke against a real API
```

## Known gaps

- Agent tokens can't be rotated or revoked yet (that needs an OpenAPI spec addition). Disabled owners' tokens are rejected.
- A scan treats keys missing from a *partial* listing as removed, and a key that comes back gets a new id, so its grants and links don't return. An empty listing over a non-empty index is refused.
- Managers can downgrade a Restricted label, and `anyone` links are governed by the link rule rather than the external-access rule. Both are policy choices to tighten.
- The snapshot is rebuilt per request (milliseconds at demo scale). A version-keyed cache is the planned 10x step.
- Folder share links return 409 in v1. The S3 backend compiles (`cargo check --features s3`) but has no tests yet.
- Text extraction is limited to text, Markdown, CSV and JSON.
- Full review notes: [`handoff/review.md`](handoff/review.md).

## License

MIT. See [LICENSE](LICENSE).
