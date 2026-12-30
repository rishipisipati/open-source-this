# Review (2026-12-30)

## Mechanical fixes made
- web/src/App.svelte: error line (role=alert) when the worker crashes while data is on screen; before, settings were silently ignored.
- web/src/screens/Where.svelte: segment label `#fff` -> `var(--color-paper)` (white on the light dark-mode channel colours was unreadable).
- crates/core/src/view_build.rs: removed the dead `let _ = (mi, text::NBSP)` and its imports.

## Substantive findings (not fixed)

### High
1. FIXED by lead (2026-12-30): falls back to numbered names once every slot is used. Was: Hide names hangs the worker above 2,112 people: the fake-name probe `while used[s]` never ends once every slot is taken (96 first names x 22 initials). Group members and all apps count. crates/core/src/view_build.rs:47. Fix: add a numbered suffix or reset `used` per round, plus a test with 2,200+ people.

### Medium
2. The ">= 5 sends" rule can be beaten: token counts of files in one export group are added, and `stem()` strips " (1)", so a re-downloaded copy of the same ZIP doubles the counts (3 real sends cross as 6; voice figures may inflate too). crates/core/src/session.rs:446, crates/core/src/parse/paths.rs:219. Messages are deduplicated; vocabulary is not.
3. Hide names can leak name parts through Your voice: the filter splits names on every non-alphanumeric ("O'Brien" -> o, brien) but tokens keep apostrophes ("o'brien", "maya's"). crates/core/src/view_build.rs:362. Compare after the same tokenizer and strip possessives.
4. Cancel during a re-read (after a removal or crash) drops every loaded export and says "Import cancelled. Nothing was kept.": `#rebuild` empties `#committed` before the replay, so `cancel()` has nothing to keep. web/src/lib/engine.svelte.ts:238, :304.

### Low
5. After a removal or deleted-file removal, the toast still shows the export label, which can contain a contact's name, even with that export gone. web/src/lib/engine.svelte.ts:252. Spec wording of the toast allows it; owner call.
6. A file deleted while the worker is in the crashed state is never removed: `probe()` returns unless status is ready. web/src/lib/engine.svelte.ts:336.
7. A loose WhatsApp .txt may be up to 2 GiB; its parsed model can exhaust wasm memory (the file is then quarantined, not explained as too large). crates/core/src/config.rs:142.
8. An unlisted WhatsApp system line containing ": " is taken as a sender, so system text could show as a participant name. crates/core/src/parse/whatsapp.rs:261.

## Not checked
Metric code and finding copy only spot-checked (reply threshold, coverage rules in METRICS.md). Unslop: grep plus Start/Tells/Coverage source only; screens not rendered. Fuzz targets not run.

## Checks after fixes
cargo test --workspace and clippy -D warnings clean; wasm rebuilt; npm check, lint, build clean; e2e 22 passed, 3 skipped (screenshot specs).
