# ADR-001 Hashmark architecture (frozen contract v0.1)

Status: accepted. Contract: `openapi.yaml` (32 operations, cap 40). Index: `endpoints.md`. DDL: `schema.sql` (= migration 0002).
Auth, cookie sessions, CSRF Origin check, rate limit, problem+json errors: the template's, unchanged (TEMPLATE.md, ops 1-3).

## 1. Naming
The UI "session" (a match or a practice drill) is **`matches`** in DB and **`/api/matches`** in the API, so it never
collides with the auth `sessions` table. Labels are `buttons` rows with `kind='label'` belonging to a `label_group`
(the API nests them as `label_groups[].labels[]`). Code windows and buttons are archived (`archived_at`), never
hard-deleted, so instances always keep their code name/colour.

## 2. Boundaries (all domain rules in Rust `api/src/domain/`, pure functions, no DB/IO)
| Module | Owns |
|---|---|
| `windowing` | press -> instance `[t-lead, t+lag]` clamped to `[0, duration]`; toggle start/stop; closing exclusive-group siblings at `t`; label attach (target or most recent; same label again = remove; one per group); trim normalisation (clamp, min 40 ms, stop at an exclusive neighbour) and the `adjusted` flag |
| `matrix` | codes x labels aggregation (count, duration of closed instances, no-label column, totals) |
| `sorter` | validate query, evaluate (AND binds tighter than OR; NOT per condition; time range = overlap; period from match periods), render plain words |
| `sim` | seeded PRNG, match script (events, phases, periods, duration) and 10 Hz positions for any window |
| `scoring` | greedy match of instances (by `sim_event` code, `t_ms`) to true events within tolerance -> precision, recall, mean offset, missed, extra |
`store/` loads one match's rows and writes results; `http/` is thin (parse, call domain, map errors). The frontend
never re-implements any of these; it only renders and previews a bar drag locally.

## 3. State ownership
- Server is authoritative for instances. Every press/trim returns the authoritative instance(s) (`InstanceChange`);
  the client replaces its copy. Client optimism is limited to the bar-drag preview (debounced ~150 ms PATCH) and the
  button flash; a press is shown only once the response arrives (spec: pending spinner). Undo = re-POST / PATCH.
- Press/trim run in one transaction that first locks the match row (`SELECT ... FOR UPDATE`), so "close sibling
  toggle + insert" is atomic and concurrent presses on one match serialise. The `EXCLUDE USING gist` constraint on
  `(match_id, exclusive_group, int8range(start_ms,end_ms))` is the backstop (violation -> 409), chosen over a
  check-only rule because the invariant is the product's trust promise and the DB can prove it cheaply.
  A running toggle has `end_ms NULL` = range `[start, +inf)`; ranges are half-open so back-to-back toggles are legal.
- Code window PUT carries `version`; stale -> 409 (two editors). Playlists: last write wins (one coach edits).

## 4. Numeric representation
Footage times/durations: integer ms, `bigint` in SQL, `i64` in Rust, plain JSON numbers (< 2^53). Frame = 40 ms.
Sim positions: integer centimetres on 10500 x 6800. Seed: u32 (exact in JS). Ratios: f64 rounded to 4 dp, `null`
when undefined (0 instances / 0 events). Telestration: integers in a 1000 x 562 overlay space. Wall-clock
timestamps (created/updated) stay RFC3339 per the template.

## 5. Media storage
`HASHMARK_MEDIA_DIR` (local dir/volume), `HASHMARK_MAX_UPLOAD_BYTES` (default 2 GiB; returned in `GET /api/matches`
`limits` for the dropzone hint). Upload: multipart streamed chunk-by-chunk to a temp file in the media dir (never
buffered in memory), byte cap enforced while streaming (413), magic-byte sniff mp4/mov (`ftyp`) / webm (EBML) (415),
then renamed to `<match_id>-<random>.<ext>`; client-supplied names are never used as paths. `DefaultBodyLimit` is
disabled on that one route only; nginx needs a matching `client_max_body_size` on `/api/matches/*/video`.
Streaming: tower-http `ServeFile` behind the auth extractor (200, 206 + Content-Range, 416). Duration comes from the
client (`PATCH duration_ms` after `loadedmetadata`; no ffmpeg). File removed after the match delete commits.

