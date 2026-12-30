# ADR-001 Placet architecture (FROZEN with openapi.yaml 0.2.0, 22 operations)

10x = ~500 users, ~100k cases, ~1M audit rows on one Postgres + one API process: no queues, caches or extra services.
Contract `openapi.yaml`; summary `endpoints.md`; migration `schema.sql` (copy to `api/migrations/0002_domain.sql`).

## 1. Boundaries
- **All domain logic in Rust `api/src/domain/`**, pure (no IO, no clock, no randomness): `engine` (evidence
  extraction, negation, criterion evaluation, group rollup, recommendation), `replay` (diff of recommendations
  for a set of cases under two trees), `sla` (due_at, state; `now` is a parameter), `decide` (role x status
  rules), `tree` (validation of a criteria tree -> 422 field paths like `tree.children[1].matcher.min`).
  `store/` does SQL only; `http/` maps DTOs, calls domain + store, writes audit rows in the same transaction.
- **Web only displays.** It renders evaluation, rollups, recommendation, replay, SLA state, `allowed_actions`,
  `editable`, `can_edit` exactly as returned. It may count down minutes to `due_at` (offset by `as_of`) and slice
  `text[start..end]` for highlighting. No TypeScript re-implementation of any rule.

## 2. Auth and roles
Starter auth unchanged (argon2id, server sessions, HttpOnly cookie, Origin CSRF, rate limit). Added `users.role`
(default nurse) and `User.role`; seed: demo admin = admin, one nurse, one physician. admin passes every check. Role
check = helper on `CurrentUser` -> `AppError::Forbidden` (403). Policy draft/replay/publish: physician|admin.
Decisions (domain::decide; 403 = role may never do it here, 409 `invalid-transition` = status forbids it):

| action | roles | allowed from | to | required |
|---|---|---|---|---|
| approve | nurse, physician, admin | open, waiting_on_info; with_physician (physician/admin only) | approved | - |
| route_to_physician | nurse, admin | open, waiting_on_info | with_physician (assignee cleared) | note |
| request_info | all | open; with_physician (physician/admin only) | waiting_on_info | note |
| deny | physician, admin | open, waiting_on_info, with_physician | denied | rationale + >=1 unmet key |

Nurses get 403 on any decision for a `with_physician` case. `unmet_criterion_keys` must be currently not_met or
not_found (else 422). The engine never denies (DB CHECK too). Decided cases are immutable (409 `case-decided`).

## 3. State ownership
- Postgres is the only source of truth. Policy trees are jsonb in `policy_versions` (exact `CriteriaGroup`
  JSON); a case pins `policy_version_id` (composite FK guarantees same policy).
- Evaluation is computed on read (GET case, evaluate preview) from current inputs. After every write
  (create, evidence, override, publish) the result is also written to `cases.recommendation` + counts in the
  same transaction (worklist and Insights read those). `initial_recommendation` is set once at creation.
- Reviewer inputs are per case per `criterion_key`: `case_evidence` rows (deleted on remove) and
  `case_overrides` (one per criterion, reason required). Keys are stable across versions; inputs whose key no
  longer exists are kept but ignored.
- `cases.version` is bumped by every saved change (including publish moves). Decisions must send the version
  they saw: stale -> 409 `stale-version` ("Someone else changed this case."). Evidence/override writes are
  last-write-wins per criterion (each is audited) and return the new version.
- Assignment: first write to an unassigned undecided case assigns the actor; route clears it. Approve/deny
  writes a `decision_criteria` snapshot (engine vs final status, overridden) for Insights.
- Publish (one transaction): check draft `revision`, old published -> superseded, draft -> published, every
  undecided case of the policy moves to the new version and is re-evaluated, one `policy_published` audit row.
  Decided cases keep their pinned version. Engine semantics changes ship with the same re-evaluation call.
- Audit: append-only (`audit_log` triggers reject UPDATE/DELETE/TRUNCATE), written in the same transaction as
  the change, `actor_role` snapshotted. Web holds only UI state (selection, debounced preview, form drafts).

## 4. Engine semantics (domain::engine)
- Sentences split on `. ! ?` + newline; case-insensitive word-boundary matching. Negation: cue (`no, not, denies,
  denied, without, negative for, absence of`) within 5 tokens before the phrase in the same sentence.
- phrase/present: non-negated mention -> met; only negated -> not_met (finding kind `negated`); none -> not_found.
  phrase/absent: inverse for the first two; none -> not_found.
- number: label then number (+ unit if set) in one sentence; latest mention wins (document_date desc, then
  last offset); comparator true -> met else not_met; none -> not_found.
- duration: largest "N weeks|months" in a sentence with the phrase, in days (week 7, month 30) vs min -> met /
  not_met; none -> not_found. recency: a date in the phrase's sentence (else the document_date), within N
  calendar months before `received_at` -> met, older -> not_met, none -> not_found. code: prefix on request codes
  -> met else not_met.
- Precedence per criterion: override > reviewer evidence (>=1 attachment => met, source reviewer) > engine.
  `engine_status` always shows the engine-only result.
