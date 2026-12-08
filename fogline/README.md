# Fogline

Fogline is a Dota 2 game analyzer that runs on your own machine. The game sends its state to a small Rust server on `127.0.0.1` while you play. Fogline records the match, shows a live screen during it, and gives you a minute-by-minute review afterwards that compares the game with your own history. It's self-hosted and MIT-licensed, an open-source alternative inspired by Dota 2 match analytics sites and live-game companion apps.

![Match review: timeline, snapshot panel and moments (dark)](docs/screenshots/review-dark.png)

## Why

You lose a 41-minute game and the scoreboard says 9/7/11. It doesn't tell you that you sat on 2,500 gold for three minutes at 18:00 while a fight was building, or that your Black King Bar came three minutes later than it usually does on that hero. The tools that do show this want an account, a launcher running in the background, or a subscription, and they compare you with a global average built from millions of players you'll never be.

I wanted something that sits quietly on my own machine, keeps the data local, and compares me with how I usually play.

## What it does

Dota 2 has an official feature called Game State Integration (GSI). You drop a small config file into the game's folder, and the client POSTs a JSON snapshot of what you can see to a local URL about twice a second. Fogline's Setup screen writes that file for you, with a token unique to your install, and shows where it goes on Windows, macOS and Linux. Turn on the `-gamestateintegration` launch option, and from your next match on, Fogline is recording.

**Live** is the screen for a second monitor. It shows the numbers you'd otherwise squint at in the corner of the HUD (K/D/A, last hits, GPM, net worth), plus your net worth and LH/min drawn against your usual band on that hero. Item purchases appear as they happen, each with how early or late it is compared with your median. When one of the moment rules fires, say you've held more than 2,000 gold for a full minute while alive, or spent 90 seconds after the 10-minute mark with no TP scroll and the gold to buy one, it shows up in the side panel within a second.

**Match review** is where most of the time goes. The timeline has five lanes: net worth against your band, LH/min, deaths, item purchases, and the moments the analyzer found. Drag the scrubber (or use the arrow keys) and the snapshot panel shows exactly where you were at that second: level, gold, K/D/A and the whole inventory. Click a moment and the timeline jumps to it. Every moment names the rule, its threshold and the actual numbers, so "Unspent gold 18:10 to 20:50" comes with "above 2,000 for 2m40s while alive, peak 2,940" rather than a vague grade.

**Trends** follows LH@10, GPM, deaths and your item timings across your last 10, 20 or 30 games, overall or per hero, next to a table of your medians. Until you have three games on a hero, it says so instead of drawing a line through two points.

**Setup** also holds the moment thresholds, if you disagree with the defaults. Past matches keep the thresholds they were analyzed with.

There's no account, no launcher and no network access at runtime. Hero and item names come from a table bundled at build time. The match data stays in your own Postgres.

| Review (light) | Live (light) |
|---|---|
| ![Match review, light theme](docs/screenshots/review-light.png) | ![Live screen during a simulated match](docs/screenshots/live-light.png) |

| Trends (dark) | Matches (dark) |
|---|---|
| ![Trends](docs/screenshots/trends-dark.png) | ![Matches list](docs/screenshots/matches-dark.png) |

### The simulator

You don't need Dota installed to try it. A built-in simulator generates a full 30 to 55 minute match from a seed and feeds it, packet by packet, through the same ingest code the real game uses, at 1x to 20x speed. Start one from the Live screen or from Setup and watch it play out. The demo data (30 past matches across six heroes) is made the same way, so it comes out identical on every run.

## Running it

```bash
FOGLINE_SEED=1 docker compose up --build
# open http://127.0.0.1:3000 and sign in as demo@fogline.local / fogline-demo
```

`FOGLINE_SEED=1` creates the demo user and 30 simulated matches on an empty database, which takes about 10 seconds. Leave it off for a real install and set your own account with `FOGLINE_USER_EMAIL` and `FOGLINE_USER_PASSWORD` (see [`.env.example`](.env.example)). Everything is published on `127.0.0.1` only. The web app is on port 3000, and the API listens on 7340 so the Dota client on the same machine can reach it.

Then open Setup, download `gamestate_integration_fogline.cfg`, put it where the page says, add `-gamestateintegration` to Dota's launch options and restart the game.

