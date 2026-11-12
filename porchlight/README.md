# Porchlight

**An open-source alternative inspired by short-term-rental property management software.**
One timeline for every listing, one inbox for every guest, and channel sync over plain iCalendar. Self-hosted, keyboard-first, no per-listing fees.

![Multi-calendar](docs/screenshots/calendar.png)

## What it does

Vacation-rental hosts pay monthly, per listing, for three things: a **multi-calendar** that shows every property at once, a **unified guest inbox** with saved replies, and **channel sync** so Airbnb, Vrbo and Booking.com never double-book. Porchlight covers that core loop:

- **Multi-calendar timeline.** Every listing is a row and every stay is a bar that starts and ends at mid-day, the way check-in and check-out really work. Drag across empty nights to book, drag a stay to move it (even to another listing), or drag its edges to change dates. A live ghost shows the new dates and turns red before you drop if they overlap another stay or the listing is too small. Same-day turnovers get a marker. There are KPIs (occupancy, arrivals, departures, turnovers, booked revenue, ADR), a per-day occupancy heat strip, channel filters and guest search.
- **Unified inbox.** Conversations are grouped by stay and filterable by Unread, Arriving or In-house. Templates use variables such as `{{first_name}}`, `{{wifi}}` and `{{checkin_date}}`, and a **live preview** highlights the values that will be filled in. Unknown variables are caught before sending. You can leave internal notes, and a side panel shows the stay's context.
- **Open channel sync.** Every listing publishes an RFC 5545 `.ics` feed, which never contains guest names. You can import other channels' feeds by pasting text or picking a file. Re-imports are matched by UID, and events that clash are reported instead of being silently overwritten.

![Inbox with template preview](docs/screenshots/inbox.png)

## Where it improves on the incumbents

1. **Conflicts are caught before you commit.** Overlaps and guest-capacity limits are checked as you drag or type. When dates clash, the new-stay drawer offers fixes: *"Next open: Wed, Jan 27"* or *"SLT is free"*. The server enforces the same rules, so a double-booking returns `409` with the conflicting stay. Same-day turnovers are still allowed.
2. **Keyboard-first and fast.** Every action has a shortcut (`?` lists them all). You can move a selected stay with `← →`, extend it with `⇧→`, move it to another listing with `↑ ↓`, reply with `R` and pick a template with `⌘J`. Moves are optimistic and roll back if the server rejects them, and deletes can be undone.
3. **Open and self-hosted.** Your reservations live in a SQLite file you own. Channel sync uses the iCal standard, so there are no partner-API keys. One `docker compose up` runs everything, and the Rust API is small enough to read in an afternoon.

![Conflict-aware booking drawer](docs/screenshots/new-stay-conflict.png)

## Stack

| Piece | Tech |
|---|---|
| Web | Svelte 5 (runes) · TypeScript · Tailwind CSS 4 · Vite. Fonts are bundled via @fontsource (Fraunces, Inter Tight, JetBrains Mono) |
| API | Rust · Axum 0.8 · Tokio · sqlx + SQLite |
| Runtime | Docker Compose: nginx serves the SPA and proxies `/api` and `/ical` to the API container |

## Run it

```bash
./start.sh
# ✓ Porchlight is running at http://localhost:3002   (first free port from 3000)
```

`./start.sh` finds the first free local port, runs `docker compose up --build -d` and prints the URL. To pin a port, run `WEB_PORT=8088 ./start.sh`. A plain `docker compose up --build` also works: Docker picks a random free port, which `docker compose port web 80` shows. The API is never published to your machine. It stays on the internal Docker network behind nginx, so it can't clash with anything else you're running.

Six demo listings with about 80 stays and live conversations are seeded on first boot (`SEED_DEMO=false` for a clean install). Data persists in the `porchlight-data` volume.

### Native development

```bash
# API (http://localhost:8080)
cd backend && cargo run

# Web (http://localhost:5173, proxies /api and /ical to :8080)
cd frontend && npm install && npm run dev
```

Checks: `cargo test`, `cargo clippy --all-targets -- -D warnings`, `npm run check`, `npm run build`.

## API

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

## Roadmap / known gaps

- Messages are stored, not delivered. The next step is an outbound webhook (SMTP or Twilio) plus inbound email parsing.
- iCal import takes pasted text or a file. Scheduled URL polling (with `reqwest`) is next.
- There is no auth yet, so put it behind your own reverse proxy, SSO, or Tailscale for now. The export feed tokens are unguessable.
- Possible later additions: dynamic pricing, cleaning-task assignment and multi-user roles.

## License

MIT. Porchlight is an independent project and is not affiliated with any property-management vendor or booking channel.
