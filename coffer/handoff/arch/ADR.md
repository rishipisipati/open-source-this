# ADR-001 Coffer architecture (frozen contract)

Status: accepted 2026-11-20. Sizing: one org, about 500 users and 100k files today; "10x" means 5k users, 1M files, 50k folders. One API process, one Postgres. No queues, caches or extra services.

## 1. Boundaries
- **Rust API (Axum + sqlx) owns ALL domain logic**: reach engine, traces, previews, label rules, link status, search filtering, `can[]` permissions, `reach_pct`, receipts. The Svelte UI renders numbers, debounces (150 ms), cancels in-flight previews and lays out the treemap. It never counts files or evaluates access.
- **Postgres** owns all governance state. **The bucket** owns bytes. **API memory** holds only rate-limit counters (lost on restart, acceptable). **The client** owns UI state only: selected principal, pending Policy toggles (until Save), the view-as principal id (in the URL so reload keeps it).
- Contract: `openapi.yaml` (34 endpoints), summarized in `endpoints.md`. DB: `schema.sql`, which ships as `api/migrations/0001_init.sql`.

## 2. Reach engine
**Model.** Principals share one id space (`principals`). A subject expands to a set S: a user is {user} plus their groups; a group is {group}; an agent is its owner's set plus a scope. Roles are a Postgres enum in order (`previewer < viewer < editor < manager`). Grants waterfall down the tree; the strongest wins; there are no deny grants. Labels inherit unless overridden. A rule `block` beats any grant.

**Load, per request, in one REPEATABLE READ read-only transaction (6 small queries, no snapshot cache):**
folders (id, parent, own label, name), about 5k rows; the per-folder file aggregate `SELECT parent_id, label, count(*) ... GROUP BY 1,2` (an index-only scan on `items_engine_files_idx`); file-level grants with their files (rare); all grants (about 2k); memberships; the 4 rules; agent scopes; unrevoked links. Folders go into an arena in **pre-order**, so every subtree is a contiguous index range `[start, end)`, and effective labels are resolved in the same pass.

**Evaluate a subject:** (1) one pre-order pass, `role[f] = max(role[parent], direct grant of S on f)`. (2) For each folder and each of its 4 label buckets, the bucket is reached if `role >= previewer` and no rule blocks it. Blocks: an external user hits `external_access`; an agent hits `agent_access` or sits outside scope (a scope is a union of ranges); the owner lacking a role means owner_lacks_access. (3) File-level grants and labels adjust single files. (4) A reverse pre-order pass accumulates recursive tile totals. Cost is **O(F + G + Gf)** time and O(F) memory: about 1 ms at 5k folders, about 10 ms at 50k.
- **Group subject**: a file counts as reached if at least one member reaches it through the group's grants. It counts as blocked if a rule blocks it for at least one member (its guests). This is why "+412 files" and "3 Confidential blocked by rule" can both be true for Contractors.
- **Trace** replays the same path for one (principal, item). Steps: membership or owner, then grant (the nearest strongest grant on the path), inherited (when the grant sits on an ancestor), label_rule, agent_scope, result.
- **Preview** never writes. It clones the small mutable inputs (grants, labels, rules), applies `changes[]` in order, and evaluates before and after only for the **affected principals**: for a grant, the grantee plus its members; for an item label, the holders of grants on the item's path or subtree; for external_access, guests and groups containing them; for agent_access, agents; for share_links, the links themselves. It then diffs the bucket counts inside the affected ranges. Sample paths come from one read query (`parent_id = ANY(changed folders) LIMIT n`). The response carries `policy_version`; commits send `if_policy_version`, and the server takes `org_state FOR UPDATE`, compares, and returns 409 `stale_policy` on mismatch. Triggers bump the version on every reach-input change, so no code path can forget.
- **Search filtering** (global and agent): the engine classifies each folder bucket as reachable, owner_lacks_access, outside_agent_scope or label_blocks_agents, and passes that to SQL as arrays. Query 1 ranks the reachable matches (`websearch_to_tsquery('english')`, `ts_rank_cd`, `ts_headline` on the top k only). Query 2 counts the remaining matches `GROUP BY class` (each file is counted once, first failing check wins). Withheld ids never leave SQL. The receipt is inserted in the same transaction.
- **Link status** (active, blocked, expired, revoked) and the **exposure** list are computed at read time from labels and rules. They are never stored, so they cannot drift.

