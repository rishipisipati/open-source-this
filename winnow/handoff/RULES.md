# Rules for every lane (read once)
- Project root: /Users/rishipisipati/Documents/Github/open source this/winnow. Write ONLY inside your owned paths (given in your prompt).
- Starter template already instantiated: read TEMPLATE.md first (what exists, how to extend, quiet check
  commands). Adjust, never rebuild auth/CSRF/sessions/rate limit/components/Docker/nginx/AWS.
- Environment (true for earlier runs; check yours): no Docker daemon (never build images; `docker compose config
  -q` only); 2 CPUs (lean deps, never `cargo clean`, reuse a pre-warmed CARGO_TARGET_DIR); Postgres 16 binaries
  at /usr/lib/postgresql/16/bin, run as the postgres user, cluster on port 5433 (see TEMPLATE.md). Playwright +
  Chromium preinstalled (never `playwright install`). No network downloads of datasets: never fetch Enron or
  any other corpus.
- RESUMABILITY: keep handoff/status/<lane>.md current (≤ 40 lines): done / in progress / not started /
  stubbed, last green check, next step. Update after every milestone. A replacement must continue from it
  without auditing the code.
- Screenshots you only look at yourself: deviceScaleFactor 1, viewport 1440x900. At most 2 critique→fix rounds.
- Token budget is given in your prompt. If you will clearly exceed it, finish the most valuable part, record the
  rest in your status file and report.
- Final report ≤ 25 lines: summary, files written, check results, anything unfinished or stubbed.
- Never use any inspiring company's name, logo or copy. All demo people, companies and addresses are fictional
  and use `.example` domains. Never log document text, subjects or addresses at info level or above; logs carry
  ids and counts only.
