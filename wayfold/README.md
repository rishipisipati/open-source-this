# Wayfold

Wayfold is a self-hosted trip planner for travel brands. A boutique hotel group, destination office or tour operator loads its own stays and experiences, travelers say what kind of trip they want, and Wayfold ranks the brand's inventory with reasons you can read and folds it into a day-by-day plan that's re-checked every time someone drags a stop. It's an independent, open-source alternative inspired by AI trip-planning and intent-driven travel search platforms sold to travel and hospitality brands, and it uses no vendor names, assets or data.

| Planner (light) | Planner (dark) |
|---|---|
| ![Planner, light](docs/screenshots/planner-light.png) | ![Planner, dark](docs/screenshots/planner-dark.png) |

## Why

Four friends plan a long weekend in a shared doc. Someone moves the food market to Sunday morning, nobody notices it's closed on Sundays, and the one person who hates museums ends up in three of them. I wanted a planner that checks the whole plan on every change, treats each member of the group as a person with their own wants, and can tell you why it ranked a place where it did.

## What it does

The brand loads its inventory (stays, sights, food, activities, nightlife). A traveling party opens a trip, each member with their own interests, earliest start and walking limit, and presses **Fold**. A Rust solver builds a feasible multi-day itinerary, and the same inputs always produce the same plan. From there you drag stops between days or reorder them. Each edit sends the unsaved layout to the server, which sends back travel legs, arrival times, spend, conflicts and how happy each member is. Those are drawn on an SVG map of the city and on a day timeline. Nothing is saved until you press **Save plan**.

On the Discover screen, every ranked place shows its score as a breakdown: interest match for each traveler, budget fit, distance from the stay and rating (`GET /api/trips/{id}/rank`). Ranking is repeatable, with no LLM behind it and no per-search fee.

Every edit (`POST /api/trips/{id}/evaluate`, debounced 150 ms) is checked against opening hours, travel time between stops, the daily budget, pace and each member's earliest start. The solver (`POST /api/trips/{id}/solve`) only proposes feasible plans and tells you which constraints it had to relax. A 7-day × 6-stop solve over 150 places takes about 5 ms in a release build.

Groups get a fair plan. Each member weights their interests from 0 to 3 per tag, and the solver first maximizes the happiness of the least happy member (max-min), then the total. The Planner shows each person's satisfaction, so you can see who's getting a raw deal.

It runs on your own inventory and Postgres, so traveler data never leaves your setup. The map is plain SVG geometry served by the API, with no tile servers or API keys.

![Discover with score breakdowns](docs/screenshots/discover-light.png)

## Running it

```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080 — admin@wayfold.dev / wayfold-demo-2026
```

The demo city, Port Calloway, is fictional. It has 8 districts, 137 places and 3 seeded trips.

### Without Docker

```bash
createdb wayfold
cd api && DATABASE_URL=postgres://localhost/wayfold SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@wayfold.dev DEMO_ADMIN_PASSWORD=wayfold-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

## How it's built

The API is Rust (Axum 0.8, Tokio, sqlx 0.8) on Postgres 16, with cookie sessions (argon2id, sliding expiry), an Origin-check CSRF guard, a login rate limit and problem+json errors. The OpenAPI spec is `handoff/arch/openapi.yaml`, with 21 operations. The integration tests validate every response they check against it, and a coverage test requires that every operation is checked.

All the domain logic is pure and unit-tested in `api/src/domain/`. `travel.rs` estimates travel as haversine distance times mode speed, plus transfer overhead. `score.rs` produces the per-term and per-member breakdown. `evaluate.rs` works out legs, times, spend, conflict codes and satisfaction. `solve.rs` does greedy insertion followed by relocate/2-opt local search, with max-min fairness and an iteration cap, and gives the same answer for the same input. Solves run on blocking threads behind a semaphore, one per CPU.

The tables are districts, map_features, places, place_hours, trips, trip_members, member_interests and trip_stops. `PUT /plan` replaces a trip's stops in one transaction with an optimistic version check, returning 409 on a stale version.

The web app is Svelte 5 (runes), strict TypeScript and Tailwind 4 on Vite, with a typed client generated from the spec. The draft layout lives in the browser (`web/src/lib/planner/draft.svelte.ts`), but legs, times and conflicts are only ever drawn from server responses. The frontend has no scoring or timing code. The Planner works fully from the keyboard: Alt/Shift+arrows move a stop, `[` `]` change its day, `F` folds, Cmd/Ctrl+S saves and `?` lists the shortcuts. Moves and evaluation results are announced in live regions.

`handoff/` holds the design history: the brief, design spec and mockups, the ADR and OpenAPI spec, build status files and the review. It runs locally with docker compose and deploys to AWS ECS Fargate, RDS and CloudFront/S3 (see `DEPLOY_AWS.md`).

## Tests

```bash
cd api && cargo test                 # 22 unit + 20 integration (bodies validated vs openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # 17 e2e flows + axe (light & dark) vs Prism mock
SMOKE_BASE_URL=http://localhost:4173 npm run test:smoke          # against the real stack (vite preview → API)
```

## Known gaps

- The Docker images haven't been built in CI yet. `docker compose config` validates, but the images were never built here.
- The solver semaphore waits with no limit. The ADR intends a 503 after a 2 s wait (`api/src/http/plan.rs:327`).
- `/rank` scores the whole catalog in memory on every request. That's fine up to about 10k places. Beyond that it needs SQL pre-filtering.
- The conflict count on trip cards reflects the last save, so it goes stale after a place is edited.
- The seeded design-sprint plan zig-zags across the map on purpose, to show off the conflict. Press **F** to see the solver's tidier version.
- There's no import/export, sharing link or real-time collaboration, and each install has one city.
