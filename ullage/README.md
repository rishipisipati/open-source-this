# Ullage

*Ullage: the empty headroom in a tank, i.e. the volume you can still deliver into.*

Ullage is a self-hosted fuel supply and dispatch planner for a regional convenience-store chain or a small fuel wholesaler. It's an open-source alternative inspired by **rack-to-retail fuel supply & dispatch software**. Planners use it to see which tanks run dry and when, decide where to buy each load, and drag loads onto trucks while the server checks each plan live.

![Dispatch board (light)](docs/screenshots/dispatch-light.png)
![Dispatch board (dark)](docs/screenshots/dispatch-dark.png)
![Inventory (light)](docs/screenshots/inventory-light.png)

## What it does
- **Inventory:** every site × product tank shows gallons, % full, hours to runout and the reorder window (from when a full load fits until the tank hits its safety level). Each tank also gets a 48 h history plus forecast sparkline, and a drawer with the arithmetic behind its runout time.
- **Best Buy:** for a site and product, terminal/supplier options are ranked by landed cost (rack + freight + tax). Contract allocation limits apply, and the page shows 7-day rack price history.
- **Dispatch Board** (the signature screen): one timeline lane per truck and a tray of unassigned loads. While you drag a card, the API re-evaluates the plan about every 150 ms. It checks arrival vs runout, compartment-by-compartment ullage fit, driver shift hours and landed $/gal. You can also do everything from the keyboard (Enter to pick up, arrows to move by 15 min or one lane, Esc to cancel, `w` for the "why" panel).
- **Loads:** filter by status, advance a load with one key, and open a detail drawer with compartments, drops, cost breakdown and event history.
- **Simulator & Setup:** step a deterministic simulated clock (+1 h / +6 h / reset), so tanks draw down, rack prices move and deliveries land. You can also edit today's rack prices inline.

## Why it's better than the closed tools
1. **Explainable plans.** Each runout time, best-buy pick and load warning comes with a "why" panel that shows the actual numbers: readings, sales rate, rack + freight + tax, and allocation left.
2. **Built-in simulator.** You can demo the product and train planners without live tank-gauge feeds. The simulator runs on the same engine that handles real data.
3. **Your data, open API.** Prices, contracts and inventory stay in your own Postgres, behind a documented OpenAPI 3.1 REST API (`handoff/arch/openapi.yaml`).

## Architecture
- **api/**: Rust (Axum 0.8, Tokio, sqlx 0.8 with compile-checked queries and committed `.sqlx` offline data, utoipa). All domain logic lives in `api/src/domain`, a pure module with unit tests: runout projection, landed cost, best-buy ranking, load evaluation, auto-suggest and the simulator. Money is stored as integer micro-dollars per gallon and integer cents, and gallons as integers, never floats. Auth uses argon2id with server-side sliding sessions in an HttpOnly cookie, Origin-checked CSRF, and a login rate limit that fails closed.
- **web/**: Svelte 5 (runes), strict TypeScript, Tailwind 4 with design tokens in `web/src/tokens.css`, and a typed client generated from the OpenAPI spec (openapi-typescript + openapi-fetch). The frontend never re-implements domain math; it asks the API.
- **Postgres 16**: schema in `api/migrations` (each index has a stated reason). "Now" comes from a `sim_clock` row.
- **Deploy**: `docker-compose.yml` (db, api, nginx web proxying `/api`), plus `DEPLOY_AWS.md` (ECS Fargate + RDS + S3/CloudFront, full CLI walkthrough and teardown).
- `handoff/` holds the design history: brief, design spec and mockups, contract and ADR, review notes.

## Run it
### Docker compose
```sh
cp .env.example .env
docker compose up --build
# open http://localhost:8080 and sign in as admin@ullage.dev / ullage-demo-2026
```

### Native
```sh
# Postgres 16 running locally; the API runs migrations and seeds on start
createdb ullage
cd api && DATABASE_URL=postgres://$USER@localhost:5432/ullage SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@ullage.dev DEMO_ADMIN_PASSWORD=ullage-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
# in another shell
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

## Tests
```sh
cd api && cargo test             # 36 unit + 20 integration (needs Postgres; see TEST_DATABASE_URL) + 3 contract tests
cd api && cargo clippy --all-targets -- -D warnings
cd web && npm run check && npm run lint && npm run build
cd web && npm run test:e2e       # Playwright + axe against a Prism mock of the contract (28 tests)
cd web && SMOKE_BASE_URL=http://localhost:4173 npm run test:smoke   # sign in + every screen + a write against a real API
```

## What's rough / next
- The Docker images and `docker compose up` haven't been built yet; they were written without a Docker daemon available. `docker compose config` validates.
- The runout projection horizon is 24 h, so a drop arriving after that horizon evaluates as "safe" instead of "unknown". Sales rates are indexed by UTC hour rather than each site's local time.
- The login rate limit lives in each process's memory, so N API tasks allow N× the attempts.
- The inline theme script in `web/index.html` is allowed in the CSP by hash, so the hash needs updating whenever that script changes.
- Next: Best Buy site picker with type-ahead, an e2e test for Delete/Undo on the board, and multi-timezone sites.

## License
MIT. See [LICENSE](LICENSE).
