# Shiftloom

Shiftloom schedules hourly teams from expected demand, entirely in the browser. It forecasts traffic from sales history, turns that into people needed per role per half-hour, builds a compliant week, then lets a manager fix it on a drag-and-drop board while every labor rule re-checks live. It's an open-source alternative inspired by AI workforce-management platforms for hourly workers, the category that forecasts store traffic and builds the schedule from it.

![Schedule board](docs/screenshots/schedule-light.png)

## Why

It's Thursday night, next week's schedule is due, and the manager is copying last week's grid and guessing whether the farmers market means a Saturday rush. I wanted a scheduler that starts from demand, explains every shift it makes, and still lets a person overrule it.

## What it does

The forecast works per 30-minute slot from 8 weeks of history, using exponential weighting with a trend and an 80% band. Add local events ("Farmers market +35%, Sat 8a–1p") or nudge a whole day, and staffing needs update immediately. The chart shows the raw history lines behind the forecast.

Editable labor standards turn demand into staffing: transactions one barista handles per 30 minutes, plus floor minimums per role.

Auto-schedule runs a greedy, two-pass scheduler. It fills the busiest days first, respects training, availability, weekly maximums and rest between shifts, trims over-staffed edges and spends the freed hours on gaps. Each shift it creates says why it exists and who was passed over: "Fills 14 short half-hours of shift lead from 2p… Passed over: Maya (off Sat), Diego (already on)".

On the board, drag a shift to move it, drag its edges to resize, drag vertically to give it to someone else, or drag on an empty row to draw one. Click a red coverage cell to fill that window. On the keyboard, arrow keys move, resize and reassign shifts, `A` auto-schedules, `F` fills gaps, `[ ]` change the day and `?` lists everything.

Rules are checked live: availability, role training, double-booking, clopening (rest < 10h), min/max shift length, meal breaks, weekly limits, overtime, and changes made after publishing (predictability pay). Thresholds are settings you can match to your city's fair-workweek law.

Publishing the week makes the Rust server snapshot it and serves a subscribable **iCal feed per employee**. Exports are CSV and iCal.

Forecasting, scheduling and rule checks are pure TypeScript in the browser. Edits never wait on the network, undo/redo covers everything, and it works offline. The optional server adds sync, publishing and calendar feeds.

![Forecast](docs/screenshots/forecast.png)

![Dark mode](docs/screenshots/schedule-dark.png)

## Running it

### Docker

```bash
cp .env.example .env        # optional
docker compose up --build
```

Open **http://localhost:8090**. The web container (nginx) serves it and proxies `/api` to the Rust service. SQLite lives in the `shiftloom-data` volume.

### Without Docker

```bash
# API (Rust 1.88+)
cd server
cargo run                   # http://localhost:8080, creates data/shiftloom.db

# Web (Node 20+)
cd web
npm install
npm run dev                 # http://localhost:5173, proxies /api to :8080
```

The web app also runs with no server. It keeps the workspace in `localStorage` and shows "Saved on this device".

The demo is a fictional bakery café ("Juniper St. Bakehouse") with 13 staff and 8 weeks of generated point-of-sale history that's identical on every run. "Restore sample data" on the Rules page resets it.

## How it's built

```
web/  Svelte 5 (runes) + TypeScript + Tailwind CSS 4, built with Vite
  src/lib/engine/   pure functions: seed data, forecast, coverage, rules, scheduler (+ Vitest)
  src/lib/workspace.svelte.ts   one reactive store: document, derived metrics, undo, sync
  src/lib/components, views     board, inspector, forecast chart, team editor, rules
server/  Rust: Axum + Tokio + sqlx (SQLite)
  GET  /api/health
  GET  /api/workspaces/{id}                  latest document + version
  PUT  /api/workspaces/{id}                  save with optimistic concurrency (409 on stale version)
  POST /api/workspaces/{id}/publish          snapshot the week
  GET  /api/workspaces/{id}/publications     publish history
  GET  /api/workspaces/{id}/feeds/{emp}.ics  RFC 5545 calendar of one person's published shifts
```

The server stores the workspace document as-is, validating only its structure (dates, shift times, references). Labor rules are advisory and run client-side, so a manager can save a draft that still has warnings.

## Tests

```bash
cd web && npm run check && npm test && npm run build
cd server && cargo test && cargo clippy --all-targets -- -D warnings
```

## Known gaps

Planned next:

- Multiple locations and a manager/employee login
- Shift swaps and open-shift claiming from the calendar feed
- A constraint solver (CP-SAT via WASM) as an alternative to the greedy scheduler
- Importing real POS history from CSV

## License

MIT. Shiftloom is independent and isn't affiliated with any workforce-management vendor.
