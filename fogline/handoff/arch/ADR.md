# ADR-001: Fogline architecture (frozen with openapi.yaml, schema.sql, moments.md)

Status: proposed for freeze. Load target ("10x"): one player, 1,000 matches, about 2.5M one-second ticks, on a laptop. No queues, caches or extra services: one Axum process, one Postgres.

## 1. Boundaries
- `crates/engine`: pure Rust, no I/O, no tokio, no sqlx, no clock (callers pass `received_at`). Deps: serde, serde_json, rand_chacha, thiserror. Modules:
  `gsi` (lenient parse: every field `Option`, unknown fields ignored, `#[serde(default)]`), `normalize` (packet stream to one `Tick` per game second, forward-fills missing fields from the previous tick),
  `networth` (gold + item costs), `derive` (LH/min, deaths + gold lost, first purchases, buyback state, per-minute curves, match aggregates), `moments` (moments.md), `bench` (medians, p25/p75, item medians), `sim` (seeded generator), `constants` (embedded table).
- Item cost table: `scripts/gen-constants.mjs` reads a pinned `dotaconstants` version and writes `crates/engine/data/constants.json` (heroes: id, npc name, display name; items: name, display name, cost, consumable, neutral). Committed; embedded with `include_str!`. Unknown names: cost 0, display name derived from the id string, counted in logs.
- `crates/api`: Axum routes, sqlx (Postgres, compile-time checked queries), auth, ingest worker, SSE broadcast, simulator task, timeout sweeper. Holds no domain math: it loads rows, calls engine, stores results. The frontend computes nothing but formatting.

## 2. Auth
- `users` row with argon2id hash (m=19456 KiB, t=2, p=1). Unknown email still runs one verify against a dummy hash (no timing oracle). Demo user seeded only when `FOGLINE_DEMO=1`; `/api/health.demo` reflects it.
- Sessions server-side: 32 random bytes, base64url in cookie `fogline_session` (HttpOnly, SameSite=Lax, Path=/, 30-day sliding; `Secure` when `FOGLINE_SECURE_COOKIE=1`). DB stores only sha256(token). Logout deletes the row.
- Login throttle: in memory, 5 failures per 30 s per client IP, 429 + Retry-After.
- CSRF: SameSite=Lax, plus every mutating cookie route requires `Content-Type: application/json` and, if `Origin` is present, that it matches `Host` (else 403). No CORS layer: the API serves the built SPA; Vite proxies `/api` in dev.
- GSI token is separate from the session. Token = base64url(HMAC-SHA256(server_secret, nonce))[..32]. `server_secret` is 32 bytes in `$FOGLINE_DATA_DIR/secret.key` (created 0600 on first boot) or `FOGLINE_SECRET`. DB keeps `nonce` + sha256(token); the cfg endpoint re-derives the plaintext, so a DB dump alone gives no working token. `/api/gsi` hashes `auth.token` and compares with `subtle::ConstantTimeEq`. Plain sha256 is enough for a 192-bit random secret checked twice a second. Rotate = new nonce; the old token fails immediately.

## 3. Ingest and match lifecycle
- `POST /api/gsi`: 512 KiB limit, parse to `serde_json::Value`, check token, push `(bytes, Source, received_at)` into a bounded mpsc (1,024), return 200 with an empty body. Queue full: drop and count (the next packet carries full state). One ingest worker processes packets in order, so there are no races between packets.
- Every valid-token packet updates in-memory connection state. Packets without `map`/`player`/`hero`, or in states other than `PRE_GAME`, `GAME_IN_PROGRESS`, `POST_GAME`, change nothing else (menus, hero select, spectating).
- Match key: `map.matchid`; if it's "0" or missing, the current live key is reused, else `local-<uuid>`. Simulator keys are `sim-<seed>-<start ms>`.
- Start: first PRE_GAME/IN_PROGRESS packet with a hero: `INSERT ... ON CONFLICT (dota_match_id) DO NOTHING`. Existing row `complete`: packet ignored (late duplicates). Existing `incomplete` with `ended_reason=timeout`: reopened as `live`, derived rows deleted (game crashed and you reconnected). Another match live: it's finalized first as `superseded`.
- Ticks: the worker buffers the current game second; when `clock_time` advances it upserts the previous second (`ON CONFLICT (match_id, t) DO UPDATE`, last packet in the second wins). Duplicate or replayed packets rewrite the same row, so ingest is idempotent. Inventory/ability rows are written only on change (same PK upsert).
- End: `game_state = POST_GAME` (or `win_team` set). One transaction: flush, compute aggregates, curves, deaths, items and moments (current thresholds, benchmarks excluding this match), set `result` from `win_team` vs `team`, `status=complete`. Finalization deletes and reinserts derived rows by `match_id`, so a re-run is safe. Then prune `gsi_raw` beyond the newest 5 matches.
- Crash/timeout: a sweeper every 30 s finalizes the live match when `last_packet_at` is older than `FOGLINE_MATCH_TIMEOUT_S` (300; GSI heartbeats every 30 s even when paused) as `incomplete`, result `unknown`. Matches with under 120 s of in-game ticks are deleted instead. On server restart the live row is resumed: the worker rebuilds its in-memory state from that match's ticks (at most 3,300 rows), and the sweeper covers the case where no packet ever comes back.

