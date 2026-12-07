# Locus

Locus is a graphing calculator for students, teachers and anyone who publishes math on the web. You type expressions, the curves redraw as you type, and every root, extremum, intersection and regression can show you how it was found. It's self-hosted, an open-source alternative inspired by the browser graphing calculators that schools, curriculum publishers and test platforms license. It copies no product's name, branding, copy or assets.

![Workspace with sliders and points of interest](docs/screenshots/workspace-light.png)

## Why

A student graphs two functions, clicks the dot where they cross and copies down the coordinates. How did the calculator get that number, and how close is it? Usually there's no way to ask. I wanted a calculator that shows its work, with locked-down modes for tests that the server actually enforces.

## What it does

Expressions go in a list on the left, and an infinite, pannable plane on the right redraws as you type. A bare definition like `a = 2` becomes a slider you can drag or animate, and every curve that uses `a` moves with it. Locus handles explicit, parametric, polar and implicit curves, inequalities, points, tables and regressions. Math is typeset with KaTeX, and you can drive it all from the keyboard: `Enter` adds a row, `↑`/`↓` move between rows, `Ctrl+K` opens the command palette, `Ctrl+S` takes a snapshot, `?` shows shortcuts, and arrow keys and `+`/`-` pan and zoom.

Click a grey dot (root, extremum, intersection) to see the method (Brent), the bracket, the iterations and the residual. Regressions show their parameters, R², RMSE, residuals and the Levenberg–Marquardt run. Parse errors point to the exact span and offer a one-key fix. The server also writes a plain-language description of the graph for screen readers (`Alt+D`).

Graphs live in your own Postgres. Autosave uses optimistic concurrency, and named snapshots (`Ctrl+S`) plus automatic idle checkpoints feed a history screen where you can overlay an old version (its curves ghosted under the current ones), read an expression diff and restore in one click.

You can share any graph as a read-only link or an iframe embed. A share can carry an assessment profile: *View only*, or *Explore*, where viewers add their own rows that are never saved. A profile can also turn off regressions, inequalities, implicit curves, tables or points of interest. `POST /api/public/graphs/{slug}/evaluate` applies it on the server, so devtools or URL tricks can't turn a feature back on, and viewers can see which profile is in effect. In this category, that configurability is what test platforms pay for; here it's free.

The engine is an open HTTP API: the UI calls the same `POST /api/evaluate` anyone can. It's described in OpenAPI 3.1, gives the same output for the same input, and is bounded: at most 100 expressions, 2000 samples per curve, a 300 ms deadline, rate limits and engine slots. Other apps can use it to render or check math.

| Library (dark) | Shared link, Explore mode | Parametric projectile (dark) |
|---|---|---|
| ![Library in dark mode](docs/screenshots/library-dark.png) | ![Shared link in Explore mode with an assessment profile](docs/screenshots/shared-explore-light.png) | ![Parametric projectile in dark mode](docs/screenshots/workspace-projectile-dark.png) |

## Running it

```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080   demo login: admin@locus.dev / locus-demo-2026
```

`SEED_DEMO=true` loads 12 demo graphs: sine sliders, projectile motion, polar roses, an implicit heart, Taylor polynomials, Lissajous figures, a feasible region, a piecewise function, a cooling-tea regression on clearly labeled *sample* readings, intersections, circles and asymptotes. Three are shared, and "Find the intersections" uses the Explore profile with points of interest and regressions turned off.

### Without Docker

```bash
createdb locus
cd api && DATABASE_URL=postgres://localhost/locus SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@locus.dev DEMO_ADMIN_PASSWORD=locus-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

## How it's built

The API is Rust (Axum 0.8, Tokio, sqlx 0.8, Postgres 16), and all the math lives in `api/src/domain/`:

- a lexer and parser (implicit multiplication, `sin 2x`, `sin^2 x`, restrictions `{…}`)
- a dependency resolver with cycle detection and "add slider?" hints
- an evaluator with a cost cap
- an adaptive sampler with asymptote and jump breaks
- screen-space parametric/polar refinement and a bounded-error polyline simplifier
- marching squares for implicit curves and inequality regions
- POI solvers (Brent root and minimize, intersections)
- Levenberg–Marquardt regression
- an AST → LaTeX printer, a graph describer and an SVG thumbnail renderer
- the assessment `FeatureGate` (`domain/profile.rs`)

The engine runs on `spawn_blocking` behind a semaphore and a deadline. Auth uses cookie sessions (argon2id, sliding expiry), an Origin check against CSRF, a login rate limit and a per-IP/per-user evaluate token bucket (both fail closed), and problem+json errors.

There are two tables: `graphs` (state JSONB, `revision` for 409-on-stale autosave, `share_slug`, `share_profile`) and `graph_versions` (manual or auto, at most 200 per graph). Migrations are in `api/migrations/`.

The web app is Svelte 5 (runes), TypeScript strict and Tailwind 4 (Vite), with a typed client generated from `handoff/arch/openapi.yaml` (openapi-typescript + openapi-fetch). A canvas renderer draws the world-space geometry the API returns; the frontend never parses or evaluates math. The evaluate loop debounces at 150 ms, keeps one request in flight and lets the latest state win. Panning re-projects the last geometry instantly and refetches once the view settles.

The OpenAPI spec (21 operations) is the reference for both sides. Integration tests validate real response bodies against it, and a coverage test fails if any operation goes untested.

It deploys with docker compose locally, or on AWS with ECS Fargate, RDS and S3/CloudFront, plus a response-headers policy and a separate frame-ancestors policy for `/embed/`. See `DEPLOY_AWS.md`. `handoff/` holds the design history: the brief, design spec and mockups, the ADR, the OpenAPI spec changes and the review notes.

## Tests

```bash
cd api && cargo test      # 81 tests: engine unit tests, integration tests vs Postgres (bodies validated against openapi.yaml), contract coverage
cd api && cargo clippy --all-targets -- -D warnings
cd web && npm run check && npm run lint && npm run test:e2e     # 36 Playwright e2e + axe (light and dark) against a Prism mock
SMOKE_BASE_URL=http://localhost:8080 SMOKE_EMAIL=admin@locus.dev SMOKE_PASSWORD=locus-demo-2026 npm run test:smoke   # real stack
```

`TEMPLATE.md`, in `handoff/`, has notes on running Postgres and the checks in a sandbox.

## Known gaps

- The Docker images were never built, because the build sandbox had no Docker daemon. `docker compose config` validates, and the API and web app were run natively for the smoke test.
- Not supported yet: lists, derivatives and integrals, complex numbers, 3D, and image or CSV import/export. Users are seeded only, with no sign-up or admin UI.
- Below 1024 px the layout is basic (no bottom sheet for the expression list).
- Low-severity review notes in `handoff/review.md`:
  - Editing a profile in the share modal re-sends `public: true`, so it can re-share a link that was turned off in another tab.
  - Explore mode doesn't cap viewer rows at the 100-expression limit.
  - Each public evaluate call looks up the slug once. It's indexed and rate limited, but a short cache would help slider play.
- The login and evaluate rate limits are in memory, per API task. Behind several Fargate tasks they apply per task.

## License

MIT. See `LICENSE`.
