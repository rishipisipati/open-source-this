# analysis lane status (2026-12-30)
- M1 DONE: scripts/build-wasm.sh -> web/src/wasm/pkg (875 KB; no wasm-opt in sandbox). API below.
- M2 DONE: session.rs (fragment cache; re-parse on owner hint / tz / me / dateOrder; merge = multiset
  union by max; quarantine), Model::canonicalize, metrics/{mod,rhythm,people,meta,misc,topics}.rs,
  findings/{mod,text,game}.rs, view_build.rs (Names = Hide names). Local consts listed in METRICS.md
  (PROPOSED move to config in changes.md), incl. SHIFT_MIN_MONTHS=3 and topic keyword table.
- M3 DONE: core tests analysis_metrics.rs (13), analysis_session.rs (6), metrics unit tests;
  samplegen tests/patterns.rs (9: all planted patterns, Sam control, Jo trap) + determinism.rs (5).
  Priya tolerance widened to 2023-07..2024-03 (sample drops in 2023-09; see changes.md).
- M4 DONE: host lib+bin, tests/headers.rs (6), `--health`; Dockerfile (rust 1.100.1 + bindgen 0.2.131
  -> node 22 -> distroless nonroot), docker-compose.yml (validated with `docker compose config`),
  .dockerignore. Image NOT built (no daemon). Dockerfile expects web/package.json + package-lock.json
  and `npm run build` that does not call cargo.
- M5 DONE: scripts/perf.sh (+ perf-wasm.mjs); figures in docs/METRICS.md "Performance".
  1M msgs: native 1.5 s parse + 0.5 s view, 238 MB RSS; wasm/Node 2.8 s + 0.8 s, 220 MiB.
- M6 DONE: docs/METRICS.md, docs/DEPLOY.md (AWS CLI not run: no account).
- extra: scripts/check-wasm-native.sh (demo view byte-identical native vs wasm), scripts/wasm-demo.mjs.
- last green: cargo test --workspace (all), cargo clippy --workspace --all-targets -D warnings,
  check-wasm-native identical, build-wasm.
- open: top words include Portuguese stopwords (tokenizer/stopwords are ingest's); advertisers
  "followed by you" not representable (changes.md); hide-names applies to who-is-you prompt (ADR vs design).

## WASM API (web/src/wasm/pkg/tells_wasm.d.ts; import only `initSync` + names below)
```ts
initSync({ module: bytes }): InitOutput            // InitOutput.memory: WebAssembly.Memory (zero it on wipe)
engine_version(): string
sample_files(variant: string): Array<any>          // [name0: string, bytes0: Uint8Array, name1, bytes1, ...]
class Engine {
  constructor(choices_json: string, quarantine: string[]) // protocol Choices JSON; bad JSON -> defaults
  set_timezone(name: string, flat: Float64Array): void    // [utcStartSec, offsetSec, ...]; re-parses WhatsApp
  add_file(handle: number, file_id: string, name: string, size: number, sample: boolean,
           progress: (bytesDone: number) => void): void  // reads via globalThis.__tellsReadRange; parses now
  set_choices(choices_json: string): void           // full Choices (me, dateOrder, matches, hideNames, tz name)
  set_hide_names(on: boolean): void                 // view-only change
  view_json(): string                               // ViewModel JSON (protocol.ts); rebuilds merge/metrics lazily
  probe(): string[]                                 // FileIds whose 1-byte read fails
  wipe(): void                                      // zero names/targets, drop model and files
  free(): void
}
```
Worker must define `globalThis.__tellsReadRange(handle: number, offset: number, len: number, dst: Uint8Array): boolean`
(FileReaderSync; copy into dst; return false on NotReadable/NotFound). Call order per request: mutate -> `view_json()`.