## 4. Live updates: SSE
`GET /api/live` returns the in-memory `LiveState`; `GET /api/live/stream` is `axum::response::sse::Sse` over a `tokio::sync::broadcast` (capacity 1,024) of tick/item/moment/match/connection events, keep-alive 15 s. A lagged receiver gets `resync` and refetches. Why SSE and not polling: the data is one-way, 1 to 20 events a second (simulator 20x), and moment alerts should land within a second. Polling would mean refetching the whole state or adding a cursor protocol, and it would still lag by the poll interval. Axum has SSE built in, `EventSource` reconnects by itself and sends the cookie same-origin. No replay on reconnect: refetching `/api/live` is simpler than event ids. Screens other than Live poll `/api/setup/connection` (2 s on Setup, 5 s for the nav dot).

## 5. Tick storage
Normalized rows, one per match-second, 30 narrow integer/bool columns ordered for no padding: measured 126 B/row + 37 B PK, about 400 MB at 2.5M rows. Only the PK `(match_id, t)`; snapshot is a backward PK scan with `LIMIT 1`, series is a PK range scan. Inventory is a change log (`inventory_states`, about 150 rows/match, item names as text so new-patch items survive), not a per-tick array (would add about 150 MB at 10x). Raw GSI JSON is kept only as one payload per second for the newest 5 matches, lz4-compressed, for re-normalizing after a parser bug; all raw for 1,000 matches would be tens of GB. Derived values (LH@10, GPM, nw@20, deaths by phase, gold lost, moments count) live on `matches`; per-minute curves in `match_curves`; first purchases in `match_items`; deaths in `match_deaths`. List, Trends and benchmarks never read `ticks`. The series endpoint computes LH/min from ticks on read (one range scan, engine, about 1 ms).

## 6. Numbers
Gold, net worth, costs: i32 (DB integer). Game times: i32 seconds of `map.clock_time` (0 at the horn, negative before). Counts: i16 in DB (smallint), i32 in Rust and JSON. Rates (LH/min): f32 in engine, serialized rounded to 1 decimal. Medians: f64 in engine, mean of the middle two for even n; gold/time medians rounded to integers, LH medians to 1 decimal. p25/p75 use nearest rank. Match ids i64 (JSON number, below 2^53). `dota_match_id` and `steam_id` are strings (u64 can exceed 2^53). Seeds u64, limited to 2^53-1 at the API. Wall clock: `timestamptz`, RFC 3339 UTC in JSON. Benchmarks are computed per request in `engine::bench` from stored aggregates (at most 1,000 rows); moments are frozen at finalization with `thresholds_used`.

## 7. Simulator on the same path
`engine::sim::Simulator::new(seed, hero, profile)` (ChaCha20Rng) yields `(clock_time, payload)` pairs, two per game second, GSI-shaped JSON including `previously`/`added` noise, from hero select through POST_GAME, 28-55 min. The API's simulator task sleeps `0.5 s / speed` between packets, puts the real GSI token in `auth.token` and calls `ingest::accept(bytes, Source::Simulator, now)`, the exact function `POST /api/gsi` calls after reading the body (token check, parse, queue, worker). Stop cancels the task and finalizes right away as `timeout`. Start is refused (409) while a real game sent packets in the last 120 s. Seed data (`fogline seed`, or first boot with `FOGLINE_DEMO=1` and an empty DB): 30 fixed seeds, 6 heroes, oldest first, synthetic `received_at` spread over the last 6 weeks, fed through `ingest::process` without the queue or sleeps; moment detection runs once at finalization. A per-index `profile` gives the Shadow Fiend LH@10 improvement arc and one bad game. Same seeds give the same rows on every run (dates are relative to today).

