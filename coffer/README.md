# coffer

**A self-hosted governance plane for the files you already own.** Coffer indexes your bucket *in place*, layers collaboration grants, classification labels and share links on top, and answers one question better than anything else: **who — person, guest or AI agent — can reach this, and why?**

An open-source alternative inspired by enterprise content clouds. Rust + Svelte 5 + Postgres, MIT licensed.

![Reach map: dragging the Contractors group onto Legal previews the blast radius before anything changes](docs/screenshots/reach-preview-light.png)

## Why it exists

Enterprise content clouds ask you to move your files into them before they will secure them or let AI use them. Coffer flips that:

1. **Nothing moves.** Your bytes stay in your bucket (local disk, or S3 with the `s3` cargo feature). Coffer keeps an index and a policy layer; a scan picks up what was added, changed or removed. Keys never leave your account, so your compliance story is your cloud's story.
2. **Every access decision explains itself, and every change is previewed.** The Reach engine computes effective access for any principal with a step-by-step trace (membership → grant → inheritance → label rule). Before a grant or a label-rule change commits you see its blast radius: files gained and lost by label, who is affected, and what a rule keeps out.
3. **AI agents are first-class principals with receipts.** An agent is an identity owned by a user with a folder scope. Its reach is the owner's reach ∩ its scope − labels that block agents, computed by the same engine. Agents query through a bearer-token API (`POST /api/agent-api/search`, ready for an LLM or MCP client); every query writes a receipt listing what came back and how many files were withheld, grouped by reason.

## Screens

| | |
|---|---|
| **Reach** (signature) | Pick any person, guest, group or agent; a squarified treemap shows how much of each folder they reach, with label-blocked files hatched. Drag a principal onto a tile (or Space, then Enter) for a live preview, then commit with Ctrl/⌘+Enter. Click a tile for its trace. |
| **Files** | Tree, keyboard-driven grid, drawer with Preview / Access (who and *why*) / Label / Links, upload, new folder, rename, trash, Share with live preview. |
| **Agents** | Create scoped agents (token shown once), run queries as an agent, see withheld counts, browse receipts, copy the curl snippet. |
| **Audit** | Filterable event log with cursor paging and a JSON detail drawer. |
| **Policy** | Label × (external / agents / links) rule matrix with previewed impact before saving; sources with Scan now. |

![Files in dark mode](docs/screenshots/files-dark.png)
![Reach preview in dark mode](docs/screenshots/reach-preview-dark.png)

Keyboard: `/` search · `g f` `g r` `g a` `g l` `g p` to jump · `?` for all shortcuts. Light, dark and system themes.

## Run it

```bash
docker compose up --build
# open http://localhost:8080 — sign in as admin@fernhill.example / fernhill-demo-2026 (demo seed)
```

The seed creates a fictional company, Fernhill Labs: 40 users (6 external guests), 8 groups, 3 agents, ~2,400 text/markdown/CSV files written to a local bucket and indexed by a real scan, plus share links, 300 audit events and 20 receipts. Set `COFFER_SEED=` (empty) to start clean. See `.env.example` for all settings.

### Native (no Docker)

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

## Architecture

```
web (Svelte 5 runes, TS strict, Tailwind 4)  ──/api──▶  api (Rust: Axum, Tokio, sqlx)  ──▶  Postgres 16
   typed client generated from openapi.yaml                │  Reach engine · label rules · previews
   treemap layout only; no access logic                    │  agent search + receipts · scan · audit
                                                           └──▶  Storage trait: local FS | S3 (feature `s3`)
```

- **All domain logic lives in the API.** The frontend asks for computed results (previews are debounced ~150 ms) and never re-implements access rules.
- **Reach engine:** a per-request read-only snapshot (folder tree, grants, labels, rules) at REPEATABLE READ; folder-level evaluation with file-level overrides; previews apply changes to a cloned snapshot and never write. A `policy_version` bumped by database triggers guards every commit against stale previews (409 `stale_policy`).
- **Agent search:** Postgres full-text search filtered in SQL by the same decisions; withheld files are counted once by first failing check (owner lacks access → outside scope → label blocks agents) and never leave the database.
- **Security:** argon2id passwords, server-side sessions in an HttpOnly cookie with sliding expiry, CSRF via Origin check, fail-closed login rate limit, hashed agent and link tokens, read-only "view as" (GET only), path-safe storage keys, nosniff downloads, strict security headers in nginx.
- Design history (brief, design spec, mockup, OpenAPI contract, ADR, review) is in [`handoff/`](handoff/).

Deploying to AWS (ECS Fargate + RDS + S3 + CloudFront): see [DEPLOY_AWS.md](DEPLOY_AWS.md).

## Tests

```bash
cd api && DATABASE_URL=postgres://… cargo test          # 19 unit + 70 integration (every endpoint: happy + error path, contract test vs openapi.yaml)
cargo clippy --all-targets -- -D warnings && SQLX_OFFLINE=true cargo build
cd web && npx svelte-check --fail-on-warnings && npx eslint . && npx playwright test   # 19 flows + 14 axe scans against the mock
COFFER_E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test -c playwright.integration.config.ts   # smoke against a real API
```

## What's rough / next

- Agent tokens can't be rotated or revoked yet (needs a contract addition); disabled owners' tokens are rejected.
- A scan treats keys missing from a *partial* listing as removed, and a returning key gets a new id (its grants and links don't come back). An empty listing over a non-empty index is refused.
- Managers can downgrade a Restricted label; `anyone` links are governed by the link rule, not the external-access rule. Both are policy choices to tighten.
- The snapshot is rebuilt on every request (~ms at demo scale); a version-keyed cache is the planned 10x step.
- Folder share links return 409 in v1; the S3 backend compiles (`cargo check --features s3`) but has no tests yet; text extraction is limited to text/markdown/CSV/JSON.
- Full review notes: [`handoff/review.md`](handoff/review.md).

## License

MIT — see [LICENSE](LICENSE).
