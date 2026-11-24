# ADR-001: Ullage architecture (contract freeze v0.1)

Status: accepted, 2026-11-23. Inputs: brief + design spec. Artifacts: `openapi.yaml` (24 endpoints, source of truth), `endpoints.md` (lane cheat sheet), `schema.sql` (migration 0001).

## 1. Boundaries
- One Rust process (Axum + Tokio + sqlx), one Postgres 16. No queue, no cache, no second service: ~500 users / ~100k rows
  fits in one process and a few indexes. Modules: `http` (handlers, auth, problem+json) -> `domain` (pure functions,
  no IO) <- `store` (sqlx queries). `domain` owns runout projection, reorder window, landed cost, best-buy ranking,
  load evaluation, trip timing, simulator step. It is unit-tested with fixed inputs and is the only place these rules exist.
- Frontend (Svelte 5) renders, formats and handles interaction. It never re-implements domain math: drag calls
  `POST /api/plan/evaluate` (150 ms debounce, abort the in-flight request on a new one), drop calls `PATCH /api/loads/{id}`.
  Allowed client-side derivations are presentation only: micros -> "$2.3417", minutes -> "6 h 20 m", bar widths, pixel <-> time.
- `POST /api/plan/evaluate` is read-only and stateless (request + DB snapshot at sim now). `PATCH` re-runs the same
  evaluation server-side and stores `check_status`; the client's last evaluate result is never trusted.
- `GET /healthz` (liveness + DB ping) is outside `/api` and the contract: an ops probe with no UI.

## 2. Auth
- `users` table (email unique, lowercase), password hashed with argon2id (OWASP params: m=19 MiB, t=2, p=1), verified
  in `spawn_blocking`. Demo admin seeded from `.env.example` (`DEMO_ADMIN_EMAIL`, `DEMO_ADMIN_PASSWORD`). No user admin UI.
