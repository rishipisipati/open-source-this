# Ullage — brief

*Ullage: the empty headroom in a tank — the volume you can still deliver into.*

An open-source alternative inspired by **fuel supply & dispatch software for fuel retailers/wholesalers** (the "rack-to-retail" category). Never use any vendor's name, logo, copy or assets.

## The core experience
A fuel supply planner for a regional c-store chain (~40 sites) or a small wholesaler runs a daily loop:
1. **See which tanks run dry when.** Each site has 2–4 underground tanks (regular, premium, diesel). Inventory readings (ATG-style) + a sales forecast give a projected **runout time** and a **reorder window** (deliver after there's room for a full compartment load, before stock hits the safety level).
2. **Decide where to buy.** Each product can be lifted at several **terminals** from several **suppliers** with daily **rack prices**. Landed cost = rack price + freight (distance-based carrier rate) + taxes (flat per-gallon). The best buy is the cheapest landed cost that the supplier contract still allows (allocation remaining).
3. **Build loads and dispatch them.** A tanker has compartments (e.g. 5 × 1,800 gal ≈ 9,000 gal). A load = terminal + supplier + compartment split → one or two sites. Loads are dragged onto **trucks/shifts on a timeline**. The planner sees instantly: will this delivery fit (ullage), does it arrive before runout, does the driver's shift exceed hours, what's the landed cost/gal.
4. **Track execution.** Loads move planned → dispatched → loaded → delivered; delivered loads update tank inventory.

What customers pay for: fewer runouts and retains, lower cost/gal (best buy), fewer planners per site, and carrier efficiency.

## Why the open-source version is better
1. **Explainable plans.** Every runout projection, best-buy choice and load warning has a "why" panel showing the arithmetic (readings, forecast rate, rack + freight + tax, allocation left). No black box.
2. **Built-in simulator.** A deterministic "day simulator" advances time in steps: tanks draw down by forecast with noise, rack prices move, deliveries land. Demo and train planners without live ATG feeds; same engine runs real data.
3. **Self-hosted, open data model.** Your price, contract and inventory data stay in your Postgres; a documented REST API instead of a closed portal.

## Signature interaction — the Dispatch Board
A horizontal timeline (today 04:00 → tomorrow 04:00, 15‑min snap) with one lane per truck. Unassigned **load cards** sit in a left tray (auto-suggested from the reorder windows). Drag a card onto a lane/time → the frontend calls `POST /api/plan/evaluate` (debounced ~150 ms during drag, final on drop) and shows inline: arrival time vs runout (green / amber / red), ullage fit per compartment, shift-hours bar, landed $/gal. Drop commits via `PATCH /api/loads/{id}`. Keyboard: select a card, arrow keys move by 15 min / lane, Enter to commit, Esc to cancel. A right drawer shows the "why" for the selected load.

## Screens (5 + sign-in)
1. **Sign-in.**
2. **Inventory** — grid/table of sites × products: current gallons, % full bar, hours to runout, reorder window; sort by urgency; sparkline of the last 48 h readings + forecast. Click → site drawer with tank chart (history + projection).
3. **Best Buy** — for a selected product + destination site: ranked table of terminal/supplier options with rack, freight, tax, landed cost, allocation remaining; small price-history chart per terminal (7 days).
4. **Dispatch Board** — the signature timeline above.
5. **Loads** — list of loads with status filter, keyboard-first status advance; load detail drawer (compartments, sites, cost breakdown, timeline of status changes).
6. **Simulator & Setup** — controls to step the simulated clock (+1 h / +6 h / reset seed), plus read-mostly lists of sites, terminals, trucks and today's rack prices (edit rack price inline).

## SCOPE BOX (hard caps)
- ≤ 40 API endpoints (ceiling; only what screens need). ≤ 5 screens + sign-in.
- ONE signature interaction: the Dispatch Board drag with live evaluation.
- **All domain logic in the Rust API** (runout projection, landed cost, best buy ranking, load evaluation, simulator). The frontend never re-implements it; it calls the API (debounce 150 ms).
- Numeric representation: gallons as integers; money as integer **micro-dollars per gallon** for prices (rack prices have 4 decimals) and integer cents for totals. No floats for money.
- Distances: straight-line (haversine) km × road factor 1.25 from seed coordinates; no map tiles, no routing API.
- Seed data: 1 org, ~24 sites in a fictional region (realistic city-like names, lat/lon), 3 products, 5 terminals, 4 suppliers with contracts/allocations, 6 trucks with compartments, 7 days of rack price history, 48 h of tank readings, a handful of planned/delivered loads. Deterministic seed (fixed RNG seed).
- Auth: single org; users table, argon2id, server-side sessions, HttpOnly cookie. Demo admin documented in .env.example.
- **OUT of scope:** imports/exports, ATG/EDI integrations, invoicing/payments, user management/admin UI, multi-tenancy, driver mobile app, real routing/maps, price feeds (OPIS etc.), taxes by jurisdiction, more entity types.

## Stack
Rust (Axum + Tokio, sqlx) · Svelte 5 runes + TS strict + Tailwind 4 (Vite) · Postgres 16 · docker compose · AWS deploy docs.
