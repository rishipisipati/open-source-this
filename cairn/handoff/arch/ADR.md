# ADR-001: Cairn architecture (frozen contract v1)

Status: accepted (ARCH), 2026-11-16. Scale target: one district, a few thousand students, ~1M responses a year. "10x" means ~40k students and 10M responses a year. That is still one Postgres and one API process, with no queues, caches or extra services.

## 1. Boundaries
- **api/** is a single Rust binary (Axum + Tokio + sqlx/PG16). It owns ALL domain logic in pure modules with no I/O, so they unit-test without a DB: `cat` (EAP, selection, stop rules), `scale` (CS), `norms`, `tiers`, `rule` (aim, trend, decision), `sim`, `items` (templates and generation). Handlers are thin: auth → load → pure fn → persist.
- **web/** (Svelte 5, TS strict) renders and calls the API through `openapi-fetch` types generated from `openapi.yaml`. It never computes θ, CS, percentiles, tiers, slopes or verdicts. Client-side work is limited to filtering and searching returned rows, formatting, and rendering `visual` specs as SVG.
- The contract is `openapi.yaml`. The utoipa-generated document must match it (paths, methods, schemas). `GET /healthz` is ops-only and not in the contract.

## 2. Auth and CSRF
- `users` (citext email, argon2id PHC hash: m=19456 KiB, t=2, p=1, verified in `spawn_blocking` behind a 2-permit semaphore on 2 CPUs). An unknown email still verifies a dummy hash, so timing does not reveal which accounts exist.
- Server-side `auth_sessions`: the cookie `cairn_session` holds 32 random bytes (base64url), and the DB stores only SHA-256(token). Flags: `HttpOnly; SameSite=Lax; Path=/; Secure` (Secure is off only with `CAIRN_INSECURE_COOKIES=1` for local http). Login always issues a new token (no fixation).
- Sliding expiry: 12 h idle and 7 d absolute. When fewer than 11 h remain (so at most one write per hour), the server extends `expires_at` and re-issues `Set-Cookie` with a fresh Max-Age. Logout deletes the row and sends Max-Age=0. A Tokio interval purges expired rows hourly.
- CSRF: unsafe methods need `Origin` (or, without it, the `Referer` origin) to equal `CAIRN_PUBLIC_ORIGIN`, else 403 `bad-origin`. Bodies must be `application/json`, which blocks HTML form posts. SameSite=Lax is the first layer.
- Login rate limit: in-process, 10 failures per 15 min per (IP, email) returns 429 with Retry-After. A single process makes this sufficient.
- Authorization: an admin sees everything. A teacher sees classes where `teacher_id = me` and their students; other records return 404. Writes to settings and item generation are admin-only (403).

## 3. State ownership and concurrency
- **The `responses` rows are the single source of truth for a session's θ/SE.** On every submit the engine recomputes EAP from all rows (≤30 items × 61 nodes, about 2k flops). `theta_after`/`se_after` are an immutable audit and must equal that recomputation. `test_sessions` holds no running θ. It holds the engine snapshot (prior, limits, seeds), the pending item (`next_seq`, `current_item_id`, `current_selection`) and a write-once result (`theta, se, cs, cs_se, stop_reason`) copied from the last response in the completing transaction.
- **Submit:** one transaction runs `SELECT … FOR UPDATE` on the session, then these checks:
  1. If the session is not in progress, return 409 `session-not-active`.
  2. If `answer_mode = simulated`, return 409 `mode-conflict`.
  3. If `seq == next_seq AND item_id == current_item_id`, accept the answer.
  4. Otherwise, if `seq < next_seq` and the stored row has the same item and choice, return 200 with the current state and write nothing (idempotent replay).
  5. Otherwise return 409 `stale-submission`.

  After an accepted answer: insert the response, recompute θ/SE, evaluate the stop rules, then either select the next item or complete the session, and commit. `PRIMARY KEY (session_id, seq)` and `UNIQUE (session_id, item_id)` are backstops. A double-submit therefore can never skip an item.
- `answer_mode` is fixed by the first answer (live or simulated) and never mixed. Create is idempotent: the partial unique index (one in-progress session per student and kind) turns a double-clicked Start into a resume (200). `restart: true` abandons the session first. Sessions idle for more than 24 h are abandoned on the next create.
- Settings PUT is a single transaction with optimistic `version` (409 `stale-settings`). Window overlap is enforced by a deferred EXCLUDE constraint.

## 4. CAT engine (precise)
- Model: P(θ,b) = 1/(1+e^-(θ−b)). Information I = P(1−P).
- Grade means μ_g (θ, CS) are code constants, documented and recalibrated later. A screening uses the prior N(μ_g, 1).

  | Grade | K | 1 | 2 | 3 | 4 | 5 | 6 |
  |---|---|---|---|---|---|---|---|
  | μ_g (θ) | −1.60 | −1.00 | −0.50 | 0.00 | 0.45 | 0.85 | 1.20 |
  | CS | 340 | 400 | 450 | 500 | 545 | 585 | 620 |

  A **probe** uses the prior N(θ of the latest counted screening, 1) (`prior_source = last_screening`), falling back to μ_g. This is a deliberate deviation from the brief. With 6–12 items, EAP shrinks about 30% toward the prior mean, so a grade-mean prior would lift an Intensive student's probes by about 40 CS above their screening level and falsely fire "raise goal".
- Start θ: the latest counted test θ from the last 365 days, else the prior mean. Before the first answer, θ̂ = start θ and SE = prior SD.
- EAP uses 61 nodes θ_k = −4 + 8k/60. The log posterior is log φ((θ_k−μ)/σ) + Σ[u·ln P + (1−u)·ln(1−P)], computed in log space, then the max is subtracted and the result exponentiated to weights w_k. θ̂ = Σθ_k·w_k/Σw_k and SE = √(Σ(θ_k−θ̂)²·w_k/Σw_k).
- Eligible items: `active`, grade band intersecting [g−2, g+1], not already in this session, and not seen by this student in the last 90 days (probes are weekly). If a domain has fewer than 5 items left, the 90-day rule is relaxed for that domain.
- Selection:
  1. Domain round-robin: the fixed order is number_sense → operations → fractions → measurement → ratio. The target is the next domain after the previous item's domain that still has eligible items; seq 1 starts at the first such domain.
  2. Rank the target domain's eligible items by I(θ̂) descending (ties: smaller |b−θ̂|, then `code`).
  3. Randomesque: draw r uniformly from the top k = min(5, pool) and set `pick_rank = r+1`.
  4. Store `{rule, pick_rank, top_k, pool_size, target_domain, previous_domain, theta_before, se_before, info}`. The API renders the reason sentence from it: "Max information near θ̂ 0.28 (top 5 pool, picked #2); balances Fractions after Number sense."
- Stop rules, checked after each answer with n answered:
  1. n ≥ min and SE < se_target (screening 0.38, probe 0.50; changes.md) → `se_target`.
  2. Otherwise n ≥ max → `max_items`.
  3. Otherwise no eligible item → `pool_exhausted`.

  Limits: screening has min 10 and max 30; a probe has min 6 and max 12.
- CS = clamp(round(500 + 100·θ̂), 100, 900) and cs_se = round(100·SE), with round half away from zero (`f64::round`). Both are computed once by the engine and stored.
- RNG: `rand_chacha::ChaCha8Rng::seed_from_u64(splitmix64(seed ⊕ (seq << 8) ⊕ stream))`, with stream 1 for selection and 2 for the simulator. Seeds are per-seq, so step-by-step and run-to-end give identical traces.

## 5. Local norms and tiers (on read)
- **Counted** means a session that is completed, `answer_mode = live` and `kind = screening`. The norm group is the latest counted screening per student for (window, grade at test time; the grade is snapshotted on the session).
- PR = clamp(round(100·(B + 0.5·E)/N), 1, 99), where B = scores below, E = scores equal (self included) and N = the group size. A simulated result is ranked against the live group: B, E+1 and N+1 count the result itself.
- SQL computes it on demand with window functions: `rank() OVER (PARTITION BY grade ORDER BY cs) − 1` gives B, `count(*) OVER (PARTITION BY grade, cs)` gives E and `count(*) OVER (PARTITION BY grade)` gives N, over `DISTINCT ON (student_id) … ORDER BY completed_at DESC`. The covering partial index `test_sessions_norms_idx` makes this an index-only scan, verified with EXPLAIN on PG16. At 10x a group is about 6k rows, which takes milliseconds, so nothing is stored.
- Tier from the cuts for (grade, season): PR ≥ on_track_min → On Track, PR ≥ watch_min → Watch, PR ≥ support_min → Support, otherwise Intensive. Cuts are strictly decreasing (DB CHECK). Tiers are computed on read, so saving cuts re-tiers existing results, and the preview counts exactly those moves across counted results for the current year.
- Probes are not normed (their percentile and tier are null).

## 6. Decision rule (params k=4, m=6, tol=0.5 CS/week, editable)
- Points are counted probes with `completed_on ≥ goal.baseline_date`, in date order. Weeks are days/7. Aim(d) = baseline_cs + aim_slope·weeks(d − baseline_date), where aim_slope = (target − baseline)/weeks(end − baseline), shown to 1 dp. A point's position is `on` if |cs − aim| < 0.5, otherwise `above` or `below`.
- The rules are checked in order and the first that matches fires:
  1. No active goal → `no_goal`.
  2. n < k → `too_few_points` (insufficient_data).
  3. The last k points are all below the aim → `consecutive_below` (intensify).
  4. The last k points are all above the aim → `consecutive_above` (raise_goal).
  5. n < m → `too_few_points`.
  6. OLS slope of cs on weeks over all points: below aim_slope − tol → `trend_below_aim` (intensify); above aim_slope + tol → `trend_above_aim` (raise_goal); otherwise `trend_on_aim` (keep_going).
- The response always names the rule and gives an explanation sentence, e.g. "Rule fired: last 4 points all below the aim line." A trend is returned once n ≥ 2, with `provisional = n < m`.

## 7. Simulator
- True θ* comes from the request; the server answers. The draw u comes from the stream-2 RNG, and the answer is correct iff u < P(θ*, b). A correct answer chooses `answer_index`; an incorrect one picks uniformly among the other 3 choices (second draw). `sim_seed` defaults to `selection_seed`, and the same (bank, seeds, θ*) always reproduces the same trace.
- The `cairn seed --seed 42` command uses the same `sim` module, so the demo data are reproducible. Seed sessions are written as `live` because they stand in for real students. Sessions simulated from the UI are `simulated`: they are listed with `counted=false` and never enter norms, rosters, growth or decisions.

## 8. Answer-key isolation (child vs teacher)
The child uses the teacher's signed-in browser, because student accounts are out of scope, so isolation is by endpoint shape rather than by auth:
- `SessionState` (create, get and submit without `include`) never carries b, θ, SE, domain, `answer_index` or correctness.
- `/trace` and `include=trace` return only already-answered steps, so the key of the presented item never leaves the server.
- The child view never requests `include=trace`. The trace panel loads `/trace` when opened, then adds `include=trace` to each submit.
- Residual risk (accepted for K–6): a child with devtools could call `/items/{id}` with the teacher session. Next step: a kiosk token scoped to one session's GET and submit.

## 9. Top 3 risks at 10x
1. **Item stats aggregation.** At 10M responses, sorting the bank by `p_value`/`administered` aggregates every live response, which takes seconds. Per-page stats (50 ids) stay cheap through the covering partial index `responses_item_live_idx`. Trigger: `/items` p95 > 300 ms. Fix: a materialized view `item_stats` refreshed CONCURRENTLY by a nightly Tokio interval (no new service).
2. **Screening-week submit burst.** About 3k concurrent children answering every ~15 s gives about 200 submits/s. Each submit is a row lock, ≤30 response rows and a domain-indexed pool read, roughly 2–5 ms of DB time, within a 20-connection pool on 2 CPUs. Trigger: submit p95 > 150 ms. Fix: an in-process `ArcSwap` cache of the active bank, invalidated on generate.
3. **Tier-cut preview per keystroke.** It re-ranks all counted results for the year (about 120k at 10x), roughly 100 ms per call, with a 150 ms debounce plus abort. Trigger: p95 > 150 ms. Fix: snapshot PR per result at window close (a `norm_ranks` table), since closed windows no longer change.

## 10. Flow → endpoint (freeze gate)
| Screen action | Endpoint(s) |
|---|---|
| Sign-in: submit / app boot guard / sign out | #1 login / #3 me / #2 logout |
| Class overview: class select; load, window switch (`w`); tier filter `1-4`, search `/`, j/k | #4; #5 (`window_id`); client over #5 rows |
| Enter → student; row "Start test" | #6; #10 |
| Student: load (chart, decision card, history, cards) | #6 |
| "Start screening" `n` / "Start probe" `p` | #10 (kind) |
| goal Save; intervention start / stop | #7; #8 / #9 (each then refetches #6) |
| implied "+2.1 CS/week" while typing | client display: (target − goal_baseline.cs)/weeks; authoritative value from #7 |
| "Replay trace" | #13 |
| Test: "Start" / "Start simulated test" | #10 (200 = resume) |
| answer (1-4 + Enter) | #12 (`include=trace` when the panel is open) |
| reload, Retry `r`, resync after 409 | #11 |
| trace panel toggle `t` | #13 |
| Simulate Step `s` / Run `r` (1x/2x/5x = repeated step; Instant = run); Reset; Pause `p` | #14; #10 `restart:true`; client only |
| Finish → result page (CS, PR, tier, replay); "Back to student" | #13; #6 |
| Item bank: filters, sort, page | #15 |
| histogram (domain/grade change); preview drawer | #16; #17 |
| "Generate more" modal: list / Generate | #18 / #19, then #15 + #16 |
| Settings: load (all tabs, read-only flag); tier-cut live preview | #20; #22 |
| Save (`Ctrl+S`) / Discard / Restore defaults | #21 / client / client from #20 `defaults` |

Gate check: all 5 screens and sign-in map to endpoints, and every endpoint #1–#22 appears above. **Gate passed; the contract is frozen.**

## 11. Flags for design and lead (non-blocking)
- The Settings toast "Tiers update for new tests" is inaccurate, because tiers are computed on read (§5). Suggested copy: "Settings saved. Tiers are recalculated."
- "Generate more" is admin-only. Teachers should see the button disabled with the note "Only admins can generate items." (same pattern as Settings).
- The `progress` field in #5 is for the selected window. The "Screening open" header should use the window with `status=open`.
