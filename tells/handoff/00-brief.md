# Tells — lead brief (2026-12-29)

Source of truth: `handoff/00-spec.md` (Rishi's spec, verbatim). This brief adds run decisions, ownership and caps. Where they differ, this file says why.

## What it is
A browser-only dashboard for a person's own Facebook, Instagram and WhatsApp exports: when they're active, who they reach for first, who drifted, and how Meta's inferred profile compares with what they actually do. Companion to Meta's "Export your information" (Accounts Center), not a competitor. Name lives in ONE constant (`web/src/lib/brand.ts` → `APP_NAME = "Tells"`). "Not affiliated with Meta" line in the footer. No Meta logos, blue, or brand styling.

## What people get today (what we rework)
Meta's export is a ZIP of hundreds of JSON files nobody reads; its own "Access your information" viewer is a file browser. Nothing shows behavior across apps, and nothing shows Meta's inferences next to reality.

## Better than the original (commit to these)
1. Provably private: all parsing in a WASM worker, `connect-src 'none'`, tests that plant markers and check DOM/storage/heap/network after wipe.
2. Reads across Messenger, encrypted Messenger, Instagram and WhatsApp, with user-confirmed people matching.
3. "You, according to Meta": Meta's interest/advertiser guesses side by side with what the user liked and followed, including stale guesses.
4. Honest numbers: every figure has n, date range, definition, coverage overlap; exports ending ≠ friendships ending.

## Run decisions (Rishi is away; most reasonable reading taken)
- Build all phases 0–5 in this run (Rishi: "Build this… I'll verify it works using the sample data"). The lead commits each phase as small commits on branch `tells` in a cloud repo; nothing is committed in his repo. **Agents never run git.**
- Design: designer produces both directions; lead picks one; the other mockup is kept in `docs/design/` for Rishi.
- "Which one is you?" / ambiguous dates: these are product UI flows (in-app prompts), not questions for Rishi.
- No OpenAPI/Postgres (the routine's defaults): the contract is the worker protocol + view model (`handoff/arch/`).

## SCOPE BOX (hard caps)
- Screens: Start (drop zone + "Try it with sample data" + encrypted-chat explainer), Tells (home), Rhythm, People (+ one person drawer), Where you talk, According to Meta, Watching, Your voice, What's in here, Call it (game). Plus overlays: progress/cancel, "Which one is you?", day/month prompt, timezone picker. Nothing else.
- ONE signature interaction: the Tells home — ranked finding sentences that expand in place to chart + n + date range + definition (keyboard: j/k, Enter). Heatmap is the second-most important visual.
- Domain logic lives in ONE place: Rust `crates/core`. TypeScript renders the view model; it never recomputes metrics. Timezone change / hide-names / person-merge confirmations are sent to the worker, which recomputes (debounce ~150 ms).
- Hide names is a pure rendering swap done in the worker's view model (stable fake names from a seeded list), so names never need to be on the main thread when hidden.
- OUT: everything in the spec's out-of-scope list, plus: settings screen, i18n of the UI, PDF/PNG export of charts, theming beyond light/dark, any server endpoint other than static GET/HEAD.

## Priority order if a lane must cut (cut from the bottom, record in status)
P0: privacy boundaries + CSP/headers + wipe (all modes) + network test · all parsers · samplegen with all 8 patterns · Tells home · Rhythm · People · According to Meta · What's in here · Hide names.
P1: Where you talk · Your voice · Watching · deleted-from-disk detection · heap-snapshot test · fuzz targets · 1M perf measurement.
P2: Call it game · bfcache polish · extra variants.

## Stack and layout (as spec)
Rust workspace at `tells/` root (`Cargo.toml` workspace, members `crates/{core,wasm,samplegen,host}`), Svelte 5 + TS strict + Tailwind 4 + plain Vite in `web/`, Playwright in `web/tests/`, docs in `docs/`. Lockfiles committed (`Cargo.lock`, `web/package-lock.json`). Fonts via @fontsource (bundled). No CDN.

## Environment facts (cloud sandbox — pass to every agent that builds)
- 2 CPUs. Rust builds are slow: lean deps, `default-features = false` where possible, never `cargo clean`. One shared target dir: `CARGO_TARGET_DIR=/home/claude/build/tells/target`.
- **wasm32 target cannot be downloaded here.** It works via build-std (rust-src is installed in the sysroot): `RUSTC_BOOTSTRAP=1 cargo build --release -Zbuild-std=std,panic_abort --target wasm32-unknown-unknown -p tells-wasm`. `scripts/build-wasm.sh` must try the normal path first (`rustup target list --installed | grep wasm32`) and fall back to build-std only if the target is missing. Docker/real machines use the normal path.
- wasm-bindgen-cli 0.2.131 is being installed at `~/.cargo/bin/wasm-bindgen` (check `/tmp/wbcli.log`). Pin `wasm-bindgen = "=0.2.131"` if bindgen is used.
- No Docker daemon: never try image builds; `docker compose config` may not exist either.
- Playwright + Chromium preinstalled: `require('playwright')`/`@playwright/test` may need `npm i -D @playwright/test` at the matching version — check `npx playwright --version` first; never `playwright install`.
- Network: crates.io, npm and GitHub work; most other hosts are blocked.
- UNSLOP (UI copy rules, pinned): `/home/claude/skills/unslop-ui/skills/unslop-ui/SKILL.md` + `references/surface.md`, `references/examples.md`.

## Team, ownership, budgets
| Lane | Model | Owns | Budget |
|---|---|---|---|
| design | sonnet | handoff/design/, web/src/tokens.css, docs/design/ | 110k |
| arch | opus | handoff/arch/, workspace skeleton (see arch prompt), docs/PRIVACY.md + docs/FORMATS.md drafts | 160k |
| ingest | opus | crates/core/src/parse/**, crates/core/src/zipread.rs, crates/samplegen/**, docs/FORMATS.md, fixtures/ | 340k |
| analysis | opus | crates/core/src/{metrics,findings}/**, crates/core/src/view_build.rs, crates/wasm/**, crates/host/**, scripts/, Dockerfile, docker-compose.yml, docs/METRICS.md, docs/DEPLOY.md | 340k |
| frontend | opus | web/** except web/src/tokens.css | 420k |
| review | sonnet | fixes in place + handoff/review.md | 130k |
Status files: `handoff/status/<lane>.md` (≤ 40 lines). Contract changes only via `handoff/arch/changes.md`, approved by the lead.
