# Wayfold

> A self-hosted trip planner for travel brands: travelers state what kind of trip they want, Wayfold ranks the
> brand's own stays and experiences with reasons you can see, and folds them into a day-by-day plan that is
> re-checked on every drag.

## What it is
A boutique hotel group, destination office or tour operator loads its own inventory (stays, sights, food,
activities, nightlife) into Wayfold. A traveling party (each member with their own interests, earliest start and
walking limit) opens a trip and presses **Fold**. A deterministic Rust solver builds a feasible multi-day itinerary.
They then drag stops between days or reorder them. Each edit sends the *unsaved* layout to the server, which returns
travel legs, arrival times, spend, conflicts and how happy each member is. These are drawn on an SVG map of the city
and on a day timeline. Nothing is saved until **Save plan**.

The demo city, **Port Calloway**, is fictional. It has 8 districts, 137 places and 3 seeded trips.

## Inspiration
Category: AI trip-planning and intent-driven travel search platforms sold to travel and hospitality brands.
Wayfold is an independent open-source take on that category. It uses no vendor names, assets or data.

## Better than the usual
- **Explainable matching.** Every ranked place on **Discover** shows its score as a breakdown: interest match per
  traveler, budget fit, distance from the stay and rating (`GET /api/trips/{id}/rank`). Ranking is deterministic.
  There is no black-box LLM and no per-search fee.
- **Plans that are always checked.** On every edit (`POST /api/trips/{id}/evaluate`, debounced 150 ms), the server
  checks opening hours, travel time between stops, the daily budget, pace and each member's earliest start. The
  solver (`POST /api/trips/{id}/solve`) only proposes feasible plans and says which constraints it had to relax.
  A 7-day × 6-stop solve over 150 places takes about 5 ms in release.
- **Fair for groups.** Each member has their own interest weights (0–3 per tag). The solver first maximises the
  **least happy** member (max-min), then the total. The Planner shows each person's satisfaction.
- **Yours.** It is self-hosted on your own inventory and Postgres, so traveler data never leaves it. The map is plain
  SVG geometry served by the API, with no tile servers or API keys.

## Screenshots
| Planner (light) | Planner (dark) |
|---|---|
| ![Planner, light](docs/screenshots/planner-light.png) | ![Planner, dark](docs/screenshots/planner-dark.png) |

![Discover with score breakdowns](docs/screenshots/discover-light.png)

## Architecture
- **api/**: Rust (Axum 0.8, Tokio, sqlx 0.8 + Postgres 16).
  - Cookie sessions (argon2id, sliding expiry), Origin-check CSRF, a login rate limit and problem+json errors.
  - Contract: `handoff/arch/openapi.yaml` (21 operations). The integration tests validate every response they check
    against it, and a coverage test requires that every operation is checked.
  - All domain logic is pure and unit-tested in `api/src/domain/`:
    - `travel.rs`: haversine × mode speed plus transfer overhead.
    - `score.rs`: per-term and per-member breakdown.
    - `evaluate.rs`: legs, times, spend, conflict codes, satisfaction.
    - `solve.rs`: deterministic greedy insertion plus relocate/2-opt local search, max-min fairness, iteration cap.
  - Solves run on blocking threads behind a semaphore (one per CPU).
  - Tables: districts, map_features, places, place_hours, trips, trip_members, member_interests, trip_stops.
    `PUT /plan` replaces stops in one transaction with an optimistic version check (409 on a stale version).
- **web/**: Svelte 5 (runes) + TypeScript strict + Tailwind 4 (Vite), with a typed client generated from the contract.
  - The draft layout lives in the browser (`web/src/lib/planner/draft.svelte.ts`). Legs, times and conflicts are only
    ever drawn from server responses; the frontend has no scoring or timing code.
  - The Planner is fully keyboard-operable: Alt/Shift+arrows move a stop, `[` `]` change its day, `F` folds,
    Cmd/Ctrl+S saves and `?` lists the shortcuts. Moves and evaluation results are announced in live regions.
- **Design history**: `handoff/` holds the brief, design spec and mockups, the ADR and contract, lane status files and
  the review.
- **Deploy**: docker compose locally; AWS ECS Fargate + RDS + CloudFront/S3 (see `DEPLOY_AWS.md`).

## Run it
### Docker compose
```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080 — admin@wayfold.dev / wayfold-demo-2026
```
### Native
```bash
createdb wayfold
cd api && DATABASE_URL=postgres://localhost/wayfold SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@wayfold.dev DEMO_ADMIN_PASSWORD=wayfold-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

## Tests
```bash
cd api && cargo test                 # 22 unit + 20 integration (bodies validated vs openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # 17 e2e flows + axe (light & dark) vs Prism mock
SMOKE_BASE_URL=http://localhost:4173 npm run test:smoke          # against the real stack (vite preview → API)
```

## What's rough
- Docker images have not been built in CI yet. `docker compose config` validates, but the images were never built here.
- The solver semaphore waits without a limit. The ADR intends a 503 after a 2 s wait (`api/src/http/plan.rs:327`).
- `/rank` scores the whole catalog in memory on each request. This is fine to about 10k places; beyond that it needs
  SQL pre-filtering.
- The conflict count on trip cards reflects the last save, so it goes stale after a place is edited.
- The seeded design-sprint plan zig-zags across the map on purpose, to show the conflict. Press **F** to see the
  solver's tidier version.
- There is no import/export, sharing link or real-time collaboration. There is one city per install.
