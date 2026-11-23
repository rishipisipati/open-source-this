# Coffer — brief (lead, frozen)

An open-source alternative inspired by **enterprise content clouds** (secure file sharing + governance + AI over company documents). Never use any vendor's name, logo, copy or assets in code, UI or docs. Say "inspired by enterprise content clouds".

## The idea in one line
A self-hosted **governance plane over storage you already own**. Coffer indexes a bucket *in place* (nothing is migrated), applies collaboration grants, classification labels and share links on top, and answers one question better than anyone: **"who — person, guest or AI agent — can reach this, and why?"**

## Core experience (what users pay incumbents for)
- Browse a folder tree, upload/preview files, share folders with people/groups at a role, create share links.
- Classify content (Public / Internal / Confidential / Restricted) and enforce rules (e.g. Confidential is never reachable by external guests).
- Audit trail of shares, label changes, downloads.
- AI over content that "respects permissions".

## Why Coffer is better (the 3 points we sell)
1. **Nothing moves.** Content stays in the customer's own bucket (local disk in the demo, S3 via a cargo feature). Keys and bytes never leave their account, so compliance inherits their cloud's own attestations. A scan re-indexes in place (added / changed / removed).
2. **Every access decision explains itself, and every change is previewed.** The Reach engine computes effective access for any principal with a step-by-step trace (grant path → inheritance → label rule). Before a grant or label-rule change commits, you see its blast radius ("+412 files to Contractors, 3 Confidential blocked by rule").
3. **AI agents are first-class principals with receipts.** An agent is an identity owned by a user with a folder scope. Its reach = owner's reach ∩ scope − label rules that block agents. Agents search via a token API using the *same* engine; every query writes a **receipt**: which files were returned and how many were withheld, grouped by reason.

## Domain model (shared vocabulary — use these names)
- **principal**: `user` (internal or `external` guest), `group` (members are users), `agent` (owner user, folder scope, hashed API token).
- **item**: `folder` or `file`, tree via parent_id, belongs to a **source** (bucket: kind `local` | `s3`, root). Files: key, size_bytes (i64), mime, etag, content_hash, extracted text (text/markdown/csv/json only) for full-text search.
- **grant**: (principal, item, role). Roles ordered `previewer < viewer < editor < manager`. Grants inherit down the tree (waterfall); the strongest applicable grant wins; no deny grants.
- **label**: Public, Internal, Confidential, Restricted. Set on folder or file; inherited unless overridden. Each label has a **rule**: `external_access`, `agent_access`, `share_links` — each `allow` | `block`. A block overrides any grant and is shown in traces.
- **share link**: token, item, access `org` | `anyone`, optional expiry; blocked (not deleted) when its label's rule blocks links.
- **receipt**: agent, query, returned file ids, withheld counts by reason (`label_blocks_agents`, `outside_agent_scope`, `owner_lacks_access`), timestamp.
- **audit event**: actor, action, target, detail json, timestamp.
- Admin (demo) holds `manager` on the root and can "view as" any principal.

## SCOPE BOX (hard caps)
- **≤ 40 API endpoints**, only what the screens need (expect ~32). **5 screens + sign-in.**
- **Domain logic lives ONLY in the Rust API** (reach engine, traces, previews, search filtering, label rules). The frontend asks the API for computed results; live interactions debounce ~150 ms. Never re-implement access logic in TypeScript. (Treemap *layout* in the frontend is presentation, fine.)
- **Signature interaction: the Reach map.** Pick a principal → squarified treemap of folders (area = file count, color = how much of the folder they reach, hatched = blocked by a label rule). Drag a principal chip from the side rail onto a tile → live blast-radius preview from `POST /reach/preview` → Commit creates the grant, Esc cancels. Click a tile → trace panel.
- Realistic seed (env flag): fictional 120-person company "Fernhill Labs"; ~40 users (6 external guests from 2 client firms), 8 groups, 3 agents (Support assistant, Sales research, Finance close), ~800 text/markdown/csv files across Finance, HR, Legal, Engineering, Sales, Marketing, Board, Clients/<client>, Public; written to the local bucket on disk and indexed by a scan; labels on sensitive folders; a few share links incl. one `anyone` link under Confidential that the rule blocks; ~300 audit events and ~20 receipts over the last 30 days.

### Screens
1. **Files** — tree rail + file table (sortable, keyboard nav) + detail drawer: text preview, Access tab (who has access and *why*, per principal), label picker, links. Actions: upload, new folder, rename, soft delete, share (with blast-radius preview before commit), create/revoke link.
2. **Reach** (signature) — principal picker (people / guests / groups / agents), treemap, drag-to-grant with preview, trace panel, summary strip (files reachable, by label; exposures).
3. **Agents** — list + create agent (name, owner, scope folders) + console: run a query as the agent → results with snippets, withheld breakdown by reason, link to its receipt; receipts list with detail. Show the curl snippet for the token API.
4. **Audit** — filterable event log (action, actor, date range), keyboard nav, detail drawer.
5. **Policy** — label-rule matrix (labels × external/agents/links toggles) where each toggle shows its previewed impact before saving, plus Sources list with "Scan now" and last scan result.

### OUT of scope
Desktop/mobile sync clients, file versioning, comments, workflows/e-sign, document editing, PDF/Office text extraction, any real LLM (agents are API clients; document how to point an LLM/MCP client at the token API), user/group admin screens (seeded; read-only pickers), SSO, multi-tenancy, imports/exports, trash UI, real-time collaboration, S3 backend beyond the feature-gated adapter + `cargo check --features s3`.

## Stack & non-functional
Rust (Axum, Tokio, sqlx) · Svelte 5 runes + TS strict + Tailwind 4 (Vite) · Postgres 16 · docker compose · AWS deploy docs. Auth: users table + argon2id + server-side sessions in HttpOnly cookie. Uploads ≤ 25 MB. Keyboard-first UI (`/` search, `g f` files, `g r` reach, `g a` agents, `g l` audit, `g p` policy, `?` shortcuts), great empty states, full dark theme.

## Layout
/home/claude/build/coffer/{handoff, api, web, docker-compose.yml, README.md, DEPLOY_AWS.md, LICENSE, docs/screenshots}
