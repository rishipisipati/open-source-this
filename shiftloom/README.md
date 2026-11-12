# Shiftloom

**Demand-driven shift scheduling for hourly teams. Open source, local-first, explainable.**

Shiftloom is an open-source alternative inspired by AI workforce-management platforms for hourly
workers (the category that forecasts store traffic, turns it into staffing needs and builds the
schedule). It does the whole loop in the browser: forecast demand from sales history, convert it
into people needed per role per half-hour, auto-build a compliant week, then let a manager fix it
by hand on a drag-and-drop board while every labor rule re-checks live.

![Schedule board](docs/screenshots/schedule-light.png)

## What you can do

- **Forecast** demand per 30-minute slot from 8 weeks of history (exponentially weighted, with trend and an 80% band). Add local events ("Farmers market +35%, Sat 8a–1p") or nudge a whole day; staffing needs update instantly.
- **Convert demand to staffing** with editable labor standards (transactions one barista handles per 30 min, floor minimums per role).
- **Auto-schedule** the week. A greedy, two-pass scheduler fills the busiest days first, respects training, availability, weekly maximums and rest between shifts, trims over-staffed edges and spends the freed hours on gaps.
- **Edit on the board**: drag to move, drag edges to resize, drag vertically to hand a shift to someone else, drag on an empty row to draw a new one. Red coverage cells are buttons: click one to fill that window.
- **See every rule live**: availability, role training, double-booking, clopening (rest < 10h), min/max shift length, meal breaks, weekly limits, overtime, and changes made after publishing (predictability pay).
- **Publish** the week. The Rust server snapshots it and serves a subscribable **iCal feed per employee**.

![Forecast](docs/screenshots/forecast.png)

## Why it's better than the closed tools it's inspired by

1. **Explainable by default.** Every auto-scheduled shift says why it exists and who was passed over ("Fills 14 short half-hours of shift lead from 2p… Passed over: Maya (off Sat), Diego (already on)"). The forecast shows the raw history lines it was built from.
2. **Local-first and instant.** Forecasting, scheduling and rule checks are pure TypeScript running in the browser: no round trip on any edit, full undo/redo, works offline. The server is optional and only adds sync, publishing and calendar feeds.
3. **Keyboard-first and open.** Arrow keys move/resize/reassign shifts, `A` auto-schedules, `F` fills gaps, `[ ]` change day, `?` lists everything. Rule thresholds are plain settings you can match to your city's fair-workweek law, and exports are plain CSV and iCal.

![Dark mode](docs/screenshots/schedule-dark.png)

## Run it

### Docker (everything)

```bash
cp .env.example .env        # optional
docker compose up --build
```

Open **http://localhost:8090**. The web container (nginx) serves the app and proxies `/api` to the Rust service; SQLite lives in the `shiftloom-data` volume.

### Native development

```bash
# API (Rust 1.88+)
cd server
cargo run                   # http://localhost:8080, creates data/shiftloom.db

# Web (Node 20+)
cd web
npm install
npm run dev                 # http://localhost:5173, proxies /api to :8080
```

The web app also runs with no server at all: it keeps the workspace in `localStorage` and shows "Saved on this device".

### Checks

```bash
cd web && npm run check && npm test && npm run build
cd server && cargo test && cargo clippy --all-targets -- -D warnings
```

## Architecture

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

The server stores the workspace document verbatim and validates only its structure (dates, shift
times, references). Labor rules are advisory and run client-side, so managers can save a draft that
still has warnings.

## Sample data

The demo is a fictional bakery café ("Juniper St. Bakehouse") with 13 staff and 8 weeks of
generated, deterministic point-of-sale history. "Restore sample data" on the Rules page resets it.

## Roadmap

- Multiple locations and a manager/employee login
- Shift swaps and open-shift claiming from the calendar feed
- A constraint solver (CP-SAT via WASM) as an alternative to the greedy scheduler
- Import real POS history from CSV

## License

MIT. Shiftloom is an independent project and is not affiliated with any workforce-management vendor.