- Login creates a 32-byte random token; the cookie `ullage_session` carries it; `sessions.token_hash` stores sha256(token).
  Cookie: `HttpOnly; SameSite=Lax; Path=/; Secure` (Secure off only for http://localhost).
- Sliding expiry: `expires_at = last_seen_at + 12 h`; refreshed at most once per 5 min per session (no write per request);
  absolute cap 7 days from `created_at`. Logout deletes the row. Expired rows purged hourly by an in-process task.
- CSRF: every non-GET/HEAD request must send `Origin` equal to `APP_ORIGIN`; otherwise 403 problem+json. SameSite=Lax
  is the second layer. No CSRF tokens needed. CORS: same origin only (Vite proxies `/api` in dev).
- Login throttle: in-memory per (IP, email), 10/min -> 429. Same 401 for wrong email or password. All other `/api` routes
  need a session (401 -> Sign-in).

## 3. State ownership
| State | Owner (sole writer) | Notes |
|---|---|---|
| users, sessions | auth module | |
| sim_clock, plan_settings | sim module | single rows (`id = 1`) |
| tank_readings | sim step (source sim), load delivery (source delivery), reset (seed) | append-only |
| rack_prices | sim step / reset; Setup inline edit (PATCH) | one row per terminal x supplier x product x day |
| loads, load_drops, load_compartments, load_events | loads module; sim step (auto-deliver) | `version` bump on every write |
| reference (sites, tanks, terminals, suppliers, contracts, trucks, shifts, sales rates) | seed / reset only | read-only via API |
- The browser owns only UI state (selection, drag ghost, filters, sort, theme, tray collapsed). After any mutation
  the screen refetches its read endpoint; no client-side domain cache.
- Concurrency: loads use optimistic `version` (stale -> 409). Lane overlap is a DB exclusion constraint (gist on
  truck + time range), so two planners cannot double-book a truck even under a race. Sim step and reset take
  `SELECT ... FROM sim_clock FOR UPDATE`, serialising them against each other; load writes read `now_at` in the same txn.

## 4. Numeric representation
- Gallons: `integer`. Prices per gallon: `bigint` micro-dollars (`2.3417 $/gal = 2_341_700`); rack prices are 4-decimal so
  `price_micros % 100 = 0` (CHECK). Totals: `bigint` cents. Durations: integer minutes. Distances: integer metres. No floats
  in money paths; Rust uses `i64`, with `i128` for products (micros x gallons) before rounding.
- Freight: `road_m = round(haversine_m x road_factor_milli / 1000)` (factor 1250; haversine is the one f64 step, rounded to
  whole metres immediately); `freight_micros = round(road_m x freight_micros_per_gal_km / 1000)`.
- Landed = rack + freight + tax (exact, CHECKed in `loads`). Cents per component = round_half_up(micros x gal / 10_000);
  `total_cents = rack_cents + freight_cents + tax_cents` so the cost breakdown always adds up on screen.
- Coordinates are `numeric(9,6)` (not money). Percent fill is an integer 0..100 computed by the API.

## 5. Domain rules (contract for `domain`)
- Projection: latest reading, then subtract hourly `tank_sales_rates` (by hour of day, minute-prorated) and add
  in-flight deliveries (planned-and-assigned loads count only in evaluate's "what if", not in inventory). Horizon 24 h.
  `runout_at` = projected 0 gal; reorder window opens when ullage >= `target_drop_gal`, closes at `safety_gal`.
- Inventory severity: red if runout < 12 h (`inventory_red_minutes`) or already below safety; amber if in reorder window
  or runout < 24 h; else green. Summary counts use the same rules over all tanks.
- Trip: start at terminal -> load (30 min) -> drive -> unload (45 min) per drop -> return to terminal; speed 60 km/h.
- Evaluate severities: runout red if arrival after runout, amber if margin < 2 h; fit red if any compartment
  over its capacity or the tank's ullage at arrival (compartments filled in position order); shift amber > 85 % of
  `limit_minutes`, red > limit (lane also marks > legal max 14 h); landed amber if delta vs best > 1 cent (10_000 micros).
  `overall` = worst. Blocking issues (409 on PATCH): overlap, start before sim now, outside plan window, not planned.
- Best buy: one option per contract valid today for (terminal, product); price = today's rack. Rank by landed asc,
  tie-break by allocation remaining desc then terminal code. Allocation remaining = allocation - gallons of all loads on
  that contract (planned loads reserve). Options with remaining < requested gallons or no price: `rank = null`, listed last.
- Status machine: planned -> dispatched -> loaded -> delivered, one step at a time; dispatch requires a truck. Delivered
  appends a `delivery` reading per tank (latest projected + delivered, capped at capacity) and freezes the price snapshot.

## 6. Simulated clock
- `sim_clock.now_at` is "now" for all domain logic (projection, evaluate, best buy "today", event times). `now()` is used
  only for audit columns (`updated_at`, session expiry). Plan window = [04:00 UTC of the sim day, +24 h).
- `POST /api/sim/step {hours}` advances hour by hour in one transaction: draw each tank down by rate x noise (deterministic
  RNG keyed by seed, step index, tank id), write a reading, auto-deliver dispatched/loaded loads whose arrival has passed
  (simulator events, `user_id` null), and at a day boundary write the next day's rack prices (seeded random walk). Returns
  the step log. `POST /api/sim/reset` truncates loads/readings/prices/shifts and regenerates the seed (same seed = same data);
  users and sessions survive. Real data later: same engine, readings inserted by an importer, clock pinned to wall time.

## 7. Top 3 risks at 10x (~5,000 users / 1M rows, still one org)
1. Evaluate hot path. Many planners dragging = bursts of evaluate calls. Budget: p95 < 25 ms, at most 4 queries, all on
   indexes (readings PK range, rates PK, prices (product, date), contract sum index, lane gist). Client aborts stale
   requests. Mitigation if it breaks: load the board's static inputs once per request batch; still no cache service.
2. Write contention on the board and the simulator. Sim step locks the clock row and writes for every tank; at 10x
   (~1,200 tanks x 24 h) a +24 h step is ~29k rows in one txn, a few seconds that block load writes. Mitigation:
   cap step at 24 h (done), batch inserts with UNNEST, keep load writes short; 409s are surfaced, never silently retried.
3. Reading volume. Hourly readings are ~1M rows/year at today's size, 10M at 10x; a real 5-minute ATG feed is 12x that.
   PK (tank_id, read_at) keeps history scans cheap; plan monthly range partitioning or hourly rollups before importing
   real feeds. Allocation sums over loads stay index-backed (`loads_contract_id_idx`).

## 8. Flow -> endpoint map
| Screen / flow | Endpoints |
|---|---|
| App shell: boot, top-bar sim clock, Sign out | `GET /api/auth/me`, `GET /api/sim/clock`, `POST /api/auth/logout` |
| Sign-in | `POST /api/auth/login` (401 wrong creds, 429 throttled) |
| Inventory: table, filters, summary strip, sparklines | `GET /api/inventory`, `GET /api/products` |
| Inventory: site drawer chart + "Why this runout time" | `GET /api/sites/{siteId}/inventory` |
| Inventory: "Find best buy" / "Create load" | navigate to Best Buy; `POST /api/loads` (server picks best buy and split) |
| Best Buy: product, site picker, ranked table, Why | `GET /api/products`, `GET /api/sites`, `GET /api/best-buy` |
| Best Buy: 7-day price sparklines | `GET /api/rack-prices/history` |
| Best Buy: `c` create load from option | `POST /api/loads` (with terminal_id, supplier_id) |
| Dispatch: lanes, shifts, tray, now line | `GET /api/dispatch/board` |
| Dispatch: drag / keyboard move live chips | `POST /api/plan/evaluate` |
| Dispatch: drop / Enter commit, Delete unassign, Undo | `PATCH /api/loads/{loadId}` |
| Dispatch: Why drawer, "retry evaluation" | `GET /api/loads/{loadId}` (fresh evaluation) or `POST /api/plan/evaluate` |
| Dispatch: Auto-suggest loads | `POST /api/loads/suggest` |
| Loads: list, status chips with counts | `GET /api/loads` |
| Loads: detail drawer (compartments, cost, timeline) | `GET /api/loads/{loadId}` |
| Loads: `a` advance, Delivered confirm | `POST /api/loads/{loadId}/advance` |
| Setup: simulator +1 h / +6 h / Reset seed, step log | `POST /api/sim/step`, `POST /api/sim/reset`, `GET /api/sim/clock` |
| Setup: Sites / Terminals (+contracts) / Trucks tabs | `GET /api/sites`, `GET /api/terminals`, `GET /api/trucks` |
| Setup: Rack prices tab, inline edit | `GET /api/rack-prices`, `PATCH /api/rack-prices/{priceId}` |

Notes: "Review contracts in Setup" (Best Buy) -> Terminals tab lists contracts + allocation left (`GET /api/terminals`).
Loads are single-product, at most two drops, one tank per product per site; mixed-product loads are out of v0.1.

## 9. Freeze gate
Checked every screen and flow in spec.md section 3 against the table above, and every one of the 24 operations in
openapi.yaml against a row. Screens without an endpoint: none. Endpoints without a screen: none (`/healthz` is outside the
contract, see section 1). Result: GATE PASSED, frozen at v0.1.0; later changes go through ARCH (openapi diff + endpoints.md).
