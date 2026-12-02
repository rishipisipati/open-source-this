# Seedline — brief

An open-source alternative inspired by **TikTok Shop affiliate-automation platforms** (creator outreach,
sample requests, creator CRM, GMV tracking). Never use any vendor's name, logo, copy or assets.
Do not call it a TikTok product; say "social-commerce affiliate programs (e.g. TikTok Shop-style)".

## The job users pay for
A brand selling through a social-commerce shop runs an affiliate program: it invites creators to
promote products for commission, creators request free product **samples**, the brand approves or
rejects each request, ships the sample, and hopes the creator posts videos that drive **GMV**.
Paid tools automate three things: bulk outreach to creators, sample-request triage (auto-approve by
criteria), and a CRM/analytics view of which creators actually sell. The pain: samples are expensive,
most creators never post, and approval criteria are guesswork.

## Core experience (one sentence)
A brand manager triages sample requests with keyboard speed, tunes auto-approve rules while seeing
exactly what each rule change *would have done* over the last 90 days, and sees per-creator ROI
(sample + shipping cost + commission vs attributed GMV).

## Better than the paid tools
1. **Explainable rules with replay.** Auto-approve rules are versioned data. Every verdict shows which
   conditions passed/failed with the creator's actual values. Editing a draft rule replays it against
   the last 90 days of real requests live: approved count, sample spend, attributed GMV, ROI, and the
   list of creators whose verdict would flip (incl. "rejected but would have sold").
2. **Honest per-creator ROI.** Cost = sample COGS + shipping + commission paid; value = attributed GMV
   from orders on that creator's videos. Payback days and "posted?" rate per creator and per tier.
3. **Own your data, no per-shop pricing.** Self-hosted, Postgres, MIT. Shop access is behind a
   `ShopAdapter` boundary; the shipped adapter is a deterministic **shop simulator** (no scraping,
   no unofficial automation of any platform).

## Name
**Seedline** (product seeding → line of creators). Tagline: "Affiliate ops you can explain."

## Domain model (brief)
- Product (sku, name, category, price_cents, cogs_cents, commission_bps, sample_stock)
- Creator (handle, display_name, followers, avg_views, categories[], tier derived from followers,
  gmv_30d_cents, posting_rate from history, tags, notes, stage)
- Stage pipeline: prospect → invited → accepted → sample_requested → sample_approved → shipped →
  posted → selling (or declined / rejected / ghosted)
- SampleRequest (creator, product, requested_at, status pending/approved/rejected/shipped,
  decided_by rule-version or user, verdict trace JSON, shipping_cents)
- Video (creator, product, posted_at, views) and Order (video, product, qty, gmv_cents, commission_cents)
- Rule (versioned): ordered conditions on creator/product fields (followers ≥, gmv_30d ≥, avg_views ≥,
  category match, posting_rate ≥, open_samples ≤, est. ROI ≥, product stock ≥), action
  auto_approve / auto_reject / send_to_review; first-match-wins ordered rule list.
- Campaign (outreach): audience filter + message template with {{variables}}, daily cap, status;
  messages go to an Outbox handled by the adapter (simulator decides accept/decline).
- Money is integer cents; rates are basis points. All money math in Rust.

## Simulator (built into the API)
Deterministic from a seed. Seed data: 1 shop, 12 products in 3 categories, ~400 creators across tiers
(nano/micro/mid/macro), 120 days of history: invites, ~900 sample requests, videos, orders.
`POST /sim/advance {days}` ticks the world: new requests arrive, shipped samples turn into videos
(probability by creator posting_rate), videos produce orders. The demo must feel alive.

## Screens (5 + sign-in)
1. **Overview** — KPI row (GMV 30d, sample spend, ROI, posted rate), funnel by stage, GMV-by-day chart,
   top/bottom creators by ROI, "Advance simulator 1 day" button.
2. **Requests** (triage inbox) — pending queue, j/k to move, a/r to approve/reject, each item shows
   creator stats + rule verdict trace; bulk select; filters.
3. **Rules** (SIGNATURE) — ordered rule list editor (drag to reorder conditions/rules, inline edit),
   right pane: live replay over last 90 days (debounced ~150 ms server call): totals before vs after,
   ROI delta, flip list with per-creator explanations. Publish creates a new version; history list.
4. **Creators** — CRM table (sort/filter by tier, stage, category, ROI), creator drawer: stats,
   stage timeline, requests, videos, orders, ROI breakdown, notes/tags.
5. **Outreach** — campaigns list + composer: audience filter with live count, template with variable
   preview for a sample creator, daily cap, launch/pause; outbox status per campaign.

## SCOPE BOX (hard caps)
- ≤ 40 API endpoints, only what the screens need (a ceiling, not a target). ≤ 5 screens + sign-in.
- ONE signature interaction: the rule editor with live 90-day replay.
- Domain logic (rule evaluation, replay, ROI/attribution, simulator) lives ONLY in the Rust API.
  The frontend calls the API for computed results; never re-implement rule evaluation in TS.
- Realistic seed data loaded by env flag (SEED_DEMO=true); demo admin documented in .env.example.
- Auth: single shop, users table, argon2id, server-side sessions in HttpOnly cookie. One role.
- OUT of scope: real platform API integrations (adapter trait only), creator discovery/scraping,
  CSV import/export, user management/invites, multi-shop/multi-tenancy, commission payouts or any
  money movement, AI-written messages, video analytics beyond views, email/DM delivery (outbox
  is simulated), mobile layouts beyond "doesn't break" at 1024px.

## Quality bar
Distinctive, keyboard-first UI (not a generic admin template), dark + light themes, four states
(empty/loading/error/success) per screen, ARIA. Tests: Rust happy+error path per endpoint,
Playwright e2e + axe per screen, integration smoke against the real API.