### Without Docker

```bash
# Postgres 16 running, with a database and role named fogline
cd api
DATABASE_URL=postgres://fogline:fogline@127.0.0.1:5432/fogline FOGLINE_SEED=1 cargo run --release
# API on 127.0.0.1:7340; migrations run on start

cd ../web
npm ci && API_PROXY=http://127.0.0.1:7340 npm run dev    # UI on http://localhost:5173
```

To create or reset your account from the command line: `fogline set-password you@example.com`.

## How it's built

```
api/engine/   pure Rust, no I/O: lenient GSI parsing, one tick per game second, net worth from an
              item cost table (generated from the MIT-licensed dotaconstants package), the moment
              rules, medians and benchmark bands, and the seeded ChaCha match simulator
api/server/   Axum + Tokio + sqlx (compile-checked queries, offline data in .sqlx/), Postgres 16.
              POST /api/gsi -> a single ordered ingest worker; live state in memory, pushed over SSE;
              per-match aggregates written once at match end so Trends never reads raw ticks
web/          Svelte 5 (runes) + TypeScript strict + Tailwind 4; typed client generated from the
              OpenAPI spec; hand-drawn SVG charts
handoff/      design history: brief, design spec + mockups, OpenAPI 3.1 spec, schema, ADR,
              moment rules, review notes
```

All of the analysis lives in `api/engine`. The frontend formats numbers and never computes them. When you drag the scrubber, the UI waits 150 ms, cancels any request still in flight and asks the API for that second, which is two primary-key lookups.

A match starts when the first in-game packet with a hero arrives and is finalized on the post-game packet, in one transaction that's safe to repeat. If the game crashes, the match closes as incomplete after five minutes of silence, and it reopens if the same match ID comes back. GSI tokens are stored hashed and compared in constant time. Sign-in uses argon2id and a server-side session in an HttpOnly cookie, so you can expose Fogline on your LAN without leaving it open.

## Tests

```bash
cd api && cargo test                                   # 77 tests: engine, endpoints (happy + error path), contract
cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true cargo build
cd web && npm run check && npm run lint && npm run build && npm run test:e2e   # 39 e2e + axe, dark and light
FOGLINE_WEB_URL=http://127.0.0.1:4173 npm run test:integration                 # real-API smoke
```

The Rust tests expect Postgres on port 5433 (see `api/.cargo/config.toml`). The contract test checks that every path, method and status code the server routes matches `handoff/arch/openapi.yaml`. The integration smoke test signs in as the demo user against a real API, walks every screen, starts a simulated match and checks that Live picks it up.

To host it somewhere you can reach from your phone, see [DEPLOY_AWS.md](DEPLOY_AWS.md). That's optional, and Fogline is happiest on the machine you play on.

## Known gaps

- It has only ever been fed by its own simulator and hand-written GSI packets. I haven't recorded a real Dota match with it yet, so expect a few surprises in the parser the first time a real client talks to it.
- The Docker images have never been built. The machine Fogline was built on had no Docker daemon. `docker compose config` validates, and the first `docker compose up --build` will be their first real run.
- If the final write at match end fails, the match stays marked live in the database with no in-memory state until the server restarts (`api/server/src/ingest.rs:401`).
- `/api/auth/login` isn't covered by the Origin check, so a login CSRF is possible. Fixing it means adding a 403 to login in the OpenAPI spec.
- If password hashing ever fails, the dummy hash used for unknown emails falls back to an empty one, which would make "no such user" measurably faster (`api/server/src/auth.rs:65`).
- In Docker Compose the API trusts one proxy hop for the login rate limit but is also published directly on 7340, so a local client could spoof `X-Forwarded-For`. The rate limiter is also in memory, per process.
- Live state is in memory, so a hosted deployment has to run exactly one API task.
- On Live, an item bought exactly on your median shows a down arrow next to "0:00 on time".
- No replay (.dem) parsing, no ability or skill-build analysis (the data is stored, not analyzed), no spectator mode and no in-game overlay. Those were left out of v1 on purpose.
- Fogline ships no Valve art. Heroes are shown as names with a generated monogram. Dota 2 is a trademark of Valve Corporation, and this project isn't affiliated with Valve.

## License

MIT. See [LICENSE](LICENSE).
