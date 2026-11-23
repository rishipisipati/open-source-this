# Coffer API endpoints (35) — read this first

Base `/api`. Cookie `coffer_session` unless noted. Every GET accepts `X-View-As: <principal id>` (admin only); with that header any other method returns 403 `view_as_read_only`. Errors are problem+json with a `code`; only branchable codes are listed. Contract: `openapi.yaml`. Design rationale: `ADR.md`.

## Auth and meta
- `GET /meta` — public instance info (no auth) — `version`, `public_origin` (curl snippet, link URLs), `demo_email` (sign-in hint, null unless seeded)
- `POST /auth/login` — sign in, sets cookie (no auth) — in `email`, `password`; out `Session`; 401 `invalid_credentials`, 429 `rate_limited` + `Retry-After`
- `POST /auth/logout` — end session, clear cookie — 204
- `GET /auth/session` — who am I, resolve view-as, slide expiry — `user`, `is_admin`, `viewing_as` (Principal with `group_names`), `read_only`; 401 sends the UI to sign-in

## Principals
- `GET /principals` — pickers, Reach rail, audit actor filter — `kind` = person|guest|group|agent, `q` prefix; rows `id, kind, name, external, email, organization, group_names, member_count, guest_member_count, owner`

## Items (Files screen)
- `GET /items/{id}` — drawer header and breadcrumb — `ItemSummary` + `breadcrumb[]`, `my_role`, `can[]` (preview, download, upload, rename, trash, share, set_label, manage_links), `read_only_reason`, `links[]` (ShareLink with computed `status` active|blocked|expired|revoked and `blocked_by`)
- `GET /items/{id}/children` — tree rail (`kind=folder`) and table (`kind=all`), folders first — `q` name filter, `sort` name|size|modified|label (prefix `-` for desc), `cursor`, `limit`; rows `ItemSummary` (`label.effective/own/inherited_from`, `access_count`, `size_bytes` files, `file_count`/`has_children` folders)
- `GET /items/{id}/preview` — Preview tab from the index, no storage read — `kind` text|markdown|csv|json|none, `text` (first 256 KiB), `truncated`
- `GET /items/{id}/content` — Download, streamed bytes (viewer+) — 403 `blocked_by_label_rule` when a rule blocks the caller; 409 `storage_changed` if the object changed since the scan; audits `item.download` / `access.blocked`
- `POST /items/{id}/files` — Upload (editor), multipart `files[]`, ≤ 25 MiB each, ≤ 100 MiB total — `on_conflict` rename|fail; out `items[]`; 409 `name_taken`, 413 `payload_too_large`
- `POST /items/{id}/folders` — New folder (editor) — in `name`; 201 `ItemSummary`; 409 `name_taken`
- `PATCH /items/{id}` — Rename (editor), renames in storage — in `name`; 409 `name_taken`, `rename_too_large` (S3 folder > 1,000 objects)
- `POST /items/trash` — soft delete (editor on each, all or nothing) — in `item_ids[]` (≤ 200); 204
- `PUT /items/{id}/label` — Label tab Save (manager) — in `label` (null = inherit), `if_policy_version`; out `policy_version`, `item`; 409 `stale_policy`

## Access: access list, grants, links
- `GET /items/{id}/access` — Access tab: who reaches it and why — `entries[]`: `principal`, `role` (null if blocked), `source` direct|inherited|group|agent_owner, `why` sentence, `granted_on`, `grant_id` (direct, removable), `blocked` {reason, label, detail}
- `POST /grants` — Commit grant from Share modal or Reach (manager); upserts role — in `principal_id` (user|group), `item_id`, `role`, `if_policy_version`; out `Grant` (`id` for Undo); 409 `stale_policy`
- `DELETE /grants/{id}` — toast Undo, Access-tab Remove (manager) — 204
- `POST /items/{id}/links` — create share link (manager) — in `access` org|anyone, `expires_at`; out ShareLink with one-time `url`; 409 `blocked_by_label_rule` if the label blocks links
- `DELETE /links/{id}` — revoke link (manager), idempotent — 204

