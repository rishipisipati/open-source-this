# ADR: Tells architecture (frozen contract, Phase 0)

Status: accepted. Changes only via `handoff/arch/changes.md` (lead approves). Contract files: `web/src/lib/protocol.ts` (source of truth) ⇄ `crates/core/src/view.rs`, `crates/core/src/config.rs`, `crates/host/security-headers.json`.

## 1. Boundaries
| Layer | Holds | Never holds |
|---|---|---|
| `crates/core` | parsers, zip reader, `Model`, metrics, findings, `view_build`, `Session` (merge/dedupe/rebuild), hide-names, tz lookups | browser APIs, I/O except `RandomAccess` |
| `crates/wasm` | `Engine` (wraps `Session`), `JsFile: RandomAccess` via imported `__tellsReadRange`, `sample_files()` | logic |
| worker JS (`web/src/worker/`) | wasm init, `File` registry (handle → File), FileReaderSync, Intl tz table, protocol dispatch, progress throttle, memory zeroing | DOM, network, storage |
| main thread | `File` handles + `FileId`s, `Choices`, last `ViewModel`, UI | file bytes, message text, metric maths |
| host | static GET/HEAD + headers | any data endpoint, request logs |

**Worker→main rule (binding):** only `WorkerEvent`s from protocol.ts. A `ViewModel` contains aggregates (counts, permille, seconds, dates), display names / group titles / labels, advertiser and interest labels, topic keywords, and tokens the *owner* sent ≥ `min_token_sends` (5) times. Never message text, never raw paths (redacted), never `File.name` (labels are worker-made). Errors: `ErrorCode` + `FileCategory` + record index only. With Hide names on, every person name, group title, label and person-bearing game option is replaced in Rust before serialization (stable fake names; §8), so real names do not cross.

The main thread must not read file bytes at all (no `file.slice().arrayBuffer()`); even the deletion probe runs in the worker.

## 2. WASM boundary: wasm-bindgen 0.2.131 + js-sys (chosen)
Raw C-ABI would save ~10 KB of glue but needs hand-written string/array marshalling and a custom import for file reads; bindgen gives typed `&mut [u8]` copy-back, `Vec<String>`, `js_sys::Function` progress callbacks and generated TS types for free, and the CLI is pinned and installed. Decisions:
- Build: `cargo build --release --target wasm32-unknown-unknown -p tells-wasm` (build-std fallback per brief) → `wasm-bindgen --target web --omit-default-module-path --remove-name-section --remove-producers-section --out-dir web/src/wasm/pkg` (gitignored). `scripts/build-wasm.sh` (analysis) does both; optional `wasm-opt -Oz` if present. Do **not** set `strip = true` in the profile (bindgen loses the `target_features` section). Verified in Phase 0: skeleton wasm = 164 KB after bindgen; glue has no `import.meta` URL. The glue still contains an unused async `fetch` path: the worker imports **only** `initSync` (tree-shaken), ESLint ignores `web/src/wasm/pkg/`, and a build check greps `dist/` for `fetch(` / `.wasm` files (must be none).
- File reads: Rust imports `globalThis.__tellsReadRange(handle: u32, offset: f64, len: u32, dst: Uint8Array) -> bool`. Worker implements with `new FileReaderSync().readAsArrayBuffer(file.slice(off, off+len))`, copies into `dst`, returns `false` on `NotReadableError`/`NotFoundError`. Synchronous, so the zip reader is plain blocking Rust. Reads are bounded (central directory tail ≤ 64 KiB + 4 GiB-safe offsets as f64; entries read in ≤ 1 MiB chunks).
- **Embedding (no fetch):** a 25-line Vite plugin `web/vite-plugins/wasm-inline.ts` resolves `virtual:tells-wasm` → `export default "<base64 of tells_wasm_bg.wasm>"`. Worker: `initSync({ module: base64ToBytes(b64) })` with `atob`→`Uint8Array` (never `fetch(dataURL)`: `connect-src 'none'` blocks it). Do not use `?url`/`?init`/`?inline` (they fetch or vary by Vite version). Worker is a module worker: `new Worker(new URL('../worker/worker.ts', import.meta.url), { type: 'module' })`; Vite `worker.format: 'es'`, `build.modulePreload: { polyfill: false }` (the polyfill contains `fetch`).
- Wasm is `panic = "abort"`: a parser panic traps. Worker catches the `RuntimeError`, posts `error{code:'engine_crashed', fileId: current}`; main rebuilds with that FileId in `quarantine` (recorded as skipped `engine_error`, never read). Core code must not panic (fuzz targets enforce).

