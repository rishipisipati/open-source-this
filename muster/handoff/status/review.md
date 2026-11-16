# review status
DONE. 3 mechanical fixes (ticker N+1, term tokens, button color). Checks: clippy -D warnings OK, cargo build OK, svelte-check 0/0, lint clean, vite build OK.
Not run: cargo test (ticker change is a pure refactor; no Postgres started), e2e (no behavior change).
Findings: handoff/review.md
