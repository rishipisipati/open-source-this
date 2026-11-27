# Switchyard — brief

An open-source alternative inspired by **customer-engagement / lifecycle-messaging platforms** (journey builders).
Self-hosted, one team, your data in your Postgres. Never use any vendor's name, logo, copy or assets.

## Core experience (what users pay for in this category)
Lifecycle marketers draw a **journey** on a canvas: an entry rule (segment + trigger event), then steps —
Message (email / SMS / push), Delay, Decision split (rule on profile attributes or events), Wait-for-event
(with timeout), Holdout (random % split), Exit. Profiles flow through it as events arrive. They pay for:
the visual journey builder, segmentation, personalised messages, delivery guardrails (frequency caps,
quiet hours) and per-step analytics.

## Why Switchyard is better (the README's "better than" points)
1. **Dry-run before you launch.** The canvas shows, live as you edit, exactly how many of your *real*
   profiles would enter, take each branch, get each message and be suppressed — replayed by the server
   engine over the last 14 days of real events (or the built-in simulator), debounced ~150 ms.
2. **Every outcome explains itself.** Pick any profile: a step-by-step trace says why they went left at a
   split ("plan = 'pro' ✓, sessions_7d = 2 < 3 ✗"), why a message was suppressed ("frequency cap 2/24h hit
   by 'Welcome #1' at 09:02") or deferred by quiet hours. Same trace for simulated and live runs.
3. **One honest engine, no per-profile pricing.** The same pure Rust step function powers simulation and the
   live runner, so preview == production. Versioned journeys (publish creates an immutable version);
   built-in holdout with uplift shown with its confidence interval instead of a bare percentage.

## SCOPE BOX (hard caps)
- ≤ 40 API endpoints total incl. the template's auth endpoints (a ceiling, not a target).
- 5 screens + sign-in:
  1. **Journeys** — list with status (draft / live / paused), version, entered/converted 7d, sparkline.
  2. **Journey canvas** (SIGNATURE) — drag nodes from a palette, connect ports, edit a node in a side
     drawer; a Simulation rail: source (real events last 14d | simulator with N profiles + seed), and
     every node/edge shows live counts (entered, branch %, sent, suppressed) with animated flow thickness.
     Publish (validates graph, creates version), pause/resume, version history (read-only view).
  3. **Segments** — rule builder (attribute comparisons, event-count-in-window, AND/OR one level of
     nesting) with live audience count + 10 sample profiles.
  4. **Messages** — templates per channel with `{{ first_name | default: "there" }}` personalisation,
     preview rendered BY THE API against a chosen profile; channel guardrails (frequency cap, quiet hours)
     on a small settings panel here.
  5. **Profiles** — searchable profile table; profile detail with attributes, recent events, journey
     memberships, outbox messages, and the explain-trace for a selected journey.
- ONE signature interaction: the canvas with live dry-run counts.
- Realistic seed: ~5,000 profiles (plan, country, timezone, signup date, sessions), ~120k events over 30
  days from a deterministic generator (signup, session_start, add_to_cart, purchase, plan_upgraded),
  4 journeys (Onboarding w/ holdout, Cart abandonment w/ wait-for-event, Trial→Pro upgrade, Win-back),
  6 segments, 10 templates, a populated outbox for the live journeys.
- Live runner: a tokio interval tick (e.g. 10 s) advances live enrollments with the same engine and
  writes deliveries to an **outbox** table (status queued/sent/suppressed + reason). Actual email/SMS/push
  providers are OUT (the outbox is the integration point; documented). Ingest: `POST /api/events`
  (authenticated with the session for the demo; batch of events) so it runs for real.
- Domain logic lives in ONE place: the Rust API (`api/src/domain/`): graph validation, segment
  evaluation, template rendering, the step engine, simulator, guardrails, holdout stats. The frontend
  calls the API for every computed result; never re-implement any of it in TypeScript.

## OUT of scope
Real email/SMS/push providers and webhooks, SDKs, CSV import/export, user/admin management, roles,
multi-tenancy/workspaces, A/B tests beyond a holdout, content cards / in-app messages, ML send-time
optimisation, drag-and-drop email designer (templates are text/markdown), localisation of content.

## UI direction
Keyboard-first: `n` new journey, canvas shortcuts (A add node, Del delete, ⌘Z/⌘⇧Z undo/redo, F fit,
Space+drag pan, arrows nudge), `/` search on tables. Strong empty states (empty canvas offers a
starter graph). Light + dark. Rail-yard metaphor kept subtle (tracks = edges, switches = splits).

## Stack
Rust (Axum + Tokio, sqlx, Postgres) · Svelte 5 runes + TS strict + Tailwind 4 (Vite) · docker compose ·
AWS deploy docs — all from the starter template (see TEMPLATE.md).
