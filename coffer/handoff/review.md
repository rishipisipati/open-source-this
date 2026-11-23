# Coffer review (fresh reviewer, 2026-11-20)

Scope read: auth/session/CSRF/login limit, reach engine (decide/evaluate/classify/preview), agent + global search,
items (download/upload/rename/trash/label), grants, share links, policy, scan, storage, nginx/compose/DEPLOY_AWS,
web mechanical sweeps. Not read in depth: audit_log route, dto.rs, trace.rs access_list internals, seed content.

Checks after fixes: cargo clippy -D warnings ok; cargo test 19 + 70 ok; SQLX_OFFLINE build ok (.sqlx re-prepared);
svelte-check 0/0; eslint clean; vite build ok; Playwright 33/33 (incl. axe light+dark).

## Fixed
- api/src/routes/mod.rs:118 new `fetch_items` (one `= ANY($1)` query); replaces per-id `fetch_item` loops (N+1)
- api/src/routes/items.rs:741 trash_items uses `fetch_items` (up to 200 queries -> 1)
- api/src/routes/items.rs:527 upload_files response uses `fetch_items` (up to 50 queries -> 1)
- web/nginx.conf:45-46 `location /` re-declared add_header, which drops inherited headers: added Permissions-Policy and COOP
- web/.dockerignore added (node_modules, dist, test-results, playwright-report, .svelte-kit)
- web/src/tokens.css:54,56 `--c-label-public` #2d7a4f->#277049 and `--c-label-confidential` #a15f08->#925608
  (now 4.94:1 and 4.88:1 on their pill bg; internal 5.04, restricted 5.32 already passed; dark set 5.7-6.8)
- web/src/lib/components/ui/LabelPill.svelte:8 removed the color-mix workaround; pill text uses `text-label-*` tokens
- Nothing else mechanical found: no unwrap/expect/panic/dbg/println outside tests, no string-built SQL, no `any`/ts-ignore,
  no console.log, no hardcoded colors in web/src (only dynamic px layout styles), every screen has empty and error states,
  every endpoint has a happy and an error test, openapi contract tests present, CSRF/view-as/rate-limit/session/argon2id/
  hashed tokens/path-traversal guard/download headers/CloudFront policy all present and matching the checklist.

## Open findings

### High
- api/src/routes/reach.rs:106-146 `GET /reach/trace` (non-admin, principal=self) only requires `role.is_some()`, not `reached`;
  a guest granted a folder that a label rule blocks gets `files[]` (up to 50 names+ids), the item path, label and ancestor
  steps for content the rule hides. Fix: require `reached` for non-admin callers and filter `files[]` by `item_dec(me).reached`.
- api/src/routes/agents.rs:433-436 `POST /agent-api/search` never checks the owner: a disabled user's (`users.disabled_at`)
  agent token keeps working and returning content. Also no way to revoke/rotate a token (no endpoint; contract change needed).

### Medium
- api/src/scan.rs:399-410 a scan soft-deletes every key missing from the listing; a transient empty/partial listing (unmounted
  dir, wrong prefix) tombstones the whole tree, and a re-appearing key becomes a NEW item id: grants, file-level labels and
  links on the old id are silently lost (labels revert to inherit). Same for out-of-band renames. Needs a "mass removal" guard
  and key-based resurrection of removed_from_source rows (schema/behaviour change).
- api/src/routes/access.rs:150-215 `anyone` share links are governed only by `share_links`; `external_access=block` is not
  consulted, so a label with links=allow but external=block still hands the bytes to anyone with the URL (no session needed).
  Also `org` links ignore grants entirely (any internal user). Intended? Needs a product decision; at least warn in the Links tab.
- api/src/routes/items.rs:796-803 any Manager can clear/downgrade a Restricted label (`PUT /items/{id}/label` is manager-level,
  not admin); a folder manager can relabel to Public and open the subtree to guests/agents. Design decision, but undermines
  "a block beats any grant" governance; consider admin-only for downgrades from sensitive labels.
- api/src/routes/policy.rs:21-30 `GET /label-rules` returns org-wide `file_count` per label to every user incl. guests, and
  `/reach/summary` `totals.total_files` is the whole-org count even for non-admins (aggregate leak, no names).
- api/src/routes/agents.rs:555,534 `GET /receipts/{id}` replays `returned_items` paths from the query-time snapshot to the agent
  owner even after that owner lost access to those files (policy changed since). Owner sees stale paths/labels.
