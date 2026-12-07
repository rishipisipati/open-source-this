# Sluice

Sluice is a visual process studio that keeps your work in the browser. You draw a business process on a canvas, simulate it right there, then publish it to a small Rust engine that runs it for your team with a shared task inbox. It's an open-source alternative inspired by the low-code business-process-automation category (visual process modelers, generated task forms and work inboxes). It isn't affiliated with any vendor and doesn't copy their products, branding or assets.

![Studio](docs/screenshots/studio.png)

## Why

Someone in ops sketches an approval flow on a whiteboard, and three weeks later it's still waiting on a dev environment before anyone can click through it. Most process suites won't let you try a flow until it's deployed. I wanted to draw one, press Run, fill in the forms myself and find the dead end before anyone else does.

## What it does

Sluice has three modes, and `1`/`2`/`3` switch between them.

In **Design** you get an infinite canvas with five blocks: *Start*, *Human task* (a form someone fills in), *Decision* (branch on a condition), *Automation* (compute and set variables) and *End*. Drag blocks in, pull from a port to connect them, and edit them in the inspector. Validation runs as you work and flags dead ends, unreachable steps, bad expressions and missing default branches. There's also undo/redo, a minimap, keyboard nudging and JSON import/export.

In **Simulate** you press **Run** and a token moves through the graph, lighting up its path. It stops at each human task so you can fill in the generated form, and the variables and a step-by-step trace update as it goes. Nothing is deployed. The same engine rules exist in TypeScript for the browser and in Rust for the server.

In **Run**, publishing freezes an immutable version. Each run sticks to the version it started on, and open tasks land in an inbox you can filter by role. Every run has a timeline, and a stale double-completion is rejected.

![Simulator](docs/screenshots/simulate.png)
![Run inbox](docs/screenshots/run-inbox.png)

Processes live in your browser and export as readable JSON (`*.sluice.json`). With no server, Sluice runs client-side. When it finds a server, the UI switches to shared, multi-user runs. The expression language is tiny and has no side effects, so a process file can't run arbitrary code.

The server is one Rust binary of about 7.5 MB, on SQLite or on Postgres for production, behind a static front end. It runs on a laptop with `docker compose up`, or on AWS for a few dollars a month. Nodes are focusable, arrow keys nudge them, and animations respect `prefers-reduced-motion`.

## Running it

### Docker

```bash
cp .env.example .env        # optional
docker compose up --build
# open http://localhost:3000   (API on http://localhost:8080/api/health)
```

To use Postgres instead of SQLite:

```bash
DATABASE_URL=postgres://sluice:sluice@postgres:5432/sluice \
  docker compose --profile postgres up --build
```

### Without Docker

```bash
# terminal 1 — API on :8080 (SQLite file sluice.db in cwd)
cd server && cargo run

# terminal 2 — UI on :5173 (proxies /api to :8080)
cd web && npm install && npm run dev
```

The UI also works with no backend. The badge in the top right then reads *Local engine*, and runs are kept in `localStorage`.

## How it's built

The frontend is Svelte 5 (runes), TypeScript and Tailwind CSS v4, built with Vite. The canvas doesn't use a graph library. Nodes are HTML, edges are SVG, and pan, zoom, connect and drag are handwritten. The backend is Rust with Axum 0.8 and Tokio, and sqlx's `Any` driver runs SQLite (the default) or PostgreSQL from the same binary. Multi-stage Dockerfiles and docker-compose build it, and nginx serves the SPA and proxies `/api`.

```
web/      Svelte app (src/lib/engine.ts + expr.ts = in-browser engine)
server/   Rust API + engine (src/engine.rs + expr.rs mirror the TS rules)
docs/     screenshots
```

### API

| Method | Path | Notes |
| --- | --- | --- |
| GET | `/api/health` | `{ engine: "sluice", db: "sqlite" \| "postgres" }` |
| PUT | `/api/processes/{id}` | Publish: validates and stores the next immutable version |
| GET | `/api/processes` · `/api/processes/{id}` | Latest version(s) |
| GET | `/api/definitions` | All versions (the UI uses these to render tasks for older runs) |
| POST | `/api/processes/{id}/instances` | Start a run: `{ "vars": { ... } }` |
| GET | `/api/instances[?status=waiting]` · `/api/instances/{id}` | Runs |
| GET | `/api/tasks` | Open human tasks across all runs |
| POST | `/api/instances/{id}/complete` | `{ "data": { ... } }` → 422 on invalid input, 409 if already completed |

### Expression language

Expressions support literals (`12`, `"text"`, `true`, `null`), variables, `+ - * /`, `== != < <= > >=`, `&& || !` and parentheses. A decision checks its branches top to bottom and falls back to the default branch.

### Deploying

[DEPLOY_AWS.md](DEPLOY_AWS.md) walks through it step by step: S3 and CloudFront for the UI, ECS Fargate behind an ALB for the API, RDS PostgreSQL for data, ACM for HTTPS, and teardown.

## Tests

```bash
cd web && npm run check && npm run build
cd server && cargo test && cargo clippy --all-targets -- -D warnings
```

## Known gaps

Planned but not built yet:

- Parallel gateways (multiple tokens), and timers or SLAs
- Auth and per-role inbox permissions (OIDC)
- A webhook or HTTP automation step
- Real-time inbox updates over SSE (the inbox polls today)
- Auto-layout for imported processes

## License

MIT © Rishi Pisipati
