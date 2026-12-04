# ADR-001 Plumbline architecture and API contract

**Contract frozen 2026-12-03.** Files: `openapi.yaml` (32 operations), `endpoints.md`, `schema.sql`. Changes after the freeze go through `changes.md` (lead approves).

## Context
One small credentialing team (~5 staff, ~500 candidates/yr, ~240 items, ~50k responses). "10x" = ~5,000 candidates/yr, ~2,400 items, ~500k-1M responses, maybe 400 candidates starting one sitting at the same minute. That fits one Rust process and one Postgres 16. **No queues, caches-as-services, workers or extra services.**

## Decisions
**Boundaries.** One binary (Axum + Tokio, sqlx) with modules: `http` (routes, extractors, auth, Origin check, Problem mapping, 4-dp rounding), `store` (sqlx queries, transactions), `engine` (all psychometrics, evaluation, auto-fill, simulation, scoring, flags, explain traces). `engine` is pure: no I/O, no clock, no global RNG; inputs are plain structs, the simulator takes an explicit seed (ChaCha8). Same input, same output, so it is unit- and snapshot-tested without a database. Heavy calls (results over thousands of attempts, simulate) run in `spawn_blocking`. The Svelte client never computes statistics; it renders `Stat` values and their `ExplainTrace`s. Its only local checks are presentational (bank-row warning chips from `enemy_ids`, `over_exposed`, `status` already in `ItemSummary`); `/forms/evaluate` and publish stay authoritative.

**Auth.** `users` + argon2id (m=19 MiB, t=2, p=1). Login issues a 256-bit random token in `pl_session` (HttpOnly, Secure, SameSite=Lax, Path=/api); only its SHA-256 is stored in `sessions` (12 h idle, 7 d absolute, rotated on login, deleted on logout). CSRF: every POST/PUT/PATCH/DELETE must carry an `Origin` equal to `PUBLIC_ORIGIN`, else 403 (SameSite=Lax is the second layer). Candidates redeem an access code at `POST /api/delivery/session` and get `pl_attempt` (SameSite=Strict, Path=/api/delivery), a `sessions` row of kind `attempt` bound to the candidate; removing the candidate cascades it away. Delivery handlers accept only `pl_attempt`; staff handlers only `pl_session`. Answer keys and rationales are never serialised on `/api/delivery/*` (separate DTO without the fields; a contract test asserts it). Rate limits are in-process (single instance): login 5 failures/60 s per email and per IP; code redeem 10 failures/60 s per IP (failures only, so a test centre behind one NAT is fine).

**State ownership.** The server owns form drafts. Builder loop: local change, then `POST /forms/evaluate` with the unsaved `item_ids` + cut + length (debounced 150 ms; the client aborts the in-flight request and drops stale replies by sequence number), and `PATCH /forms/{id}` autosave (debounced ~800 ms, carries `version`; 409 `version-conflict` means reload). Auto-fill = `POST /forms/assemble` (returns the full list + per-pick reasons, stores nothing), then the normal evaluate + PATCH; "u" undo restores the previous list client-side and PATCHes it. Items use the same `version` check on PATCH and transitions.

**Published forms are immutable.** `POST /forms/{id}/publish` runs in one transaction: `SELECT ... FOR UPDATE` the form, check `version`, re-run the engine evaluation on the saved draft (422 `publish-blocked` with violations if any is blocking), write each item's stem/options/key/domain/level into `form_items.snapshot`, then set `status='published'`. Afterwards the API returns 409 `form-published` and DB triggers reject any UPDATE/DELETE of the form or its items. Delivery, grading and results read only snapshots, so later item edits (or "Send to review") never alter what candidates saw. Sittings may reference only published forms (trigger + 422).

**Attempt timing is server-side.** `POST /delivery/attempt/start` is allowed only inside [opens_at, closes_at] and fixes `deadline_at = started_at + ceil(duration_minutes x multiplier)` (multiplier stored as `time_multiplier_pct`). The deadline is not clamped to `closes_at`: a candidate who starts inside the window gets their full (accommodated) time. `PUT .../responses/{position}` is rejected with 409 `attempt-closed` after `deadline_at + 5 s` (network grace) or once submitted. Submit is idempotent; after the deadline it records `reason=timeout, submitted_at=deadline_at`. Expired open attempts are finalised lazily (on `GET /delivery/attempt`, on results reads) and by a 60 s Tokio interval task in the same process (partial index `attempts_open_deadline_idx`). The client timer counts to `deadline_at` corrected by `server_now` skew; it is display only.