- Groups: all_of met if all met, not_met if any not_met, else not_found. any_of met if any met, not_met if all
  not_met, else not_found. at_least(n) met if met >= n, not_met if met + not_found < n, else not_found.
- Recommendation from root: met -> ready_to_approve; not_met -> needs_physician_review; else missing_information.

## 5. Numeric representation
- Ids int64. Evidence offsets: **UTF-16 code units**, `[start,end)`, into document text; domain converts to UTF-8
  bytes per document; 422 if out of bounds, empty, > 2000 units or splitting a surrogate pair; server derives `quote`.
- Matcher thresholds: JSON number, <= 3 decimals, compared as i64 thousandths (no float equality). Durations in
  days. SLA windows exact: expedited 72 h, standard 168 h ("7 calendar days" in UTC, no DST shift).
- Metrics: integer minutes (`*_minutes`), integer basis points (`*_bp`, null when denominator < 5), integer
  counts. Percentiles nearest-rank (`percentile_disc`). Insights aggregation is SQL in `store/insights.rs`.

## 6. Determinism and pagination
- `engine::evaluate(tree, request_codes, received_at, docs, evidence, overrides) -> Evaluation` is pure; fixed
  output order (tree order; findings by document position then start; replay transitions by count desc, from,
  to); BTreeMap/Vec only. Golden-file tests per seed policy. Seed: `ChaCha8Rng::seed_from_u64(const)`, times
  relative to now. SLA state is the only clock-dependent value (`domain::sla`, `now` injected, echoed as `as_of`).
- Worklist: offset (`limit<=200`, `offset<=10000`) + `total` + tab counts; the undecided set is small (low
  thousands at 10x) and partial-indexed. Audit: keyset on `(at, id)` (largest table, "Load older" UI).

## 7. Top 3 risks at 10x
1. **Replay cost.** One replay may read ~2000 cases x 3 docs (~30 MB) and evaluate each. Mitigations: window =
   undecided + decided in 90 days, cap 2000 (`truncated`), run in `spawn_blocking`, web debounces ~500 ms and
   aborts stale requests. Budget p95 < 1.5 s; if missed, shrink the window, do not add a cache.
2. **Publish lock time.** Moving ~2k undecided cases in one transaction locks rows reviewers are editing.
   Lock with `FOR UPDATE ORDER BY id` (no deadlocks), evaluation is ms per case; stale review screens get a clean
   409 and reload. Log duration; > 5 s means batching by 500 inside the transaction.
3. **Denormalized recommendation drift.** Worklist/Insights read stored results; a missed write path or an
   engine change makes them disagree with the live case screen. One store function writes evaluation + counts
   for every mutation; an integration test asserts list == detail after each write type; engine changes
   re-evaluate undecided cases (the publish code path). (Audit growth: keyset + indexes; payload: hard caps.)

## 8. Flow -> endpoint (GATE)
| Screen | Flow (spec.md) | Endpoint(s) |
|---|---|---|
| Sign-in | sign in, errors 401/429/network; boot; sign out; user menu name+role | 1 login, 3 me, 2 logout |
| Worklist | tabs + counts, search, filters, sort, j/k/Enter open | 5 GET cases -> 7 |
| Worklist | New request: Policy select, Create request -> opens case | 14 policies, 6 POST cases |
| Case review | load header, SLA, documents, tree, findings, decided read-only | 7 GET case |
| Case review | select text -> assign (1-9 / drag / menu); toast Undo; Remove evidence | 9 POST evidence, 10 DELETE evidence |
| Case review | Mark met/not met: live preview while typing the reason; Save override; Clear override | 8 evaluate, 11 PUT, 12 DELETE override |
| Case review | Approve / Route / Request info / Deny dialogs; conflict -> Reload case | 13 decisions (version), 7 |
| Policies | list, open policy, nurse read-only | 14, 15 (can_edit) |
| Policies | Create draft, edit + Save draft, Delete draft | 16, 17, 18 |
| Policies | Replay panel ("{n} of {total} cases change", transitions, case links) | 19 replay -> links to 7 |
| Policies | Publish confirm ("{m} open cases will use it") + Publish version | 15 open_case_count, 20 publish |
| Insights | 30/90 days, lead figure, rows, override table, chart, Show as table | 21 insights |
| Audit log | list, filters (Action, User, Member ID, From, To), Load older, drawer detail | 22 audit, 4 users |

Check: every spec flow has an endpoint and endpoints 1-22 all appear (chip -> span scroll uses 7's offsets). **Gate passes.**

## 9. Open questions (not blocking the freeze)
1. Decision bar has two states, API three: proposal missing_information -> "Missing information" (warn glyph).
2. No "information received" flow (documents can't be added later): waiting cases are decided directly; SLA
   clock does not pause. 3. `provider_name` is optional (not in the spec modal). 4. Extra audit actions:
   `case_created` "Created request", `override_cleared` "Cleared override". 5. Decided cases: `sla.state` met|missed.
