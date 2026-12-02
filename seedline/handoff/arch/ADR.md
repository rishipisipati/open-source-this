# ADR-001: Seedline architecture (frozen contract v1)

Status: accepted. One team, ~500 users, ~100k records (10x = ~1M): one Rust binary + Postgres 16, no queues/caches.

## 1. Boundaries
- `api` crate layout: `domain/` (pure, no sqlx/axum/tokio: `rules`, `replay`, `money`, `attribution`, `metrics`, `sim`),
  `adapter/` (`ShopAdapter` trait + `SimShop`, the only impl), `store/` (sqlx queries, one module per table group),
  `http/` (Axum handlers, DTOs with utoipa `ToSchema`, auth/CSRF middleware), `app/` (use-cases: advance, decide, publish).
- Handlers are thin: validate -> load via `store` -> pure `domain` fn (unit-tested, no DB) -> persist -> DTO.
- `ShopAdapter` (async trait): `pull_new_requests(day)`, `ship(&[RequestId])`, `pull_videos(day)`, `pull_orders(day)`,
  `deliver_invites(&[OutboxMsg]) -> Vec<InviteResult>`. `app::advance` orchestrates adapter + domain + store.
- Web (Svelte 5) renders server results only. It never evaluates rules, ROI or attribution; it formats integers.
  Types come from `openapi-typescript`; the Rust side asserts its utoipa spec matches `openapi.yaml` (paths, methods,
  schema names/required fields; `$ref`s to `Cents`/`Bps`/`Count`/`Id`/`Version`/`Timestamp` normalize to primitives).
  Ops-only, outside the contract: `GET /healthz` (no auth, `SELECT 1`) for compose healthcheck and smoke test.

## 2. Auth
- `users` table, single role, admin seeded from env (`SEED_ADMIN_EMAIL`/`SEED_ADMIN_PASSWORD`, documented in `.env.example`).
- argon2id (m=19456 KiB, t=2, p=1) in `spawn_blocking` behind a semaphore of 2; unknown email verifies a dummy hash.
- Sessions: 32 random bytes from OsRng, base64url in cookie `seedline_session`; DB stores only SHA-256 (`sessions.token_hash`).
  New token on every login (no fixation). Cookie: `HttpOnly; SameSite=Lax; Path=/; Secure` when PUBLIC_ORIGIN is https.
- Sliding expiry: idle 7 d, absolute 30 d. When a request arrives > 24 h after the last bump, set
  `expires_at = min(now + 7 d, absolute_expires_at)` and re-issue `Set-Cookie` (at most one write per session per day).
  Hourly task purges expired rows. Logout deletes the row and expires the cookie.
- CSRF: POST/PUT/PATCH/DELETE require `Origin` exactly equal to `PUBLIC_ORIGIN` (403 otherwise, missing counts as bad)
  and `Content-Type: application/json` when a body is present (415). SameSite=Lax is defence in depth.
- Login rate limit (in-process, single instance): 5 failures / 15 min per email, 20 / 15 min per client IP -> 429 +
  `Retry-After`. Client IP = socket peer unless `TRUSTED_PROXY=1`. Counters reset on restart (fine for one instance).

## 3. State ownership (single writer per fact)
| Data | Written by | Notes |
|---|---|---|
| sim_state | `app::advance` only | row lock `FOR UPDATE NOWAIT` -> 409 if busy |
| products.sample_stock | decide (approve -1, revert +1), seed | `CHECK >= 0` turns a race into 409 |
| creators profile stats | simulator | followers, avg_views, categories |
| creators notes/tags/stage | PATCH; stage also by sim/decisions | every stage change appends `creator_stage_events` |
| sample_requests | sim inserts + ships; decide mutates status | conditional `UPDATE ... WHERE status = ...` |
| videos, orders | simulator, append-only | `orders.attributed` computed once at insert |
| rule_sets | rules handlers | partial unique idx: one live, one draft |
| campaigns, outbox_messages | campaign handlers; sim sends/resolves, sets `done` | |
Client owns only UI state (focus, selection, URL filters, unsaved rule edits). Domain `*_at` come from `SimClock`
(epoch + current_day; user actions take the wall-clock time of day within it); all analytics windows use the sim clock.

## 4. Numbers
- Money `i64` cents (`Cents`), rates/ROI `i32` basis points (`Bps`). No floats anywhere in money paths (Rust or SQL).
- One rounding rule, `money::ratio_bps(num, den)`: i128 intermediate, round half up,
  `floor((2*num*10000 + den) / (2*den))`; `den == 0 -> None` (shown as "n/a", never infinity). Signed values
  (KPI deltas) round half away from zero. SQL mirror `ratio_bps()` exists only for CRM WHERE/ORDER BY; a test asserts equality.
- ROI bps = `ratio_bps(attributed_gmv, cost)`; 26200 = 2.62x. Commission per order = `round_half_up(gmv * commission_bps / 10000)`.
- `est_roi_bps` = expected GMV / (cogs + shipping + expected commission); expected GMV = creator's attributed GMV per
  closed shipped sample, trailing 90 d; null without history.

## 5. Attribution and metrics
- Order -> video -> creator (`orders(video_id, creator_id)` composite FK keeps them consistent).
- An order counts toward ROI iff its video came from a sample and `shipped_at <= ordered_at < shipped_at + 30 d`.
  Decided at insert by `domain::attribution`, stored in `orders.attributed` (ship dates never change afterwards).
- Cost = sample COGS + shipping (shipped samples) + commission on attributed orders. Value = attributed GMV.
- `gmv_30d_cents` = all orders on the creator's videos in the last 30 sim days (a creator stat, not ROI).
- Posted rate = closed samples with >= 1 video / closed samples; closed = shipped and (posted or shipped >= 30 d ago).
- Payback days = days from first ship until cumulative attributed GMV >= cumulative cost (null if not yet).
- Funnel = creators that ever reached each pipeline stage (from stage events); conversion vs previous stage.

