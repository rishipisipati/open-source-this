# ingest status (complete for this phase)
- done: zipread.rs (central dir, ZIP64, stored+deflate, EntryStream with cap enforced while inflating, peek, ZipWriter+add_raw, table crc32)
- done: parse/{mod,build,text,json,paths,meta,whatsapp,dedupe}.rs: FB current+legacy (+requests/filtered counted), e2ee (loose+zipped),
  IG older/2026/translated (A/B/C + structural fallback), WA Android 12h/24h + iPhone (one PATTERNS table, 2-pass streaming,
  day/month inference + AmbiguousDates, minute precision, "me" via choices.me), mojibake, HTML/empty/unknown/truncated/oversize skips.
- done: samplegen lib (world.rs: all planted patterns incl. Sam control + Jo trap; render.rs; phrases.rs) + CLI
  (`cargo run -p tells-samplegen` → fixtures/generated/ (18 files, 1.2 MB); `--only V`; `--messages N` → target/perf/).
- done: tests crates/core/tests/{parse_variants,parse_edge,fuzz_entry}.rs, crates/samplegen/tests/planted.rs; fuzz/ (3 cargo-fuzz targets, nightly, not run here).
- done: docs/FORMATS.md (118 lines). PROPOSED (ingest) section in handoff/arch/changes.md.
- last green (2026-12-30): cargo test -p tells-core -p tells-samplegen → all pass; cargo clippy --workspace --all-targets -D warnings → clean;
  wasm32 build-std release of tells-wasm → ok; `cargo check` of fuzz/ (own workspace) → ok; CLI output byte-identical across runs.
- perf smoke (debug, native): parse ~12 µs/msg, linear 50k→200k for FB and WA. Analysis lane owns the 1M measurement.
- not verified: real-export shapes marked unverified in FORMATS.md; wasm-generated sample bytes == native (expected: integer-only RNG);
  `bad-oversize` takes ~12 s to generate in debug (miniz on 257 MiB) — keep it out of loadSample/DEMO.
- next (if any): slow Priya's fade if lead keeps model.md tolerance; move STOPWORDS to config.rs if approved.
