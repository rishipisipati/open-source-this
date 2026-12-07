# Porchlight

Porchlight is a self-hosted tool for vacation-rental hosts: one timeline for every listing, one inbox for every guest, and channel sync over plain iCalendar. It's an open-source alternative inspired by short-term-rental property management software, with keyboard shortcuts for everything and no per-listing fees.

![Multi-calendar](docs/screenshots/calendar.png)

## Why

Hosts pay monthly, per listing, for a multi-calendar that shows every property at once, a guest inbox with saved replies, and channel sync so Airbnb, Vrbo and Booking.com never double-book. The pain shows up on a Saturday morning when two guests arrive at the same cabin. Porchlight covers that core loop and catches the clash while you're still dragging.

## What it does

The calendar is a timeline. Every listing is a row, and every stay is a bar that starts and ends at mid-day, the way check-in and check-out really work. Drag across empty nights to book, drag a stay to move it (even to another listing), or drag its edges to change the dates. A ghost bar shows the new dates and turns red before you drop if they overlap another stay or the listing is too small. Same-day turnovers get a marker and are still allowed. Along the top you get KPIs (occupancy, arrivals, departures, turnovers, booked revenue, ADR), a per-day occupancy heat strip, channel filters and guest search.

If dates clash when you're creating a stay, the drawer suggests a way out, such as *"Next open: Wed, Jan 27"* or *"SLT is free"*. The server enforces the same overlap and guest-capacity rules, so a double-booking returns `409` along with the stay it conflicts with.

![Conflict-aware booking drawer](docs/screenshots/new-stay-conflict.png)

The inbox groups conversations by stay and filters them by Unread, Arriving or In-house. Templates take variables like `{{first_name}}`, `{{wifi}}` and `{{checkin_date}}`, and a **live preview** highlights the values that will be filled in. An unknown variable is caught before you send. You can leave internal notes, and a side panel shows the stay's details.

![Inbox with template preview](docs/screenshots/inbox.png)

For channel sync, every listing publishes an RFC 5545 `.ics` feed that never includes guest names. You import other channels' feeds by pasting the text or picking a file. Re-imports are matched by UID, and clashing events are reported to you instead of being silently overwritten. Because it's plain iCal, there are no partner-API keys to manage.

Every action has a shortcut, and `?` lists them. Move a selected stay with `← →`, extend it with `⇧→`, send it to another listing with `↑ ↓`, reply with `R` and pick a template with `⌘J`. Moves show up immediately and roll back if the server rejects them, and deletes can be undone.

Your reservations live in a SQLite file you own, and the Rust API is small enough to read in an afternoon.

## Running it

```bash
./start.sh
# ✓ Porchlight is running at http://localhost:3002   (first free port from 3000)
```

`./start.sh` finds the first free local port, runs `docker compose up --build -d` and prints the URL. To pin a port, run `WEB_PORT=8088 ./start.sh`. A plain `docker compose up --build` works too: Docker picks a random free port, and `docker compose port web 80` tells you which. The API is never published to your machine. It stays on the internal Docker network behind nginx, so it can't clash with anything else you're running.

On first boot it seeds six demo listings with about 80 stays and some live conversations (set `SEED_DEMO=false` for a clean install). Data persists in the `porchlight-data` volume.

### Without Docker

```bash
# API (http://localhost:8080)
cd backend && cargo run

# Web (http://localhost:5173, proxies /api and /ical to :8080)
cd frontend && npm install && npm run dev
```

## How it's built

| Piece | Tech |
|---|---|
| Web | Svelte 5 (runes) · TypeScript · Tailwind CSS 4 · Vite. Fonts are bundled via @fontsource (Fraunces, Inter Tight, JetBrains Mono) |
| API | Rust · Axum 0.8 · Tokio · sqlx + SQLite |
| Runtime | Docker Compose: nginx serves the SPA and proxies `/api` and `/ical` to the API container |

### API

| Method | Path | Notes |
|---|---|---|
| GET | `/api/health` | liveness |
| GET | `/api/bootstrap` | listings, stays, templates, thread summaries |
| POST | `/api/reservations` | `422 {error, field}` on invalid input, `409 {error, conflict}` on overlap |
| PATCH / DELETE | `/api/reservations/{id}` | partial update with the same validation |
| GET / POST | `/api/reservations/{id}/messages` | `direction`: `out` · `in` · `note` |
| POST | `/api/reservations/{id}/read` | mark a thread read |
| POST | `/api/properties/{id}/ical-import` | `{ ics, channel }` → `{ imported, updated, conflicts }` |
| GET | `/ical/{token}.ics` | public availability feed for channels |

## Tests

Run `cargo test`, `cargo clippy --all-targets -- -D warnings`, `npm run check` and `npm run build`.

## Known gaps

- Messages are stored but not delivered. The next step is an outbound webhook (SMTP or Twilio) plus inbound email parsing.
- iCal import takes pasted text or a file. Scheduled URL polling (with `reqwest`) is next.
- There's no auth yet, so put it behind your own reverse proxy, SSO or Tailscale for now. The export feed tokens are unguessable.
- Possible later additions: dynamic pricing, cleaning-task assignment and multi-user roles.

## License

MIT. Porchlight is an independent project and isn't affiliated with any property-management vendor or booking channel.
