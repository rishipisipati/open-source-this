# arch status (complete)
- done: ADR.md, protocol.md (+ web/src/lib/protocol.ts), messages.md, model.md, view.example.json
  (+ crates/core/testdata/view.example.json), disagreements.md, docs/PRIVACY.md, docs/FORMATS.md
- done: workspace skeleton + Cargo.lock; core view/model/config/time/ids (real code + tests); host (working:
  GET/HEAD, headers from crates/host/security-headers.json, no request logs); stubs: parse, zipread
  (inflate_capped real), session, metrics, findings, view_build, wasm Engine, samplegen lib/CLI
- last green (23:33): cargo check --workspace; cargo clippy --workspace --all-targets -D warnings;
  cargo test --workspace (7 tests); wasm32 build-std release; wasm-bindgen --target web
  --omit-default-module-path smoke (164 KB); tsc --strict of view.example.json against protocol.ts
- stubbed for lanes: parse::{scan,parse_file}, zipread::{list,read_entry} (ingest);
  session, metrics::compute, findings::find, view_build::build, Model::canonicalize (analysis)
- web searches used: 3 of 4 (e2ee download path, IG following.json, FB ads_interests path)
- next: lanes take over; contract changes via handoff/arch/changes.md
