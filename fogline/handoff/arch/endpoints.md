# Fogline endpoints (read this first)

Full detail in `openapi.yaml`. 25 operations. Base `http://127.0.0.1:7340`. Cookie `fogline_session` on everything except the three marked public. Errors are `application/problem+json` (`type`, `title`, `status`, `detail?`, `errors[{field,message}]?`). Times are integer game seconds (`map.clock_time`); gold is integer; LH/min is 1-decimal.

| Method | Path | Purpose | Key fields |
|---|---|---|---|
| GET | /api/health | Public. Liveness + demo flag for sign-in | `status`, `db` ok/down (503 when down), `demo` |
| POST | /api/auth/login | Public. Sign in, sets HttpOnly cookie | in `email`,`password`; out `user`, `live_match_id`; 401, 429 + `Retry-After` |
| POST | /api/auth/logout | Delete session, clear cookie | 204 always |
| GET | /api/auth/me | Session check + redirect target | `user`, `live_match_id` (null = go to Matches) |
| POST | /api/gsi | Public, token in body `auth.token`. Dota GSI receiver | lenient JSON, unknown/missing fields OK; 200 empty body right after enqueue; 401 bad token; 413 > 512 KiB |
| GET | /api/live | Full live state from memory | `status` idle/live/ended, `connection`, `match`, `latest` (Snapshot), `series` {net_worth[], lh_per_min[]}, `items[]`, `moments[]`, `benchmark` band, `ended` |
| GET | /api/live/stream | SSE for Live + nav dot | events `tick`, `item`, `moment`, `match`, `connection` (2 s), `resync` (refetch /api/live) |
| GET | /api/matches | Match list | query `hero_id`, `result` win/loss, `sort` date/hero/result/duration/kda/lh10/moments, `order`, `limit`≤500, `offset`; out `total`, `items[]` (hero, result, duration_s, K/D/A, lh10, moments_count) |
| GET | /api/matches/{id} | Review header + stat tiles | aggregates (lh10, gpm, nw_at_20, gold_lost_deaths, buybacks...) + `benchmark` medians/band for tiles |
| DELETE | /api/matches/{id} | Delete match and everything under it | 204; 409 if live |
| GET | /api/matches/{id}/series | Timeline lanes | `res` second/minute; columnar `net_worth[]`, `lh_per_min[]`, `last_hits[]`, `gold[]`, `level[]` from `start_t` by `step_s`; `gaps[]`, `deaths[]`, `items[]`, `benchmark.band` per minute |
| GET | /api/matches/{id}/snapshot?t= | Scrubber state at one second | K/D/A, LH/DN, gold rel/unrel, net_worth, gpm/xpm, level, `buyback`, `inventory` {slots[6], backpack[3], teleport, neutral}; `exact` false = nearest earlier tick |
| GET | /api/matches/{id}/moments | Moments list + lane | `kind`, `severity` warn/bad/info, `title`, `rule`, `start_t`/`end_t`, `actual`/`threshold` {value,unit}, `evidence`, `samples[]` per 30 s |
| GET | /api/heroes | Hero select options | heroes you've recorded with `games` |
| GET | /api/trends | Trends charts + item timings | query `hero_id?`, `last` 10/20/30; `points[]` (lh10, gpm, deaths), `medians`, `items[]` top 6 (median_t, last5, trend_s), `games`, `enough` |
| GET | /api/benchmarks | "Your benchmarks" table | `overall` + `heroes[]`: games, enough, lh10/gpm/deaths medians, `deaths_by_phase` |
| GET | /api/setup/gsi-config | Config to copy/download | `cfg_text`, `token`, `uri`, `port`, `filename`, `launch_option`, `paths[]` per OS |
| POST | /api/setup/gsi-token/rotate | New token, old one dies now | returns GsiConfig |
| GET | /api/setup/connection | Connection chip, nav dot (poll) | `state` receiving/stale/not_connected, `last_packet_age_ms`, `source` game/simulator, `packets_dropped` |
| GET | /api/setup/thresholds | Threshold form | `values`, `defaults`, `limits` {min,max} per field |
| PUT | /api/setup/thresholds | Save thresholds (Reset = PUT defaults) | all 10 fields required; 422 `errors[]` per field |
| GET | /api/simulator | Simulator status line | `running`, `speed`, `seed`, `hero_id`, `match_id`, `t`, `duration_s` |
| PATCH | /api/simulator | Change speed while running | `speed` 1/2/5/10/20; 409 if not running |
| POST | /api/simulator/start | Start simulated match (Setup, Live empty state) | `speed`, `seed?`, `hero_id?`; 409 if running or a real game is live |
| POST | /api/simulator/stop | Stop; partial match finalized as timeout | idempotent |

Notes for implementers:
- Mutating routes reject a foreign `Origin` or a non-JSON `Content-Type` with 403 (CSRF guard). `/api/gsi` is exempt (no cookie involved).
- The frontend never computes net worth, moments, medians or LH/min. It formats numbers and composes the one-line moment text from `kind` + `actual` + `threshold` + `evidence`.
- Snapshot requests are debounced 150 ms and aborted when stale; the server cost is two primary-key lookups.