## 8. Binding and config
`FOGLINE_BIND=127.0.0.1`, `FOGLINE_PORT=7340` by default. Binding elsewhere (LAN) logs a warning at startup; auth is real so that's safe enough, and `FOGLINE_PUBLIC_HOST` sets the host written into the cfg `uri`. Other env: `DATABASE_URL`, `FOGLINE_DATA_DIR`, `FOGLINE_MATCH_TIMEOUT_S`, `FOGLINE_RAW_KEEP_MATCHES` (5), `FOGLINE_DEMO`. No outbound network at runtime. `tower-http` compression on JSON.

## 9. Top 3 risks at 10x
1. Something starts reading `ticks` for aggregate screens. 2.5M rows is fine for PK lookups and terrible for a per-request scan. Mitigation: aggregates, curves and item timings are written at match end; List/Trends/benchmarks handlers only touch `matches`, `match_curves`, `match_items` (an integration test with 1,000 seeded matches asserts each stays under 100 ms). Deleting a match is a 3,300-row cascade.
2. Ingest worker stalls during a live game (laptop sleep, slow disk, autovacuum on `ticks`, finalization of the previous match). Mitigation: bounded queue with drop-and-count, one upsert per game second (not per packet), forward-fill with `gaps` reported in the series, dropped count visible in Setup. Live moment detection re-runs over the in-memory series each second (O(n) per second, about 11M steps per full game; under 1 ms per run even at 20x); seeding skips it.
3. Payload size on review and Live at long games and many games: per-second series is about 3,300 x 5 numbers (about 90 KB, about 20 KB gzipped); benchmark band loads up to 1,000 curve rows per hero (about 240 KB from DB, about 10 ms). Mitigation: `res=minute` exists; the frontend decimates lines to plot width (min/max per pixel); band computed once per review/live start, not per tick. Watch item: stale `dotaconstants` after a patch undercounts net worth (unknown items cost 0); regenerate the table, and the newest 5 matches can be re-normalized from raw.

## 10. Flow to endpoint (gate: every screen has endpoints, every endpoint has a screen)
| Screen | Flow | Endpoints |
|---|---|---|
| Sign-in | demo hint, "can't reach server" | GET /api/health |
| Sign-in | submit, redirect to Live if a match is live | POST /api/auth/login (`live_match_id`) |
| App frame | session check on load; "Sign out" in rail footer | GET /api/auth/me; POST /api/auth/logout |
| App frame | Live nav dot | GET /api/live/stream (on Live), GET /api/setup/connection (elsewhere) |
| Live | initial state, tiles, curves vs benchmark, items, moments, ended banner | GET /api/live |
| Live | updates, connection chip, alerts | GET /api/live/stream |
| Live | empty state "Run simulated match" | POST /api/simulator/start |
| Matches | table, filters, sort, count | GET /api/matches |
| Matches / Trends | hero select | GET /api/heroes |
| Matches | delete confirm | DELETE /api/matches/{id} |
| Match review | title, stat tiles with medians/band | GET /api/matches/{id} |
| Match review | lanes, benchmark band, deaths, items | GET /api/matches/{id}/series |
| Match review | scrubber snapshot panel | GET /api/matches/{id}/snapshot?t= |
| Match review | moments list + moments lane + samples | GET /api/matches/{id}/moments |
| Trends | LH@10/GPM/deaths charts, item timings | GET /api/trends |
| Trends | "Your benchmarks" table | GET /api/benchmarks |
| Setup 1 | cfg copy/download, paths, launch option; rotate | GET /api/setup/gsi-config; POST /api/setup/gsi-token/rotate |
| Setup 2 | connection status, last packet | GET /api/setup/connection |
| Setup 3 | simulator status, start/stop, speed | GET /api/simulator; POST /api/simulator/start, /stop; PATCH /api/simulator |
| Setup 4 | thresholds form, save, reset to defaults | GET /api/setup/thresholds; PUT /api/setup/thresholds |
| (data source) | Dota client and simulator feed Live, Setup 2, Matches | POST /api/gsi |

All 25 operations appear above; all six screens plus the frame have endpoints. Gate passes.