**Numbers.** Statistics are `f64` in the engine and `double precision` in Postgres, never rounded in storage; the API rounds to 4 dp (half away from zero); the UI formats (2 dp, % for rates). Values that are undefined (n=0, zero variance) are `null`, not 0. Scores, counts and cut scores are integers; pass = score >= cut. Exact config ratios are integers (`weight_bp`, `time_multiplier_pct`). Definitions: p = correct/n; r_pb = corrected item-rest point-biserial; KR-20 standard with population variance; SEM = SD x sqrt(1 - KR20); upper/lower = top/bottom 27% by total (ties broken by attempt id, deterministic). Projections for drafts: E[X] = sum p_i; SD_X ~= sum r_pb_i x sqrt(p_i q_i) (item-total correlation approximated by bank r_pb; stated as a caveat in the trace); pass rate = 1 - Phi((cut - 0.5 - E[X]) / SD_X). Items with pooled n < `min_n_for_stats` use domain priors and set `estimated`. Bank stats pool per-form stats n-weighted (`item_bank_stats` view); exposure = submitted attempts that included the item; over-exposed when exposure > `program.max_exposure`. Trace `steps` show rounded inputs, `result` is computed unrounded, so the last digit of a hand check can differ (documented as a caveat when it does).

**Stats refresh.** No background job: the engine recomputes a form's analysis when `GET /forms/{id}/results` finds the `form_analysis_cache` fingerprint (attempt count, max submitted_at) stale, and at the end of `simulate`; in the same transaction it upserts `item_form_stats`, which feeds the bank. Consequence: real submissions show up in bank stats after someone opens Results (acceptable; noted in the Items explain caveat).

**Errors and paging.** RFC 9457 Problem with a stable `code` (listed in `openapi.yaml` Conflict description). Items list uses limit/offset + `total` (sorting by computed stats makes keyset paging awkward; 2,400 rows at 10x is cheap). Every other list is small and unpaged.

## Top 3 risks at 10x and mitigations
1. **Results recompute cost.** 4,000 attempts x 60 = 240k responses loaded per cold read; several staff opening Results at once would repeat it. Mitigation: fingerprinted `form_analysis_cache` (one row per form/sitting), single-flight per form (a keyed `tokio::sync::Mutex` so concurrent readers wait for one compute), `spawn_blocking`, one bulk query on `attempts_form_submitted_idx` + `responses` PK. Budget: cold < 500 ms, warm < 20 ms.
2. **Sitting-start burst.** 400 candidates redeem/start within a minute, then save every ~20-30 s (~20 writes/s) behind one NAT. Mitigation: failures-only redeem limit; save is one idempotent upsert (no transaction, PK target); session lookup is a PK hit; sqlx pool 20 with acquire timeout and 503 Problem on exhaustion; the player caches answers locally and retries with backoff without blocking navigation; `GET /delivery/attempt` (~40 KB) is called once per load, not per item. k6/oha script against 400 virtual candidates is the release gate.
3. **Evaluate latency in the signature builder.** Every drag/keystroke triggers evaluate; if p95 exceeds the debounce, results arrive out of order and the panel flickers. Mitigation: client aborts in-flight requests and ignores stale sequence numbers; server does 3 indexed queries (items by `id = ANY`, enemy pairs both sides, program + domains) and an O(k^2) engine pass with k <= 300; target p95 < 50 ms. If `item_bank_stats` aggregation shows up in profiles, materialise it into a table written by the same recompute (no API change).