## Reach (signature)
- `GET /reach/summary` — summary strip + treemap level — `principal_id`, `folder_id` (omit = top); out `totals` {total_files, reached_files, reach_pct, reached_by_label, blocked_files, blocked[] by reason+label}, `tiles[]` {folder_id, kind folder|files_here, name, path, label, has_children, file_count, reached_files, reach_pct, blocked_files, blocked[]}, `breadcrumb`, `exposures_count`, `exposures[]` (≤ 50)
- `GET /reach/trace` — trace panel, Access-tab expand — `principal_id`, `item_id`, `files` (0–50); out `steps[]` {kind membership|owner|grant|inherited|label_rule|agent_scope|result, title, detail, item, role, label, blocked}, `result` {reached, role, blocked}, `counts` (folders), `files[]` with own decision
- `POST /reach/preview` — blast radius without writing (Reach drag, Share modal, Label tab, Policy toggles, Access Remove) — in `changes[]` (op grant_add|grant_remove|item_label|label_rule, ≤ 12, applied in order), optional `map` {principal_id, folder_id}; out `policy_version`, `files_gained`/`files_lost` {total, by_label}, `already_reachable`, `blocked[]` {reason, label, count, detail, sample_paths}, `principals_affected` {total, users, guests, groups, agents}, `per_change[]`, `links_newly_blocked/unblocked`, `sample_gained/lost`, `tile_deltas[]` (when `map` sent)

## Policy
- `GET /label-rules` — rule matrix, Label-tab rule summary (any user) — `policy_version`, `rules[]` {label, external_access, agent_access, share_links (allow|block), file_count}
- `PATCH /label-rules` — Save pending rule changes atomically (admin) — in `rules[]` partial patches, `if_policy_version`; out full matrix; 409 `stale_policy`
- `GET /sources` — Sources cards, Files "no source" state, root folder for the tree — `id, name, kind local|s3, root (admin), root_item_id, files_indexed, last_scan` {status running|succeeded|failed, added, changed, removed, error}; poll every 2 s while running
- `POST /sources/{id}/scan` — Scan now (admin), background — 202 `Scan` (running); 409 `scan_in_progress`

## Search
- `GET /search` — top-bar search (reach-filtered, top 8 per group) — `q`; out `files[]`, `folders[]` hits {id, kind, name, path, label, snippet, snippet_parts[] {text, match}}; never reports withheld counts

## Agents and receipts
- `GET /agents` — agent list (admin all, others own) — `id, name, owner, scope[] {id, path}, token_prefix, queries_7d`
- `POST /agents` — Create agent (admin any owner; internal user self) — in `name`, `owner_id`, `scope_folder_ids[]`; out `agent` + one-time `token`
- `POST /agents/{id}/query` — Console run as agent (admin or owner); writes receipt `via=console` — in `query`, `limit`; out `results[]` (SearchHit + `rank`), `returned`, `withheld` {label_blocks_agents, outside_agent_scope, owner_lacks_access, total}, `receipt_id`, `receipt_display_id`
- `POST /agent-api/search` — **bearer token** API for LLM/MCP clients; same pipeline, receipt `via=api`, 60/min/token — same in/out as console; 429 `rate_limited`
- `GET /receipts` — Receipts tab (admin all, owners their agents) — `agent_id`, `cursor`, `limit`; rows {id, display_id, agent, query, via, returned, withheld, created_at}
- `GET /receipts/{id}` — receipt drawer, console receipt link — + `invoked_by`, `policy_version`, `returned_items[]` {id, path, kind, label} (snapshot at query time)

## Audit
- `GET /audit` — audit log (admin) — `action` (repeatable), `actor_id`, `from` (incl), `to` (excl), `cursor`, `limit`; out `events[]` {id, occurred_at, actor, action, severity normal|warn|danger, target_kind, target_id, target_display, summary, detail}, `total`, `total_is_lower_bound`

## Share links (C1, endpoint 35)
- `GET /s/{token}` — open a share link; streams the file as an attachment — `anyone` links need no session; `org` links need an internal user's session (401 without, 403 `forbidden` for guests); 404 `link_not_found` (unknown, revoked, expired); 403 `blocked_by_label_rule`; 409 `folder_link_unsupported` (folder links, v1); audits `link.open` / `access.blocked`. ShareLink `url` = `${public_origin}/api/s/{token}`. Problem codes and `AuditAction` gain `link_not_found`, `folder_link_unsupported`, `link.open`.
