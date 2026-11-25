# REVIEW status — done (2026-11-25)
- All TEMPLATE checks green after fixes: clippy -D warnings, fmt, cargo test (49), web check/lint/build, e2e 14/14, compose config.
- 7 mechanical fixes (4 Rust expect removals, 3 UI nits), listed in handoff/review.md.
- Open findings: MEDIUM admin-only roles not enforced (train/productions/demo reviewer/validations); LOW zip download
  not streamed, validations list N+1, generator dup savings 35.4% vs ~25%.
- No servers started.