- api/src/routes/agents.rs:148-149,214 statement_timeout (3 s) aborts the transaction, so the receipt and audit event are not
  written (ADR section 6 says "the receipt still records the query"); an agent can probe with slow queries unrecorded.
- api/src/routes/meta.rs:34-75 login rate limit counts failures then reads in a separate statement from the insert (no lock): N
  concurrent guesses can exceed 5/15 min. Argon semaphore (2) bounds it in practice. Low-effort fix: advisory lock per email.

### Low
- api/src/routes/reach.rs:195-215 preview sample path for a bucket cell is "first file by name in (folder,label)"; when a file in
  that bucket has its own grant (single-file cell) the sample can name the wrong file. Cosmetic; counts are correct.
- api/src/engine/trace.rs:138-166 exposures list link paths for a principal that holds a role but is label-blocked (path only).
- api/src/routes/items.rs:458-471 upload does one INSERT + audit INSERT per file (<=50, inside one tx); bulk unnest is possible.
- api/src/auth.rs:206-215 view-as accepts any principal id including disabled users and non-existent ids only fail at session
  body (400); harmless (read-only, admin-only).
- api/src/scan.rs:249 scan lists the whole bucket into memory (ADR 10x story says O(1) memory merge-join; true cost ~200 B/key,
  ~200 MB at 1M keys). Fine at 100k; at 1M objects stream the listing and page `items`.
- 10x story: `Snapshot::load` runs 8+ queries and rebuilds the arena on EVERY request, including `/items/{id}/children`,
  `/search`, downloads and each share-link open (unauthenticated `anyone` links make this an easy DoS lever: no per-IP limit
  on `/api/s/{token}` or `/agent-api` before the token lookup). ADR risk 1's cached-snapshot mitigation is not implemented;
  add a per-IP limiter on `/s/` and an `Arc<Snapshot>` keyed by policy_version before 5k users.
- web/nginx.conf: no `limit_req` on /api/auth/login (API limiter is the only layer); HSTS is commented out for the compose demo
  (CloudFront policy in DEPLOY_AWS.md does set it).
- api/src/routes/policy.rs:21 `GET /sources` returns files_indexed to all users (aggregate only).

## Answers to the specific questions
- Can an agent/guest receive content a label rule blocks? Search/console/token API: no. Classification is fail-closed in SQL
  (`coalesce(fo.cls, b.cls, 1)`, unknown bucket = withheld; trashed/orphaned folders drop out; empty scope = nothing). Downloads,
  preview, content, links: gated by `reached`. The only leak found is metadata via /reach/trace (High above).
- Can a preview write? No: `preview_reach_change` and `Snapshot::preview/apply` operate on a cloned snapshot; only SELECTs run.
- Can view-as write? No: middleware returns 403 for any non-GET carrying X-View-As (except logout); `Ctx::is_admin()` is false in
  view-as; non-admin sending the header gets 403. Downloads while viewing as are audited with the admin as actor.
- Can a revoked/expired/blocked link be opened? No: revoked/expired/trashed give 404 `link_not_found`; label `share_links=block`
  gives 403 + `access.blocked` audit; folder links 409. Token is 32 base62 and stored hashed.
- Withheld counting: each file counted once, first failing check wins (owner lacks > outside scope > label blocks agents);
  matches ADR; counts exclude ids/snippets.

## Lead resolution (2026-11-20)
- FIXED High: reach.rs `get_reach_trace` now requires the caller to *reach* the item (effective_role), and filters the `files[]` list to files the caller reaches.
- FIXED High (partial): agent-api token lookup joins `users` and rejects tokens whose owner is disabled. Token revoke/rotate needs a contract change: left open.
- FIXED Medium (partial): scan refuses to tombstone when the listing is empty but the index is not. Partial listings and item-id churn for returning keys remain open.
- FIXED (integration): Files rename/trash permission check used the folder's own `trash` capability (never set on the root); now uses Editor-on-folder.
- Seen once in integration: a pooled connection reported "transaction already in progress" on `Snapshot::load` (likely a request cancelled mid-BEGIN); self-heals after one 500. Open.
- Checks after fixes: clippy -D warnings ok, cargo test 19+70 ok, sqlx prepare refreshed, vite build ok, integration smoke 2/2 against the real API.
