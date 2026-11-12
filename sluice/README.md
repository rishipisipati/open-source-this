# Sluice

**An open-source, local-first visual process studio.** Draw a business process on a canvas, simulate it instantly in the browser, then publish it to a small Rust engine that runs it for your team with a shared task inbox.

> An open-source alternative inspired by the **low-code business-process-automation** category: visual process modelers, generated task forms and work inboxes. Sluice is an independent project. It is not affiliated with, and does not copy, any vendor's product, branding or assets.

![Studio](docs/screenshots/studio.png)

## What it does

| Mode | What you get |
| --- | --- |
| **Design** | An infinite canvas with five building blocks: *Start*, *Human task* (a form someone fills in), *Decision* (branch on a condition), *Automation* (compute and set variables) and *End*. You drag blocks in, pull from a port to connect them, edit everything in the inspector, and get live validation (dead ends, unreachable steps, bad expressions, missing default branches). Undo/redo, minimap, keyboard nudging and JSON import/export are built in. |
| **Simulate** | Press **Run** and a token flows through the graph with the visited path lit up. It pauses at each human task so you can fill in the generated form, and you can watch variables and a step-by-step trace update as it goes. No deploy and no server needed. |
| **Run** | Publishing freezes an immutable version. Each run follows its version, and open tasks land in an inbox you can filter by role. Each run has a timeline, and stale double-completions are rejected. |

![Simulator](docs/screenshots/simulate.png)
![Run inbox](docs/screenshots/run-inbox.png)

## Where it improves on the incumbents

1. **Instant, offline simulation.** The same engine semantics run in the browser (TypeScript) and on the server (Rust), so you can step through a process, including its human forms, before anything is deployed. Enterprise suites usually make you deploy to a dev environment first.
2. **Local-first, zero lock-in.** Processes live in your browser and export as plain, readable JSON (`*.sluice.json`). Without a server, Sluice runs entirely in the browser. When a server is available, the UI detects it and switches to shared, multi-user runs. The expression language is tiny and side-effect-free, so a process file can never execute arbitrary code.
3. **Small and self-hostable.** One ~7.5 MB Rust binary on SQLite, or Postgres for production, behind a static front end. It runs with `docker compose up` on a laptop or for a few dollars a month on AWS. The interaction design is keyboard-friendly (focusable nodes, arrow-key nudging, `1`/`2`/`3` mode switching) and respects `prefers-reduced-motion`.

## Stack

- **Frontend:** Svelte 5 (runes) + TypeScript + Tailwind CSS v4, built with Vite. The canvas uses no graph libraries: it's HTML nodes plus SVG edges, with hand-written pan, zoom, connect and drag handling.
- **Backend:** Rust, Axum 0.8 and Tokio. sqlx's `Any` driver runs SQLite (the default) or PostgreSQL from the same binary.
- **Ops:** multi-stage Dockerfiles, docker-compose, and nginx serving the SPA and reverse-proxying `/api`.

```
web/      Svelte app (src/lib/engine.ts + expr.ts = in-browser engine)
server/   Rust API + engine (src/engine.rs + expr.rs mirror the TS rules)
docs/     screenshots
```

## Run it

### Docker (everything)

```bash
cp .env.example .env        # optional
docker compose up --build
# open http://localhost:3000   (API on http://localhost:8080/api/health)
```

Postgres instead of SQLite:

```bash
DATABASE_URL=postgres://sluice:sluice@postgres:5432/sluice \
  docker compose --profile postgres up --build
```

### Native dev

```bash
# terminal 1 — API on :8080 (SQLite file sluice.db in cwd)
cd server && cargo run

# terminal 2 — UI on :5173 (proxies /api to :8080)
cd web && npm install && npm run dev
```

The UI also works with no backend at all. The top-right badge then reads *Local engine*, and runs are kept in `localStorage`.

### Checks

```bash
cd web && npm run check && npm run build
cd server && cargo test && cargo clippy --all-targets -- -D warnings
```

## API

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

The language has literals (`12`, `"text"`, `true`, `null`), variables, `+ - * /`, `== != < <= > >=`, `&& || !` and parentheses. A decision checks its branches top to bottom and falls back to the default branch.

## Deploying

See **[DEPLOY_AWS.md](DEPLOY_AWS.md)** for step-by-step instructions: S3 + CloudFront for the UI, ECS Fargate behind an ALB for the API, RDS PostgreSQL for data, ACM for HTTPS, and teardown.

## Roadmap

- Parallel gateways (multiple tokens) and timers / SLAs
- Auth and per-role inbox permissions (OIDC)
- Webhook / HTTP automation step
- Real-time inbox updates over SSE instead of polling
- Auto-layout for imported processes

## License

MIT © Rishi Pisipati