## 3. Sample data in the browser
`tells-wasm` feature `sample` (default) links `tells-samplegen`. `loadSample{variants}` → worker calls `sample_files(v)` → wraps each `[name, bytes]` in `new File([bytes], name)` inside the worker → registers it under FileId `s-<variant>` → **same `Engine.add_file` path** as a dropped file. Sample bytes never cross to main; main stores only the variant name and replays it on rebuild (generation is deterministic). `samplegen` lib is pure (no fs); the CLI writes `fixtures/generated/`.

## 4. Wipe = destroy and rebuild
- **Remove export / cancel:** main terminates worker, clears view + derived state, spawns a new worker, sends `init` (choices, quarantine) then `addFiles`/`loadSample` for the remaining FileIds. After the first `view`, main drops choices whose keys/FileIds no longer appear in the view (`prompts.*.answer`, `matches[].state`) — so state equals "never loaded". Cancel is the same with the in-flight batch dropped (the worker is busy in sync wasm and cannot read messages; no SharedArrayBuffer/COOP-COEP needed).
- **Determinism makes this testable:** view = f(set of files, choices). Ids are hashes (`ids.rs`): FileId from `name\0size\0lastModified` (main, FNV-1a 64), ExportId from sorted member FileIds, Person/Thread keys from content identity. `Model::canonicalize` sorts by keys after every build. Test compares `JSON.stringify(view)` byte-for-byte.
- **Wipe everything:** main posts `wipe`; worker calls `Engine.wipe()` (zero strings, drop model), then `new Uint8Array(wasm.memory.buffer).fill(0)`, drops File map, posts `wiped`; main terminates (also after 500 ms timeout), revokes object URLs, drops File handles and choices, `location.replace('/')`.
- **Deleted from disk:** on `visibilitychange`→visible and `focus`, main posts `probe`; worker reads 1 byte per File; missing FileIds → main treats as remove-export (rebuild without them). Test file inputs must be set with real paths (Playwright `setInputFiles(path)`, not buffers).
- **bfcache:** `pageshow` with `persisted` → `location.reload()`. HTML is `no-store`.

## 5. Timezones (no tz database in wasm)
Worker builds a transition table with `Intl.DateTimeFormat(tz, {hourCycle:'h23', ...}).formatToParts`: sample each day 2004-01-01..2031-01-01 at 12:00 UTC (~9.9k calls, ~30 ms), bisect each offset change to the minute, pass flat `[utcStart, offset, ...]` to `Engine.set_timezone(name, Float64Array)`. Core: `time::TzTable` (binary search) + Hinnant civil-date maths. Cost: 0 bytes of tz data in wasm (chrono-tz would add ~150–250 KB and a second source of truth vs. the browser). Native tests use `TzTable::eu_rule` / `utc()`. WhatsApp wall-clock times are converted with `local_to_utc` in the chosen tz, so a tz change re-parses WhatsApp files only (FB/IG are UTC and need only a metrics recompute).

## 6. Numbers and determinism
- Timestamps `i64` UTC ms; `0` = missing, never stored. View dates are local strings (`YYYY-MM-DD`, `YYYY-MM`, `YYYY-Qn`); the UI never does tz maths.
- View numbers are integers: counts `u32`, shares `Permille` (0..1000, round half up), durations `Seconds`. No `ln/pow/exp` in metrics (libm differs native vs wasm); medians are lower-median of sorted integers. Floats only as intermediate `+ - * /`.
- No `std` `RandomState`: `rustc_hash::FxHashMap` only for lookups; output iterates sorted `Vec`s/`BTreeMap`s. Ties broken by key strings. Samplegen: `ChaCha8Rng::seed_from_u64(SEED)`, one stream, fixed draw order.
- `Option` → `null`; no skipped fields (stable shape).

## 7. Dedupe across overlapping exports
Parser emits per-message `msg_hash = H(channel family, thread identity, sender identity, ts, text)` (family: messenger+e2ee = messenger; WhatsApp ts at minute precision). Merge is **multiset union by max**: for each hash, keep `max over files of (count in that file)` copies. Two exports with the same 3× "ok" at one ms keep 3, not 6 and not 1; a file's own repeats are never collapsed. Same rule for actions with `H(kind, source, target, ts)`. Hashes dropped after merge. Split ZIPs of one export (same source + owner + name stem) form one `ExportInfo`.

