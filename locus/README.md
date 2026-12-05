# Locus

> A self-hosted, open-source graphing calculator: type math and the curves redraw live, and every root, extremum, intersection and regression shows how it was found.

## What it is
Locus is a graphing studio for students, teachers and anyone who publishes math on the web. You type expressions into a list on the left and an infinite, pannable plane on the right redraws as you type. A bare definition like `a = 2` becomes a slider you can drag or animate, and every curve that uses `a` moves with it. Locus handles explicit, parametric, polar and implicit curves, inequalities, points, tables and regressions. Graphs live in your own Postgres with full version history, and you can share any graph as a read-only link or an iframe embed. A share link can carry an **assessment profile** that turns features off, and the engine itself enforces it.

## Inspiration
Category: online graphing calculators. It is an open-source alternative inspired by the browser graphing calculators that schools, curriculum publishers and test platforms license. It does not copy any product's name, branding, copy or assets.

## Better than the usual
- **Explainable math.** Click any grey dot (root, extremum, intersection) to see the method (Brent), the bracket, the iterations and the residual. Regressions show their parameters, R², RMSE, residuals and the Levenberg–Marquardt run. Parse errors point to the exact span and offer a one-key fix. The server also writes a plain-language description of the graph for screen readers (`Alt+D`).
- **Assessment profiles, enforced by the engine.** A share link or embed can be *View only* or *Explore* (viewers add their own rows, which are never saved). It can also turn off regressions, inequalities, implicit curves, tables or points of interest. `POST /api/public/graphs/{slug}/evaluate` applies the profile on the server, so devtools or URL tricks can't turn a feature back on. The profile is shown openly to viewers. In this category, configurable calculators are what gets licensed to test platforms; here they come free.
- **You own your graphs, and history is first-class.** Autosave uses optimistic concurrency. Named snapshots (`Ctrl+S`) and automatic idle checkpoints feed a history screen with an overlay preview (old curves ghosted under the current ones), an expression diff and one-click restore.
- **The engine is an open, documented HTTP API.** The UI calls the same `POST /api/evaluate` that anyone can call. It is described in OpenAPI 3.1, deterministic and bounded: at most 100 expressions, 2000 samples per curve, a 300 ms deadline, rate limits and engine slots. Other apps can render or check math on the server.

## Screenshots
| | |
|---|---|
| ![Workspace with sliders and points of interest](docs/screenshots/workspace-light.png) | ![Library in dark mode](docs/screenshots/library-dark.png) |
| ![Shared link in Explore mode with an assessment profile](docs/screenshots/shared-explore-light.png) | ![Parametric projectile in dark mode](docs/screenshots/workspace-projectile-dark.png) |

## Architecture
- **api/** Rust (Axum 0.8, Tokio, sqlx 0.8 + Postgres 16).
  - All the math lives in one place, `api/src/domain/`:
    - a lexer and parser (implicit multiplication, `sin 2x`, `sin^2 x`, restrictions `{…}`)
    - a dependency resolver with cycle detection and "add slider?" hints
    - an evaluator with a cost cap
    - an adaptive sampler with asymptote and jump breaks
    - screen-space parametric/polar refinement and a bounded-error polyline simplifier
    - marching squares for implicit curves and inequality regions
    - POI solvers (Brent root and minimise, intersections)
    - Levenberg–Marquardt regression
    - an AST → LaTeX printer, a graph describer and an SVG thumbnail renderer
    - the assessment `FeatureGate` (`domain/profile.rs`)
  - The engine runs on `spawn_blocking` behind a semaphore and a deadline.
  - Auth and safety: cookie sessions (argon2id, sliding expiry), Origin-check CSRF, a login rate limit and a per-IP/per-user evaluate token bucket, both failing closed, plus problem+json errors.
- **Tables:** `graphs` (state JSONB, `revision` for 409-on-stale autosave, `share_slug`, `share_profile`) and `graph_versions` (manual or auto, at most 200 per graph). Migrations are in `api/migrations/`.
- **web/** Svelte 5 (runes) + TypeScript strict + Tailwind 4 (Vite).
  - A typed client is generated from `handoff/arch/openapi.yaml` (openapi-typescript + openapi-fetch).
  - A canvas renderer draws the world-space geometry the API returns. The frontend never parses or evaluates math.
  - The evaluate loop debounces at 150 ms, keeps one request in flight and lets the latest state win. Pans re-project the last geometry instantly and refetch once the view settles.
  - Math is typeset with KaTeX. Everything is keyboard-first: `Enter` adds a row, `↑`/`↓` move between rows, `Ctrl+K` opens the command palette, `Ctrl+S` takes a snapshot, `?` shows shortcuts, and arrow keys and `+`/`-` pan and zoom.
- **Contract:** `handoff/arch/openapi.yaml` is the source of truth (21 operations). Integration tests validate real response bodies against it, and a coverage test fails if any operation goes untested.
- **Deploy:** docker compose locally. On AWS: ECS Fargate + RDS + S3/CloudFront, with a response-headers policy and a separate frame-ancestors policy for `/embed/`. See `DEPLOY_AWS.md`.
- **Design history:** `handoff/` holds the brief, design spec and mockups, the ADR, the contract changes and the review notes.

## Run it
### Docker compose
```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080   demo login: admin@locus.dev / locus-demo-2026
```
`SEED_DEMO=true` loads 12 demo graphs: sine sliders, projectile motion, polar roses, an implicit heart, Taylor polynomials, Lissajous figures, a feasible region, a piecewise function, a cooling-tea regression on clearly labelled *sample* readings, intersections, circles and asymptotes. Three of them are shared; "Find the intersections" uses the Explore profile with points of interest and regressions turned off.

### Native
```bash
createdb locus
cd api && DATABASE_URL=postgres://localhost/locus SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@locus.dev DEMO_ADMIN_PASSWORD=locus-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

## Tests
```bash
cd api && cargo test      # 81 tests: engine unit tests, integration tests vs Postgres (bodies validated against openapi.yaml), contract coverage
cd api && cargo clippy --all-targets -- -D warnings
cd web && npm run check && npm run lint && npm run test:e2e     # 36 Playwright e2e + axe (light and dark) against a Prism mock
SMOKE_BASE_URL=http://localhost:8080 SMOKE_EMAIL=admin@locus.dev SMOKE_PASSWORD=locus-demo-2026 npm run test:smoke   # real stack
```
`TEMPLATE.md`, in `handoff/`, has notes on running Postgres and the checks in a sandbox.

## What's rough
- Docker images were never built in the build sandbox, which had no Docker daemon. `docker compose config` validates, and the API and web were run natively for the smoke test.
- Not supported yet: lists, derivatives and integrals, complex numbers, 3D, and image or CSV import/export. Users are seeded only: there is no sign-up or admin UI.
- Below 1024 px the layout is basic (no bottom sheet for the expression list).
- Review notes (Low) in `handoff/review.md`:
  - Editing a profile in the share modal re-sends `public: true`, so it can re-share a link that was turned off in another tab.
  - Explore mode doesn't cap viewer rows at the 100-expression limit.
  - Each public evaluate call looks up the slug once (indexed and rate limited, but a short cache would help slider play).
- The login and evaluate rate limits are in-memory per API task. Behind several Fargate tasks they apply per task.

## License
MIT. See `LICENSE`.
