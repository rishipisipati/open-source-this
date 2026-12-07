# Ullage

Ullage is a self-hosted fuel supply and dispatch planner for a regional convenience-store chain or a small fuel wholesaler. Planners see which tanks will run dry and when, decide where to buy each load, and drag loads onto trucks while the server checks the plan live. It's an open-source alternative inspired by rack-to-retail fuel supply and dispatch software. (Ullage is the empty headroom in a tank, the volume you can still deliver into.)

![Dispatch board (light)](docs/screenshots/dispatch-light.png)

## Why

It's 5 a.m., a store will run out of regular before lunch, and the only truck with room is already loaded for two other sites. Does the load fit the compartments that are left? Does the driver have the hours? Is the other terminal cheaper? Planners usually work that out in a spreadsheet, in a hurry.

I wanted every number on the board to show its arithmetic, so a planner can check it before the truck leaves.

## What it does

Inventory shows every tank, one per site and product, with gallons, percent full, hours to runout and the reorder window (from when a full load fits until the tank hits its safety level). Each has a 48 h history-plus-forecast sparkline and a drawer with the arithmetic behind its runout time.

Best Buy ranks terminal and supplier options for a site and product by landed cost (rack + freight + tax). Contract allocation limits apply, and the page shows 7-day rack price history.

The Dispatch Board has one timeline row per truck and a tray of unassigned loads. While you drag a card, the API re-evaluates the plan about every 150 ms, checking arrival against runout, compartment-by-compartment ullage fit, driver shift hours and landed $/gal. The keyboard works too: Enter picks up, arrows move by 15 min or one row, Esc cancels, and `w` opens the "why" panel.

Every runout time, best-buy pick and load warning has a "why" panel with the actual numbers: readings, sales rate, rack + freight + tax, and allocation left.

Loads lets you filter by status, advance a load with one key, and open a drawer with compartments, drops, cost breakdown and event history.

Simulator & Setup steps a repeatable simulated clock (+1 h / +6 h / reset), so tanks draw down, rack prices move and deliveries land. Today's rack prices are editable inline. You can demo or train planners without live tank-gauge feeds, on the same engine that handles real data.

Prices, contracts and inventory stay in your own Postgres, behind a documented OpenAPI 3.1 REST API (`handoff/arch/openapi.yaml`).

![Dispatch board (dark)](docs/screenshots/dispatch-dark.png)
![Inventory (light)](docs/screenshots/inventory-light.png)

## Running it

### With Docker
```sh
cp .env.example .env
docker compose up --build
# open http://localhost:8080 and sign in as admin@ullage.dev / ullage-demo-2026
```

### Without Docker
```sh
# Postgres 16 running locally; the API runs migrations and seeds on start
createdb ullage
cd api && DATABASE_URL=postgres://$USER@localhost:5432/ullage SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@ullage.dev DEMO_ADMIN_PASSWORD=ullage-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
# in another shell
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

## How it's built

The API is Rust: Axum 0.8, Tokio, utoipa, and sqlx 0.8 with compile-checked queries and committed `.sqlx` offline data. All domain logic lives in `api/src/domain`, a pure, unit-tested module: runout projection, landed cost, best-buy ranking, load evaluation, auto-suggest and the simulator. Nothing is stored as a float: money is integer micro-dollars per gallon and integer cents, and gallons are integers. Auth uses argon2id with server-side sliding sessions in an HttpOnly cookie, an Origin check against CSRF, and a login rate limit that fails closed.

The web app is Svelte 5 (runes), strict TypeScript and Tailwind 4, with design tokens in `web/src/tokens.css` and a typed client generated from the OpenAPI spec (openapi-typescript + openapi-fetch). It asks the API for all domain math.

The Postgres 16 schema is in `api/migrations` (each index has a stated reason). "Now" comes from a `sim_clock` row.

`docker-compose.yml` runs the db, the API and an nginx web container proxying `/api`. `DEPLOY_AWS.md` covers ECS Fargate, RDS, S3 and CloudFront, with a full CLI walkthrough and teardown.

`handoff/` holds the design history: brief, design spec and mockups, OpenAPI spec and ADR, review notes.

## Tests
```sh
cd api && cargo test             # 36 unit + 20 integration (needs Postgres; see TEST_DATABASE_URL) + 3 contract tests
cd api && cargo clippy --all-targets -- -D warnings
cd web && npm run check && npm run lint && npm run build
cd web && npm run test:e2e       # Playwright + axe against a Prism mock of the contract (28 tests)
cd web && SMOKE_BASE_URL=http://localhost:4173 npm run test:smoke   # sign in + every screen + a write against a real API
```

## Known gaps
- The Docker images and `docker compose up` haven't been built yet (no Docker daemon was available), though `docker compose config` validates.
- The runout projection horizon is 24 h, so a drop arriving after that evaluates as "safe" when it should be "unknown".
- Sales rates are indexed by UTC hour, not each site's local time.
- The login rate limit lives in each process's memory, so N API tasks allow N× the attempts.
- The inline theme script in `web/index.html` is allowed in the CSP by hash, so the hash needs updating whenever that script changes.
- Still to do: a Best Buy site picker with type-ahead, an e2e test for Delete/Undo on the board, and multi-timezone sites.

## License
MIT. See [LICENSE](LICENSE).