## 3. Storage and scan
- `trait Storage { list(prefix) -> sorted stream<ObjectMeta{key,size,etag,modified}>; get(key) -> byte stream; put(key, stream) -> ObjectMeta; delete(key); rename(from, to) }` is implemented over `object_store`. `LocalFileSystem` is the default build; `AmazonS3` sits behind cargo feature `s3` (`cargo check --features s3` must pass). Tests use `InMemory`. Uploads stream to storage and then index; if the DB write fails, the object is deleted. Downloads stream with the permission check done first.
- **Index-in-place scan** (`POST /sources/{id}/scan`, a background tokio task, at most one running per source by a unique index): merge-join the sorted listing with `items ORDER BY key` (`COLLATE "C"`). This is O(n) time and O(1) memory. A new key means added, with folders created from prefixes. A differing etag means changed: re-hash with sha256 and re-extract text. A missing key means removed (soft delete, `removed_from_source`). Text is extracted only for text, markdown, csv and json, capped at 256 KiB (`text_truncated`). Batches commit every 1,000 keys and update the counters on the `scans` row. Moves appear as remove plus add (grants and labels do not follow them; documented).
- Trash is a Coffer-side soft delete of the item and its descendants; the bytes stay in the bucket. Rename renames in storage: atomic on local disk; copy plus delete on S3, capped at 1,000 objects (409 `rename_too_large`).

## 4. Auth and security
- `users` with argon2id (m=19 MiB, t=2, p=1), verified on `spawn_blocking` behind a semaphore of 2. Unknown emails are verified against a dummy hash (constant time). Admin = `users.is_admin`; the seed also grants admin `manager` on the root.
- Sessions: the cookie `coffer_session` holds 32 random bytes; the DB stores their sha256. HttpOnly, SameSite=Lax, Path=/, and Secure when `PUBLIC_ORIGIN` is https. Sliding 24 h idle timeout (`last_seen_at` is touched at most once a minute), 30 d absolute. Logout deletes the row.
- **CSRF**: every non-GET cookie request must carry `Origin` (falling back to `Referer`) equal to `PUBLIC_ORIGIN`, else 403 `csrf_origin_mismatch`. SameSite=Lax is the second layer. JSON endpoints require `Content-Type: application/json`.
- **Login rate limit** (`login_attempts`): 5 failures per email or 20 per IP within 15 min returns 429 with `Retry-After`. Rows older than 24 h are purged hourly.
- **Agent tokens**: `cfr_<prefix>_<32 base62>`, shown once, stored as sha256 (high entropy, so no KDF is needed), looked up by a unique index. Rate limit: 60/min/token (in-process token bucket, valid because there is one API instance). Share-link tokens follow the same pattern (hash only, URL shown once).
- **View as**: the `X-View-As` header, admin only, GET only. The server authorizes and computes as that principal (a group or agent as a synthetic non-admin subject). Any other method with the header returns 403 `view_as_read_only`. A download while viewing as is audited with the admin as actor and `viewing_as` in detail.
- 404 is returned for items the caller cannot see, so existence never leaks. Withheld search counts reveal counts only, never ids or snippets.

## 5. Numbers and formats
Sizes, counts and `policy_version` are bigint, serialized as JSON integers, all below 2^53. `reach_pct` is an integer computed server-side: floor, raised to 1 for any reach above zero, and 100 only at full reach. `rank` is f32. Timestamps are RFC 3339 UTC. Cursors are opaque base64url of the keyset `(sort key, id)`. Display ids such as `r_9f0a` are cosmetic.

## 6. Top 3 risks at 10x, with mitigations
1. **The per-request engine load grows** (a 1M-row aggregate is about 150 to 300 ms on 2 CPUs, with debounced previews multiplying it). Mitigation: keep the aggregate index-only. If p95 exceeds 150 ms, hold one `Arc<Snapshot>` keyed by `policy_version` (one cheap `SELECT` per request validates it). That is an in-process swap, not a new service, and nothing changes in the contract.
2. **Broad searches count huge match sets** (a common term matching 1M rows). Mitigation: counting stays in SQL (`GROUP BY class` over a GIN bitmap; no rows reach Rust), snippets only for the top k, and `statement_timeout = 3s` for search, returned as a problem. The receipt still records the query.
3. **Big buckets and write serialization**: a first scan of 1M objects, plus the `org_state` row lock taken by every policy write. Mitigation: a streaming merge-join scan with batched commits and progress on `scans` (the UI polls `GET /sources`); hashing only new or changed objects; statement-level triggers so a batch bumps the version once. Policy writes are human-rate (tens per day), so the row lock is not contended.

## 7. Seed guidance (backend lane, `COFFER_SEED=fernhill`)
Fictional "Fernhill Labs": about 40 users (6 external guests from 2 client firms, Brightwater Consulting and Halden & Rowe), 8 groups (e.g. Finance, People, Legal, Engineering, Sales, Leadership, Contractors with 2 guests, Client guests), and 3 agents (Support assistant, Sales research, Finance close). About 1,500 to 3,000 small txt, md and csv files are written into the local bucket dir under Finance, HR, Legal, Engineering, Sales, Marketing, Board, Clients/<client> and Public, then indexed by a real scan. This lead instruction supersedes the brief's ~800. Labels go on sensitive folders (Finance and Legal Confidential, Board Restricted, Public Public, the rest Internal). A few share links, including one `anyone` link under Confidential that its rule blocks. About 300 audit events and about 20 receipts over the last 30 days. Demo admin: `admin@fernhill.example` / `fernhill-demo-2026`, shown via `GET /meta` only when seeded.