## 6. Simulator determinism
Hand-rolled SplitMix64 (no crate). From the seed: a 1 Hz "match script" (phases, ball carrier, events, stoppage,
periods) generated sequentially; positions at 10 Hz are derived from the script plus counter-based noise
`hash(seed, entity, tick)`, so any window is computable without replaying from kick-off. Only `+ - * /` and `sqrt`
(IEEE-exact) or integer math; no libm trig, no HashMap iteration order, no time/thread input. Regenerating the
script per request (~5.6k ticks, low ms) is fine at 10x: no cache. A golden test pins seed 20260412 (event count,
first events, hash of frames 0-600) so any change to the sim is a deliberate, versioned break. True events are only
exposed through the practice score (no endpoint leaks them to the Code screen).

## 7. Flow -> endpoint table (spec.md screens)
| Screen | Flow | Endpoints (# in endpoints.md) |
|---|---|---|
| Sign-in | sign in / boot / sign out | 1 login, 3 me, 2 logout |
| 1 Sessions | list, search, filter Video/Simulated | 4 |
| 1 Sessions | New session (upload / match sim / drill), code window select | 13, 5, then 9 (video, progress) |
| 1 Sessions | delete via row menu | 8 |
| 2 Code | open session, header, period badge | 6 |
| 2 Code | footage: video / sim canvas | 10 (Range) / 11 (30 s windows, prefetch next) |
| 2 Code | window select + grid; switch window; report video duration | 13, 15, 7 |
| 2 Code | timeline load | 18 |
| 2 Code | hotkey press (instance/toggle/label), manual range, undo delete | 19 |
| 2 Code | trim edge (debounced), Delete, undo trim | 20, 21 |
| 3 Analyze | matrix; cell click -> sorter | 22, 23 |
| 3 Analyze | sorter builder, instance list, plain words | 23 |
| 3 Analyze | mini player | 10 / 11 |
| 3 Analyze | practice score panel (sim) | 12 |
| 3 Analyze | Save as playlist; Alt+Enter add to playlist | 25; 24 + 29 |
| 4 Playlists | list | 24 |
| 4 Playlists | delete playlist (row menu + ConfirmDialog; spec gap, see below) | 28 |
| 4 Playlists | editor load, rename | 26, 27 |
| 4 Playlists | Add clips drawer (session pick + sorter-lite) | 4, 23, 29 |
| 4 Playlists | drag/keyboard reorder | 30 |
| 4 Playlists | trim, telestrate (frame via 10/11), remove + undo | 31, 32, 29 |
| 4 Playlists | Present (auto-advance, telestration) | 26, 10 / 11 |
| 5 Code windows | list, New, Start from football template | 13, 14 |
| 5 Code windows | edit + Save (Ctrl+S), delete | 15, 16, 17 |

**Freeze gate (checked):** every screen in spec.md (Sign-in + 5) has endpoints; every endpoint 1-32 appears above.
One spec gap resolved rather than blocking: spec lists no playlist delete UI, so #28 is assigned to a Playlists row
menu with ConfirmDialog "Delete this playlist? Clips are removed; instances stay." (Frontend adds it). Gate: PASS.

## 8. Top 3 risks at 10x (~500 users, ~100k instances, tens of GB of video)
1. **Footage disk.** Local media dir fills or is ephemeral (an ECS task disk is lost on redeploy). Mitigate: media dir
   must be a persistent volume (EFS on AWS; DEPLOY_AWS note), upload cap, `video_bytes` stored for visibility,
   `footage_available=false` degrades playlists instead of erroring. No object store/CDN needed at this size.
2. **Live-coding press latency and ordering.** Presses fired faster than round-trips can arrive out of order;
   "label attaches to most recent" would then attach to the wrong bar. Mitigate: press carries explicit `t_ms`;
   the client sends `target_instance_id` for label presses whenever it knows it and serialises presses per match;
   per-match row lock keeps server state consistent. Each press is one short transaction: fine at 10x.
3. **Unbounded per-match reads.** Instance list/matrix/sorter load a whole match (no paging) and sim frames
   recompute the script per call. Bounded by caps: 5000 instances/match (422 beyond), 60 s frame windows, playlist
   500 items, 100 shapes. At 10x that is still ~ms per request; revisit with paging only if a match passes the cap.
