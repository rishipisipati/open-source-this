# Plumbline — brief (lead, frozen)

An open-source alternative inspired by **computer-based certification testing platforms**
(the exam-development + delivery + psychometrics tools a credentialing body runs).
Never use any vendor's name, logo, copy or assets in code, UI or docs.

## Who uses it
A small credentialing team (exam program manager, 2–5 item reviewers/psychometric-minded staff)
running ONE professional certification program (seed: "Certified Cloud Operations Associate",
fictional). Candidates sit exams in a browser via a one-time access code.

## Core experience (what users pay the incumbent for)
1. **Item bank**: write/review single-best-answer MCQ items tagged by content domain and
   cognitive level; workflow draft → in_review → approved → retired; "enemy" items that must
   never appear on the same form; historical stats (p-value, point-biserial, exposure).
2. **Form assembly against a blueprint**: build a fixed-length exam form that hits domain weights,
   a difficulty band and reliability target, avoids enemy pairs and over-exposed items; set cut score.
3. **Scheduling sittings**: dated windows with seat capacity, a published form, registered candidates
   (with optional extended-time accommodation), each getting an access code.
4. **Delivery**: a timed, distraction-free in-browser test player (flag for review, review grid, submit).
5. **Results & item analysis**: score distribution, pass rate, KR-20, SEM, per-item p / r_pb /
   distractor analysis (upper vs lower 27%), automatic flags, send flagged item back to review.

## Better than the incumbent (the pitch)
1. **Live, explainable assembly**: the unsaved form draft is evaluated server-side on every change
   (~150 ms debounce): blueprint coverage, projected KR-20, expected mean score, projected pass rate
   at the current cut, enemy/exposure/status violations. Deterministic **auto-fill** shows WHY each
   item was chosen. No waiting weeks for a psychometrician's report.
2. **Every number has a receipt**: click any statistic (KR-20, SEM, p, r_pb, pass rate, a flag) to see
   formula, inputs and the result — "explain" panels backed by the API.
3. **You own the bank**: self-hosted, plain Postgres schema, no per-seat delivery fees, content never
   leaves your infra. Keyboard-first for reviewers (j/k, a/x to add/remove, / to search).

## Name
**Plumbline** (slug `plumbline`) — a plumb line shows what is true and level; exams should too.

## Screens (5 + sign-in)
1. **Items** — filterable table (domain, level, status, search) + side drawer editor (stem, 4 options,
   key, rationale, domain, level, enemies, status transition with comment), stats strip per item.
2. **Form builder** (SIGNATURE) — left: form picker + bank list with filters; centre: form items grouped
   by domain (drag-and-drop from bank, reorder, keyboard a/x); right: live evaluation panel
   (blueprint bars target vs actual, difficulty histogram, projected KR-20 gauge, cut-score slider with
   projected pass rate, violations list) + "Auto-fill" + "Publish" (locks form, immutable afterwards).
3. **Sittings** — list/agenda of sittings (upcoming/past), detail: form, window, seats used/capacity,
   candidate roster with access codes and attempt status, add/remove candidate, "Simulate N candidates"
   (demo: deterministic simulator answers the form so results exist).
4. **Candidate player** (/take) — enter access code → instructions → one item per screen, timer,
   flag, review grid, submit → "submitted" screen (no score shown to candidate; configurable later).
5. **Results** — pick a published form: KPI strip (n, mean, SD, KR-20, SEM, pass rate), score histogram
   with cut line, item analysis table with flags, item detail with distractor analysis; "Send to
   review" action on a flagged item. Explain panels on every stat.

## Domain rules (all in Rust, ONE module `engine`)
- p = proportion correct; r_pb = point-biserial of item vs rest-score (corrected); KR-20 standard;
  SEM = SD·sqrt(1−KR20). Upper/lower groups = top/bottom 27% by total score.
- Flags: p < 0.30 (too hard), p > 0.95 (too easy), r_pb < 0.10 (weak), r_pb < 0 (negative — key check),
  a distractor chosen by < 2% (non-functioning), a distractor with positive r_pb (possible miskey).
- Projected draft stats use each item's bank stats (p, r_pb; items without history use domain priors
  marked "estimated"): expected mean = Σp; projected variance via item SDs and r_pb (document the
  approximation in an explain trace); projected pass rate from a normal approximation at the cut.
- Auto-fill: deterministic greedy over approved, non-retired, non-overexposed items: fill each domain to
  its quota, prefer highest r_pb within the target p band [0.40, 0.85], skip enemies; returns a
  reason string per pick. Same input → same output.
- Simulator: seeded ChaCha RNG; candidate ability ~ N(0,1), item difficulty derived from p; Rasch-style
  response probability; distractor choice weighted by seeded attractiveness. Used by seed + simulate.
- Scoring: number correct; pass if score ≥ cut. Attempts are graded server-side only; keys never
  leave the server to the player.

## Seed data (realistic, deterministic)
Program with 5 domains (e.g. Provisioning 20%, Networking 20%, Security & IAM 25%, Monitoring &
Incident Response 20%, Cost & Governance 15%), 3 cognitive levels, ~240 items with plausible stems
and distractors (generated from templates is fine, but read naturally), ~10 enemy pairs, 2 published
forms (60 items, cut ~42) with 2 past sittings of ~400 simulated candidates each, 1 draft form,
1 upcoming sitting with 12 registered candidates (one with 1.5× time). Demo admin
`admin@plumbline.dev` / documented password in .env.example; demo access code printed in README.

## SCOPE BOX (hard caps)
- ≤ 40 API endpoints (ceiling, not target; expect ~28). 5 screens + sign-in. ONE signature
  interaction: the live form builder (drag-and-drop + server evaluation + auto-fill).
- Domain logic only in the Rust API (`engine` module). Frontend never recomputes stats; it calls
  `/forms/evaluate` (debounced ~150 ms) and analysis endpoints.
- OUT of scope: test-centre networks, remote/webcam proctoring, biometrics, ID checks, payments and
  registration fees, credential/badge issuing, CAT/IRT calibration, item types other than single-best
  MCQ, media in items, translations, imports/exports, user management / roles UI (seeded staff users,
  one staff role), multi-program / multi-tenancy, email sending, candidate-facing score reports.

## Stack
Rust (Axum + Tokio, sqlx/Postgres) · Svelte 5 runes + TS strict + Tailwind 4 (Vite) · docker compose ·
AWS deploy docs. Auth: users table + argon2id + server-side sessions (HttpOnly cookie). Candidates:
access code → separate attempt session cookie scoped to /api/delivery.
