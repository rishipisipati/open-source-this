# Wayfold — brief

An open-source alternative inspired by **AI trip-planning & intent-driven travel search platforms for travel and
hospitality brands**. Never use any vendor's name, logo, copy or assets.

## Who / what they pay for
A travel brand (boutique hotel group, destination office, tour operator) embeds a planner so travelers say what
kind of trip they want ("slow food weekend, two of us love museums, one hates early starts") and get matching
stays and experiences from the brand's own inventory, assembled into a day-by-day plan the whole party can edit.
They pay for: intent-based search over their inventory, multi-stop itineraries, group planning, conversion.

## Core experience (the demo)
One trip in the **Planner**: an SVG map of the (fictional) city, the party's intent on the left, and a
**day timeline** at the bottom with one lane per day. Press **Fold** and the Rust solver builds a feasible
itinerary. Drag any stop between days or reorder it: within ~150 ms (debounced) the server re-evaluates the
UNSAVED layout and the UI shows travel legs on the map, arrival times, conflicts (closed on arrival, over budget,
too much walking, start earlier than a member's earliest start, pace exceeded) and per-member satisfaction bars.
Nothing saves until "Save plan" (or Cmd/Ctrl+S).

## Better than the closed products (README "better than" points)
1. **Explainable matching** — every ranked place shows its score as a breakdown (interest match per traveler,
   budget fit, distance from stay, rating) — deterministic, no black-box LLM, no per-search fees.
2. **Plans that are always checked** — opening hours, travel time between stops (haversine × mode speed),
   daily budget, pace and earliest-start rules are evaluated on every edit; the solver only proposes feasible plans
   and says which constraints it had to relax.
3. **Fair for groups** — each member has their own interest weights; the solver maximises the *least happy*
   member first (max-min), then the total, and shows each person's satisfaction.
Plus: self-hosted on your own inventory; traveler data never leaves your Postgres.

## Name
**Wayfold** (slug `wayfold`) — folding a city into a few good days.

## Domain model (sketch; Arch decides details)
- place: name, kind (stay | sight | food | activity | night), district, lat/lon, tags (≤5 from a fixed
  vocabulary of ~16: art, history, food, coffee, nature, beach, nightlife, music, family, shopping, design,
  views, wellness, markets, architecture, local), price_level 0–4 with typical cost (integer cents), duration
  minutes, rating (0–50 tenths), weekly opening hours.
- trip: title, start date, days (1–7), stay (a place of kind stay, optional), daily budget (cents),
  pace (relaxed 3 / balanced 4 / packed 6 stops a day), mode (walk | transit).
- member: name, colour index, interest weights per tag (0–3), earliest start time, max walking km/day.
- stop: trip, day index, position, place, optional pinned start time.
- Evaluation result: per day — legs (from, to, minutes, km), arrival/leave times, spend; conflicts
  (code, severity, stop, message); per-member satisfaction 0–100; totals.

## Domain logic lives in ONE place
The Rust API (`api/src/domain/`): scoring/ranking, travel-time model, evaluation, solver (deterministic greedy
insertion + 2-opt/relocate local search with a fixed iteration cap, seeded, < 300 ms for 7 days × 6 stops over
150 places). The frontend calls `POST /trips/{id}/evaluate` (draft layout in body, not saved) and
`POST /trips/{id}/solve` (returns a proposed layout, not saved); never re-implement scoring or timing in TS.

## SCOPE BOX (hard caps)
- ≤ 40 API endpoints total incl. template auth (aim for ~28: only what screens need).
- 5 screens + sign-in:
  1. **Trips** — list of trips (cards: title, dates, party avatars, # stops, conflicts badge), create trip modal.
  2. **Planner** (`/trips/:id`) — SIGNATURE: map + intent panel + draggable day timeline + live evaluation.
  3. **Discover** (`/trips/:id/discover` or a planner tab) — ranked places for the trip's party intent with
     filters (kind, district, tag, price), score breakdown popover, "Add to day N".
  4. **Party** (`/trips/:id/party`) — members and their interest weights (keyboard-adjustable 0–3 grid),
     earliest start, max walk; trip settings (budget, pace, mode, stay, dates).
  5. **Places** (`/places`) — the brand's inventory: table + edit drawer (hours, price, tags, coordinates),
     create place. (This is the brand's "catalog"; no import/export.)
- ONE signature interaction: drag-and-drop day timeline with live server evaluation drawn onto the SVG map.
- Map: an SVG map of the fictional city drawn from seed geometry (coastline polygon, district polygons, a few
  main roads) served by `GET /map` — no tile servers, no external map libraries, no API keys.
- Seed (deterministic): fictional coastal city "Port Calloway" (~12 km across), 8 districts, ~140 places with
  realistic hours/prices/tags, 3 trips (a couple's food weekend; a family 4-day trip with 4 members of
  conflicting interests; a 2-day packed design tour with a pre-existing conflict so the demo shows one).
- OUT of scope: real geocoding/routing APIs, bookings/payments/availability, LLM/free-text NLP (intent is
  structured chips + weights), imports/exports, sharing links/public pages, admin/user management,
  multi-tenancy, multiple cities, real-time collaboration, i18n.

## UI direction
Keyboard-first: `F` fold, `[`/`]` previous/next day, arrow keys move the focused stop within/between days
(keyboard alternative to drag), `Delete` removes, `Cmd/Ctrl+S` save, `/` focus filter on Discover. Calm,
editorial travel feel (paper map, ink lines, one warm accent); member colours on map legs and satisfaction.
Good empty states ("No stops yet — press F to fold a first draft").
