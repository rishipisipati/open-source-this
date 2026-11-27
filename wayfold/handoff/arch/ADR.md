# ADR-001 Wayfold architecture (accepted, frozen)
Contract: `openapi.yaml` (21 operations incl. 3 template auth), `endpoints.md`, `schema.sql`.

## Boundaries
- **All domain logic in Rust `api/src/domain/`, pure** (no I/O, no clock, no async): `travel.rs` (leg model), `score.rs`
  (rank + satisfaction), `evaluate.rs` (timeline + conflicts), `solve.rs` (Fold). Handlers in `src/http/` load rows via
  `src/store/`, call domain functions, map to DTOs. Domain is unit-tested without a DB.
- **Frontend never re-implements scoring, timing or conflicts.** It calls `POST /trips/{id}/evaluate` debounced 150 ms after
  every draft edit (abort the in-flight request on a newer edit) and `POST /trips/{id}/solve` on Fold. It only formats.
- Auth, sessions, CSRF (Origin check), login rate limiting, problem+json errors: the template's, unchanged (TEMPLATE.md).
  Trips are scoped to `owner_id` (other user's trip -> 404); places are one shared catalog. One process, one Postgres,
  no queue/cache/extra service: at ~500 users / ~100k rows nothing needs them.

## State ownership
- Server owns places, trips, members and the **saved** plan (`trip_stops` + `trips.plan_version`).
- Browser owns the **draft layout** (one store per trip, shared by Planner and Discover; holds `baseVersion`, `layout`,
  `dirty`, last good evaluation). Discover "Add to day N" edits this draft. Nothing persists until `PUT /plan`.
- `PUT /plan` is atomic and optimistic: one tx `UPDATE trips SET plan_version = plan_version+1 ... WHERE id=$1 AND
  plan_version=$2`; 0 rows -> 409 StalePlan; else delete + UNNEST-insert stops, store `conflict_count`. Lowering trip
  `days` and deleting a place used in a plan also bump `plan_version` (an open draft then gets 409 -> Reload).
- `trips.conflict_count` is recomputed on plan save, trip PATCH and member writes; place edits leave it stale (risk 3).
## Numeric representation
Integers on the wire and in the DB for everything a user reads: cents (per traveler), rating tenths (0-50), metres,
minutes. Times are **minutes from local midnight** (`ClockMin` 0-1439 inputs; `DayMin` 0-2879 computed, >= 1440 = after
midnight); no time zones (one city). lat/lon are f64 and used only inside haversine. Map geometry and every place's
`x_m`/`y_m` are integer metres in a local equirectangular projection (origin = NW corner, x east, y south = SVG order;
`x = (lon-lon0)*m_per_deg_lon`, `y = (lat0-lat)*m_per_deg_lat`, parameters in `GET /map`). Rounding: legs ceil to minutes,
distances round to metres, scores round half-up to integers.
## Travel-time model (`travel.rs`)
`route_m = round(haversine(a,b) * 1.3)` (street detour factor). **walk**: `minutes = ceil(route_m / 80)` (4.8 km/h),
`walk_m = route_m`. **transit**: legs with `route_m <= 1000` are walked as above; otherwise
`minutes = 8 + ceil(route_m / 333)` (20 km/h plus a fixed 8 min transfer/wait overhead), `walk_m = 400` (access walk).
Day = stay -> stops -> stay (no stay: first stop to last stop, plus a `no_stay` info).
## Evaluation (`evaluate.rs`)
`depart = max(member earliest_start)` (540 with no members); if the first stop is pinned, `depart = pinned - leg1`. For each
stop: `arrive = previous leave + leg`; `start = max(arrive, pinned, open of the first range on that weekday where
max(arrive,open)+duration <= close)`; `leave = start + duration`; `wait = start - arrive`. Spend = sum typical_cost_cents.

| code | severity | rule (title example) |
|---|---|---|
| closed | error | no opening range that weekday fits [start, start+duration] ("Closed on arrival") |
| over_budget | warn | day spend > daily_budget_cents ("Over budget by $18") |
| too_much_walking | warn | per member: day walk_m > max_walk_m ("Too much walking (6.4 km, limit 5)") |
| early_start | warn | per member: depart < earliest_start ("Starts before Joss's earliest start (08:30)") |
| pace_exceeded | warn | day stops > pace max: relaxed 3, balanced 4, packed 6 ("Pace exceeded (7 stops, 6 max)") |
| pinned_late | warn | arrive > pinned start ("Arrives 12 min after the pinned 10:00") |
| late_finish | info | return (or last leave) > 23:00 (1380) |
| no_stay | info | trip has no stay; first/last legs omitted (sort: severity, day, position; deterministic) |

## Scoring (`score.rs`)
Interest match `im(m,p) = max over p.tags of weight(m,tag) / 3` (0..1; no tags -> 0).
**Rank score** (0-100) = weighted sum of term values (0-100), weights sum to 100:
interest 60 = `100*(0.5*min_m im + 0.5*mean_m im)` (fairness built in; no members/all-zero -> 0, `party_has_interests=false`);
budget 15 = 100 if cost <= share else `max(0, 100*(1-(cost-share)/share))`, `share = daily_budget/pace_max`;
distance 15 = `max(0, 100*(1 - straight_m/6000))` from stay (no stay -> 50); rating 10 = `rating_tenths*2`.
`score = round(sum value*weight/100)`; per-term `points` apportioned by largest remainder so they sum to `score`.
Sort: match = score desc, id asc; distance asc; rating desc.
**Satisfaction** of member m (0-100) = `round(100*clamp(mean_stops(im)*fill - 0.10*own_rule_conflicts - 0.05*closed, 0, 1))`
with `fill = min(1, stops/(days*pace_max))`; own_rule_conflicts = that member's too_much_walking + early_start.
## Solver (`solve.rs`, Fold)
1. Candidates: non-stay places open on >= 1 trip weekday, top K = 60 by rank score (ties by id; `seed` only permutes ties).
   Precompute a (K+1)^2 leg matrix for the trip mode.
2. **Greedy insertion**: repeatedly try every unused candidate in every (day, position); evaluate only the touched day; reject
   hard violations (closed, over_budget, too_much_walking, early_start, pace); take the insertion maximising the objective
   `(min_m satisfaction, sum_m satisfaction, -travel_min, -place_id)` lexicographically (**max-min fairness, then total**).
   Stop when no feasible insertion improves it.
3. **Local search**, first improvement in fixed order: relocate (stop to another day/position), swap two stops, replace a
   stop with an unused candidate, 2-opt within a day. Accept only feasible, strictly better moves. **Cap: 20,000 move
   evaluations** (iteration cap, never a wall clock, so results are reproducible).
4. **Relaxation ladder** if any day ends empty: daily_budget -> walking_limit -> earliest_start -> pace, each turned from hard
   into a reported conflict, rerun; `relaxed[]` lists what was relaxed. Still a day empty -> 422 Unsolvable.
Target < 300 ms (release, 1 core) for 7 days x 6 stops over 150 places (~0.9 M day-evals), asserted by a domain test; runs in
`spawn_blocking` behind a semaphore (= CPU count). Deterministic: Vec/BTreeMap only, no RNG except the seeded tie order.

## Flow -> endpoint table (freeze gate)
| Screen | Flow | Endpoints |
|---|---|---|
| Sign-in / shell | boot, sign in, sign out | GET /auth/me, POST /auth/login, POST /auth/logout |
| Trips | list cards; create (modal); delete (menu) | GET /trips; POST /trips; DELETE /trips/{id} |
| Planner | load trip, map, saved plan | GET /trips/{id}, GET /map, GET /trips/{id}/plan |
| Planner | drag/keyboard edit -> live check | POST /trips/{id}/evaluate |
| Planner | Fold (F) | POST /trips/{id}/solve (then evaluate on later edits) |
| Planner | Save (Ctrl+S); 409 -> Reload | PUT /trips/{id}/plan; GET /trips/{id}/plan |
| Discover | ranked list, filters, breakdown popover | GET /trips/{id}/rank, GET /trips/{id} (days), GET /map (districts) |
| Discover | Add to day N (draft) + mini-summary | POST /trips/{id}/evaluate (GET /plan if no draft yet) |
| Party | load; settings save | GET /trips/{id}; PATCH /trips/{id}; GET /places?kind=stay |
| Party | add / edit / InterestGrid cell / remove member | POST, PATCH, DELETE /trips/{id}/members[/{memberId}] |
| Places | table, filters | GET /places, GET /map (districts) |
| Places | create / edit / delete in drawer | POST /places, PATCH /places/{id}, DELETE /places/{id} |
**Gate check: PASS.** Every screen has endpoints and all 21 operations appear above (no orphan). `GET /places/{id}` was
dropped on purpose: the list returns full places incl. hours, so the drawer needs no extra read.

## Top 3 risks at 10x (~5,000 users, ~1 M rows)
1. **Fold CPU on 2 vCPUs.** Concurrent solves queue behind the semaphore; p95 latency grows linearly. Mitigation: iteration
   cap, K = 60 candidate cap, semaphore + 503 after a 2 s wait; measure before adding anything.
2. **Evaluate request rate.** Every drag = one request loading trip, members, interests and stop places (4 indexed queries,
   ~84 rows). Mitigation: client debounce + abort, set-based loads by id list, no N+1; still far below Postgres limits.
3. **Catalog growth and staleness.** `/rank` scores the whole catalog in memory (fine to ~10k places); beyond that,
   prefilter in SQL (kind/district/tag indexes exist). `conflict_count` on cards can be stale after place edits; it is
   labelled as last-saved state and recomputed on the next plan/trip write.