## 8. Decisions recorded (design lane, please note)
- Access tab gets a **Remove** row action for direct grants (`grant_id` set). It previews via `grant_remove` and commits with `DELETE /grants/{id}`; the same endpoint backs the grant toast's **Undo**.
- **Sources are configured by env at boot** (`COFFER_SOURCES`), so there is no "add source" endpoint. The Policy empty state explains the setting; the Files "no source" copy should point to it.
- **Share-link resolution** (`/s/{token}`) has no screen in v1. Links are governed records (create, revoke, status); the URL format and the token index are reserved. This is the first post-freeze addition.
- **Exposures** come embedded in `GET /reach/summary` (50 or fewer), not from a separate endpoint.

## 9. FLOW → ENDPOINT (gate: every interaction maps; every endpoint is used)
| Screen | Interaction | Endpoint |
|---|---|---|
| Sign-in | load (demo hint), restore session | GET /meta, GET /auth/session |
| Sign-in | submit / errors (401, 429, network) | POST /auth/login |
| Shell | user menu Sign out | POST /auth/logout |
| Shell | `/` global search popover | GET /search |
| Shell | View-as chip, Exit (drop header) | GET /auth/session + X-View-As |
| Files | tree rail load and expand | GET /sources (root_item_id), GET /items/{id}/children?kind=folder |
| Files | table, sort, `s`, folder filter, paging | GET /items/{id}/children |
| Files | no source / empty folder states | GET /sources, GET /items/{id}/children |
| Files | open drawer (header, breadcrumb, can[], links) | GET /items/{id} |
| Files | Preview tab / Download | GET /items/{id}/preview / GET /items/{id}/content |
| Files | Access tab; expand row to trace | GET /items/{id}/access; GET /reach/trace |
| Files | Access row "View as" | X-View-As on subsequent GETs |
| Files | Access row Remove (preview, commit) | POST /reach/preview (grant_remove), DELETE /grants/{id} |
| Files | Label tab: rule summary, impact preview, Save | GET /label-rules, POST /reach/preview (item_label), PUT /items/{id}/label |
| Files | Links tab: list / create / revoke | GET /items/{id} / POST /items/{id}/links / DELETE /links/{id} |
| Files | Upload (`u`), New folder (`n`), Rename (`r`/F2) | POST /items/{id}/files, POST /items/{id}/folders, PATCH /items/{id} |
| Files | Delete (Del, confirm modal) | POST /items/trash |
| Files | Share modal: combobox, live preview, Grant | GET /principals, POST /reach/preview (grant_add), POST /grants |
| Files | grant toast Undo | DELETE /grants/{id} |
| Reach | principal rail, `[` `]`, `/` filter | GET /principals |
| Reach | pick subject; summary strip; tiles; drill in/out | GET /reach/summary?principal_id&folder_id |
| Reach | Exposures button list | GET /reach/summary (exposures[]) |
| Reach | drag or keyboard pick onto tile; role change | POST /reach/preview (grant_add + map) |
| Reach | Commit (Cmd/Ctrl+Enter), recolor | POST /grants (if_policy_version), GET /reach/summary |
| Reach | tile click/Enter trace; "Show files" | GET /reach/trace (&files=20) |
| Agents | list (scope chips, 7-day count) | GET /agents |
| Agents | Create modal: owner combobox, scope tree, token once | GET /principals?kind=person, GET /items/{id}/children?kind=folder, POST /agents |
| Agents | Console run (Cmd/Ctrl+Enter), withheld strip | POST /agents/{id}/query |
| Agents | receipt link / Receipts tab / drawer | GET /receipts/{id} / GET /receipts?agent_id / GET /receipts/{id} |
| Agents | Token API tab curl snippet (Copy) | GET /meta (public_origin); documents POST /agent-api/search |
| External | LLM / MCP client query with token | POST /agent-api/search |
| Audit | filters (action, actor, range), Load more, count | GET /audit (cursor, total), GET /principals (actor) |
| Audit | detail drawer (JSON) | row from GET /audit |
| Policy | matrix load | GET /label-rules |
| Policy | toggle cell (pending, combined list) | POST /reach/preview (label_rule changes[], per_change) |
| Policy | Save rule (Cmd/Ctrl+S) / Discard | PATCH /label-rules / client only |
| Policy | Sources cards, last scan | GET /sources |
| Policy | Scan now (`s`), spinner, toast | POST /sources/{id}/scan, poll GET /sources |

Gate result: all 34 endpoints appear above; no interaction lacks an endpoint (Esc, Discard and drill-up are client state).