## FLOW -> ENDPOINT (every spec.md interaction)
| Screen / action | Endpoint(s) |
|---|---|
| App shell boot, program name, auth probe | GET /api/auth/me |
| Sign-in submit (incl. "too many attempts") | POST /api/auth/login (401, 429) |
| User menu: sign out | POST /api/auth/logout |
| Theme toggle, shortcut sheet, "Taking an exam?" link, nav | client only |
| Items: load / filter / search `/` / sort / page / clear filters / retry | GET /api/items |
| Items: domain/level options; builder domain sections and weights | GET /api/blueprint |
| Items: select row, stats strip, `e` explain p / r_pb | GET /api/items/{id}/stats |
| Items: open drawer (Enter) | GET /api/items/{id} |
| Items: New item `n`, save | POST /api/items |
| Items: edit + Cmd/Ctrl+Enter save, enemies combobox save | PATCH /api/items/{id} |
| Items: enemies combobox search by ID | GET /api/items?q= |
| Items: status transition with required comment | POST /api/items/{id}/transitions |
| Builder: form picker; Results form picker; New-sitting form select | GET /api/forms (?status=published) |
| Builder: New form | POST /api/forms |
| Builder: open form | GET /api/forms/{id} + GET /api/blueprint |
| Builder: bank list, filters, "hide over-exposed", search | GET /api/items?status=approved&hide_over_exposed=true |
| Builder: add `a` / remove `x` / drag / reorder Alt+arrows / cut slider | POST /api/forms/evaluate (150 ms) + PATCH /api/forms/{id} (autosave) |
| Builder: explain KR-20 / mean / pass rate / SD; violations list; retry banner | POST /api/forms/evaluate (traces + violations in response) |
| Builder: Auto-fill `Shift+A`, per-row "why" popover | POST /api/forms/assemble, then evaluate + PATCH |
| Builder: undo `u` | client restores list + PATCH /api/forms/{id} |
| Builder: Publish form (modal confirm) | POST /api/forms/{id}/publish |
| Sittings: Upcoming / Past tabs, retry | GET /api/sittings?when= |
| Sittings: select sitting, roster, seat meter | GET /api/sittings/{id} |
| Sittings: New sitting | POST /api/sittings |
| Sittings: edit sitting (window, seats) | PATCH /api/sittings/{id} |
| Sittings: Add candidate `n` (code returned, copied) | POST /api/sittings/{id}/candidates |
| Sittings: Remove candidate `x` (modal) | DELETE /api/sittings/{id}/candidates/{cid} |
| Sittings: Copy code `c` | client clipboard |
| Sittings: Simulate N candidates | POST /api/sittings/{id}/simulate |
| Player: enter access code; instructions (duration, extended) | POST /api/delivery/session |
| Player: Start exam | POST /api/delivery/attempt/start |
| Player: reload / resume | GET /api/delivery/attempt |
| Player: select option 1-4/a-d, flag `f`, "Reconnecting..." retry | PUT /api/delivery/attempt/responses/{position} |
| Player: next/prev, review grid, "show unanswered", hide timer | client only (state from Attempt) |
| Player: Submit exam (modal); time-up auto submit | POST /api/delivery/attempt/submit |
| Results: KPI tiles + explain, histogram + cut, item table, sort/filter by flag | GET /api/forms/{id}/results |
| Results: open item detail, distractor table, flag chip explain | GET /api/forms/{id}/results/items/{itemId} |
| Results: Send to review `s` | POST /api/items/{id}/transitions {to: in_review} |
| Results: "Go to Forms" / "Go to Sittings" | client nav |
| Ops: compose / load-balancer health check | GET /api/health (only endpoint without a screen, by design) |

**Gate result:** every spec action maps to an endpoint or is explicitly client-only; every endpoint maps to a screen except `GET /api/health` (ops). `PATCH /api/sittings/{id}` maps to an "Edit sitting" action the spec implies (sittings are scheduled and change) but does not draw: design should add an Edit button in the sitting detail header (open question, below).

## Lint notes and deviations
- Redocly: valid, 1 warning (`operation-4xx-response` on `/api/health`): a health probe has no client error to report; accepted.
- `required`, `enum` and operation `tags` lists of bare identifiers are written inline (`[a, b]`) to stay within the 2,500-line cap; there are no flow mappings and no prose in flow style.
- `Stat.estimated` and `ExplainTrace.caveats` are omitted when false/empty (serde `skip_serializing_if`), so clients default them.

## Open questions (do not block the freeze)
1. Design: add "Edit sitting" to the sitting detail (PATCH exists); and Results has an optional `sitting_id` filter the UI may expose later.
2. Lead: license is Apache-2.0 in `info.license`; confirm.
3. Lead: content edits on approved items are refused (409 `item-locked`); reviewers must "send to review" first. Confirm this is the wanted workflow.