## 6. Rules engine and replay
- DSL: ordered rules, first match wins, conditions AND-ed, closed field/op enums (see endpoints.md). Fallthrough is
  always `send_to_review`. A null actual never passes. Max 20 rules x 8 conditions. Typed serde structs; JSONB in DB.
- Pure `evaluate(&RuleList, &Snapshot) -> Verdict` (matched rule + per-condition `{field, op, expected, actual, passed}`).
  Arrival: the sim evaluates the live version; auto_* decides immediately
  (`decided_by_rule_version`, `verdict_trace` stored); send_to_review stays pending. Publish never re-decides pending
  rows; the inbox shows what the live version says now so a human can bulk-approve by verdict.
- Honest replay: every request stores a typed creator/product snapshot (`snap_*`) at request time, so replay sees what
  the rule would have seen then, not today's stats.
- `POST /rules/replay`: load the 90-day window once (one query: snapshots + realized outcome per request), evaluate live
  (before) and posted rules (after) in memory. Effective decision: auto_approve -> approved, auto_reject -> rejected,
  send_to_review -> what actually happened (pending rows are excluded from totals and flips).
- Outcomes: approved and actually shipped -> `realized` (attributed GMV, videos, wasted = cost if no GMV). Approved only
  in replay -> `estimated` from the creator's realized average on other closed samples in the window, else `none`.
  Totals report `estimated_gmv_cents` separately so the UI never passes estimates off as facts.
- Flips = effective decision differs; sorted by impact (sold GMV or wasted cost) desc, then request id; filter/paginate
  server-side. `changed_by_draft` marks conditions added/edited vs the live rule with the same id.
- One draft row with `revision` (optimistic concurrency); publish is one tx: check revision, live -> archived, draft -> live.

## 7. Simulator determinism
- RNG `ChaCha8Rng::from_seed(sha256(seed || day || stream_tag))`, one stream per concern (requests, posting, orders,
  invites) so adding a stream never shifts the others. Entities iterated in id order; no HashMap iteration, no wall clock.
- Advancing N days = N single-day ticks, each its own transaction under the sim_state lock. Given the same seed and the
  same sequence of user decisions, the world is identical (property test: advance(2) == advance(1); advance(1)).
- `SEED_DEMO=true`: 12 products / 3 categories, ~400 creators, then 120 days via the same tick code with a seeded "human".

## 8. Risks at 10x (~1M records)
1. Replay latency (~10k requests in window): budget p95 < 150 ms; eval is ms, the outcome query is the risk (covered by
   the `*_sample_request_idx` indexes). Bench with `SEED_SCALE=10`; add an in-memory window cache only if it fails.
2. Compute-on-read `creator_metrics` over ~1M orders makes the ROI-sorted CRM list slow (100-300 ms). Pre-planned fix:
   `creator_stats` table refreshed for touched creators inside advance/decision transactions; trigger p95 > 200 ms.
3. Sim advance holding locks: a 30-day advance at 10x volume blocks decisions. Mitigated by per-day commits, `NOWAIT`
   409 for concurrent advances, and conditional updates so a racing decision fails cleanly (409) instead of corrupting.

## 9. Flow -> endpoint map (gate)
| Screen | Flow | Endpoint(s) |
|---|---|---|
| Sign-in | boot session check; submit, error, rate limit | GET /auth/me; POST /auth/login |
| Shell | sidebar shop, sim day, pending pill; sign out | GET /auth/me; POST /auth/logout |
| Overview | KPIs, funnel, GMV chart, top/bottom 5, banner; `t` 30/90 | GET /overview?days= |
| Overview | `s` advance 1 day (then refetch overview + me) | POST /sim/advance |
| Requests | list, filters, search, paging, pending count | GET /requests; GET /products (category options) |
| Requests | detail pane full trace, `e` | GET /requests/{id}/explanation |
| Requests | `a`/`r`, `u` undo; bulk approve/reject/undo | POST /requests/{id}/decision; POST /requests/bulk-decision |
| Requests, Rules | `Enter` creator drawer | GET /creators/{id} |
| Rules | load live + draft | GET /rules |
| Rules | debounced replay, flip filter + paging | POST /rules/replay |
| Rules | autosave draft, Discard, Publish modal | PUT /rules/draft; DELETE /rules/draft; POST /rules/publish |
| Rules | History `h`, view, Restore as draft | GET /rules/versions; GET /rules/versions/{v} + PUT /rules/draft |
| Creators | table filter/sort/page/search | GET /creators; GET /products (categories) |
| Creators | drawer, `[`/`]`, Overview/Requests/Videos tabs; Orders tab | GET /creators/{id}; GET /creators/{id}/orders |
| Creators | notes, tags, Move stage | PATCH /creators/{id} |
| Outreach | list; open / new / save composer; product picker | GET /campaigns; GET /campaigns/{id}; POST /campaigns; PUT /campaigns/{id}; GET /products |
| Outreach | live audience count; template preview, `]`/`[`, unknown-variable hint | POST /campaigns/audience-preview; POST /campaigns/template-preview |
| Outreach | Launch / resume, Pause `p` | POST /campaigns/{id}/launch; POST /campaigns/{id}/pause |
| Outreach | outbox table | GET /campaigns/{id}/outbox |
Check: all 6 screens have endpoints; all 30 operations appear above (3 auth, 1 sim, 1 overview, 4 requests, 7 rules,
4 creators, 1 products, 9 campaigns); no operation lacks a screen. **Gate: pass.**
