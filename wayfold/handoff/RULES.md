# Rules for every lane (read fully; short)

- Project root: /home/claude/build/wayfold. Write ONLY inside your owned paths (given in your prompt).
- TEMPLATE RULE (Arch/Backend/Frontend): The project was created from the starter template. Read TEMPLATE.md
  first. Extend it; never rebuild or rewrite auth, sessions, CSRF, rate limiting, error types, the test harness,
  the app shell, the components, Dockerfiles, nginx.conf, docker-compose or DEPLOY_AWS.md — adjust them only where
  the product needs it.
- QUIET OUTPUT: keep command output small; it stays in your context for the rest of the run. Use:
  `cargo build -q --message-format short 2>&1 | tail -40`,
  `cargo clippy -q --all-targets --message-format short -- -D warnings 2>&1 | tail -40`,
  `cargo test -q 2>&1 | grep -E 'test result|FAILED|panicked' | head -40`, `npm run check 2>&1 | tail -15`,
  Playwright with `--reporter=line` piped through `tail -30`, `npm install --silent`.
  Never print whole files you don't need, full logs or lockfiles; use head/grep/sed -n ranges.
- BUDGET: you have a token budget (in your prompt). If you will clearly exceed it, finish the most valuable part,
  record the rest in your status file and report.
- RESUMABILITY: keep handoff/status/<lane>.md up to date (≤ 40 lines): done / in progress / not started /
  stubbed, the last green check, and the next step. Update after every milestone. A replacement agent must be able
  to continue from this file without auditing the codebase.
- SCREENSHOTS you only look at yourself: viewport 1280×800, deviceScaleFactor 1, clipped to the region under
  review when possible (full page only when judging layout). At most ONE critique→fix round.
- Report back ≤ 25 lines: summary, files written, check results, anything unfinished or stubbed.

## Environment
- No Docker daemon (never try image builds). 2 CPUs: Rust builds are slow — lean dependencies, never `cargo clean`.
- Postgres 16 binaries at /usr/lib/postgresql/16/bin; initdb/pg_ctl refuse root: run as postgres user
  (`su postgres -s /bin/bash -c "…"`), cluster on port 5433 (see TEMPLATE.md). If a cluster is already running on
  5433, reuse it.
- Playwright + Chromium preinstalled (require('playwright')); never `playwright install`.
- Never name or brand any real company; the product is "an open-source alternative inspired by AI trip-planning
  platforms for travel brands". All data is fictional (city "Port Calloway").
