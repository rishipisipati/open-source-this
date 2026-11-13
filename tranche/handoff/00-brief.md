# Tranche — brief

**Tranche** is an open-source, self-hostable cap table and round modeler — an open-source alternative inspired by the *equity management / cap table software* category. It is a portfolio project: it must look and feel like a product a senior engineer is proud to demo. Never use any vendor's name, logo, copy or assets.

## Core experience (what users pay for in this category)
Founders, finance leads and startup lawyers keep the company's ownership record in one place and answer "what happens if…" questions without a spreadsheet:
1. **Cap table** — stakeholders (founders, employees, investors), share classes (common, preferred series with liquidation preference, multiple, participation, cap), issuances (shares), option grants from an option pool (with vesting), and convertibles (SAFEs: post-money cap and/or discount). Fully-diluted and outstanding views, ownership % per stakeholder and per class.
2. **Round modeling (pro forma)** — model a priced round: pre-money valuation, new money (one or more investors), option-pool top-up (pre-money "shuffle" vs post-money), SAFE conversion. Show before/after ownership, price per share, dilution per stakeholder.
3. **Exit waterfall** — given an exit value, who gets what: liquidation preferences by seniority, participation (with cap), each preferred class choosing to convert to common when better. Users sweep the exit value to see payouts across a range.

## How Tranche is better (the 3 headline points)
1. **Show-your-work math.** Every computed number (price per share, a holder's FD %, a waterfall payout) is explainable: select it and a side panel shows the derivation step by step with the actual inputs. No black box; deterministic Rust engine shared by the round modeler and waterfall, unit-tested against hand-worked examples.
2. **Live, scrubbable modeling.** Round and exit modeling are instant and interactive: drag a pre-money or exit-value slider and the ownership donut/bars and the waterfall breakpoint chart update live (< 50 ms; the computation also runs client-side for immediacy and the API is the source of truth when a scenario is saved). The exit chart plots payout-per-holder across the whole exit-value range with the conversion breakpoints marked.
3. **Ledger, not a spreadsheet; open and portable.** The cap table is an append-only ledger of dated transactions (issue, grant, exercise, transfer, cancel, convert). Scrub a timeline to see the cap table "as of" any date. CSV import/export and a documented OpenAPI so it is extensible. Self-hosted with docker compose; your ownership data never leaves your infrastructure. Keyboard-first (command palette ⌘K, j/k navigation in tables, shortcut to add a transaction).

## Scope of the vertical slice (this run)
- One workspace containing one or more companies (seed: one realistic Series A company "Northwind Robotics" — fictional — with founders, ~12 employees with grants, a seed SAFE round converted, a Series Seed preferred, and an outstanding post-money SAFE; plus a second small pre-seed company).
- Screens: Company overview (cap table summary, ownership donut/stacked bar, key metrics), Cap table (by stakeholder / by class, outstanding vs fully diluted toggle, as-of timeline scrubber), Ledger (transactions list + add/edit transaction drawer with inline validation), Stakeholders (list + detail with holdings and vesting chart), Round modeler (scenarios: create, edit live, save, compare before/after), Exit waterfall (exit slider + breakpoint chart + per-holder table), "Explain" side panel available on computed numbers, ⌘K command palette, dark mode.
- Auth: keep it simple and honest for a self-hosted single team (e.g. a single admin login with a hashed password from env and a session cookie, or a bearer token) — Arch decides and documents it.
- Out of scope: issuing real securities, e-signatures, payments, 409A valuations, tax advice. Show a small footer note: "Modeling tool — not legal, tax or investment advice."

## Non-negotiables
- Distinctive, original visual identity (not a template). Data-dense but calm; great empty/loading/error states.
- Accessibility: visible labels, keyboard operable, ARIA per UX spec, axe-clean.
- Money/share math: integers for share counts, decimal (rust_decimal / string-encoded decimals in JSON) for prices and money — never floats in the API for money.

## Stack
Rust (Axum + Tokio, sqlx, Postgres) API · Svelte 5 (runes) + TS strict + Tailwind 4 (Vite) web · docker compose · AWS deploy docs. Layout: handoff/, api/, web/, docker-compose.yml, README.md, DEPLOY_AWS.md, LICENSE, docs/screenshots/.
