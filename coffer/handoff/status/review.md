# review status
- reviewed: auth/session/CSRF/rate limit, engine (decide/evaluate/classify/preview), agents+search, items (download/upload/rename/trash), links, policy, scan, storage, nginx/compose/DEPLOY_AWS, web mechanical sweeps (any/console/hex/empty+error states), tokens contrast
- not reviewed in depth: audit_log route, dto.rs, trace.rs access_list internals, seed content, most Svelte component logic
- fixes applied: fetch_items batch helper (trash/upload N+1), nginx `/` headers, web/.dockerignore, label token AA contrast + LabelPill simplified
- last green check: all re-run green after fixes (clippy, 19+70 tests, offline build, svelte-check, eslint, vite build, Playwright 33/33)
- next: done; review.md written