## 8. Hide names
`view_build` maps each person key to a fake name from a fixed list of ~200 invented first names + surname initial (`config`-adjacent const in `view_build.rs`): index = key hash mod N, linear-probe in sorted-key order for collisions. Owner shows as "You". Group titles → "Group 1..n" by thread-key order; export labels use fake names; topWords that equal any real name token are dropped while hidden. Toggling = `setHideNames` → recompute view only.

## 9. Memory plan at 1M messages
`Msg` = 24 B → 24 MB; actions ~16 B; people/threads small. Text never stored: each JSON entry is parsed from its own decompressed buffer (≤ `max_json_entry_bytes` 256 MiB; FB splits threads into `message_N.json` ≤ ~10 MB), features extracted with borrowed `&str`, buffer freed before the next entry. `_chat.txt` is streamed line-by-line from the inflater (never fully in memory; cap 2 GiB). Dedupe hashes 8 B/msg, dropped after merge. Vocabulary capped at 200k tokens × ≤24 chars. Expected peak wasm memory < 250 MB. Metrics pass: events sorted by (thread, ts) once; all per-person metrics are single linear scans → recompute (tz/hide/match) < 1 s at 1M.

## 10. Headers / CSP
Single source: `crates/host/security-headers.json` (`all` + `html` no-store + `/assets/*` immutable). Consumers: host (`include_str!`, applied to every response incl. the worker script and 404/405), `web/vite.config.ts` `preview.headers` (reads the same JSON; dev server may be looser), Playwright header test (compares live headers to the JSON), DEPLOY.md CloudFront response-headers policy (copied, with a test-free checklist). Production rules: no inline `<script>`/`<style>`/`style=""` (Svelte `style:` only), `build.assetsInlineLimit: 0` except fonts stay files, no `eval`, no `new Function`. Lint (frontend, ESLint `no-restricted-globals/properties`): `localStorage, sessionStorage, indexedDB, caches, navigator.storage, navigator.serviceWorker, document.cookie, fetch, XMLHttpRequest, WebSocket, EventSource, navigator.sendBeacon, history.pushState/replaceState` with state, `console.*` in app code. E2E runs against `tells-host --dir web/dist` (real production headers).

## 11. FLOW → MESSAGE (freeze gate: every screen has a source; every view field has a screen)
| Screen / overlay | Requests that change it | View fields |
|---|---|---|
| Start (drop zone, sample, e2ee explainer) | `addFiles`, `loadSample` | `state`, `sample` |
| Progress / cancel overlay | (cancel = terminate+rebuild) | `progress` events |
| Which one is you? | `setMe` | `prompts.whoIsYou` |
| Day/month prompt | `setDateOrder` | `prompts.dateOrder` |
| Timezone picker | `setTimezone` | `settings.tz` (list from `Intl.supportedValuesOf` on main) |
| Header: Hide names, Wipe everything | `setHideNames`, `wipe` | `settings.hideNames`, `owner.name` |
| Tells (home) | — | `tells[]`, `definitions`, `range`, `sample` |
| Rhythm | — | `rhythm.*` |
| People + person drawer | `setMatch` | `people.*`, `matches[]` |
| Where you talk | `setMatch` | `where.*` |
| According to Meta | — | `meta.*` |
| Watching | — | `watching.*` |
| Your voice | — | `voice.*` |
| What's in here (+ remove export) | `probe`; remove = rebuild | `exports[]`, `coverage.*` |
| Call it | — | `game[]` |
| Fictional-data label / footer | — | `sample` |
Every `ViewModel` field above is used; `protocol` is checked by the worker client. Gate passes.

## 12. Top 3 risks at 10x (10-year, 1M+ messages, mid laptop)
1. **Single huge entry** (WhatsApp `_chat.txt` 150 MB+, or an IG `message_1.json` 300 MB+ in odd exports): JSON must be held whole. Mitigation: streaming WA parser; JSON cap 256 MiB with a clear `too_large` skip; perf test includes a 1M-line WA chat and a 1M-message FB export split into 100 files.
2. **Recompute latency on every toggle** (tz/hide/match) blocking the worker: all metrics single-pass over pre-sorted events, view caps (`max_persons` 200, closeness 50, groups 50), tz change re-parses only WA. Measure recompute in the perf test; budget < 1 s.
3. **Main-thread jank from big views / progress spam**: progress throttled to 10/s; view ≲ 300 KB by caps; heatmap/series rendered as SVG with fixed node counts; no per-message data ever crosses.
Also watched: wasm 4 GiB address limit (fine at ≤ 250 MB peak); browsers lacking `FileReaderSync` in module workers (Chromium/Firefox/Safari all expose it to dedicated workers; asserted at worker start → `error{bad_request}` with a clear message).
