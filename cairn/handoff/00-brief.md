# Cairn: brief (lead)

An open-source, self-hosted **K–6 math screener and progress monitor**, inspired by the
category of computer-adaptive K-12 assessment suites. Never use any company's name, logos,
copy, score names or item content. Our scale is the **Cairn Scale (CS)**, and our tiers are
**On Track / Watch / Support / Intensive**.

## Core experience (what schools pay for in this category)
1. **Universal screening** three times a year (fall, winter and spring windows). Each student takes a ~15–20 minute
   adaptive test. Item difficulty adapts to each answer, so every student gets a precise score.
2. **Tiering**: scores are placed into benchmark bands so the team sees who needs help (MTSS tiers).
3. **Progress monitoring**: students in support take short weekly probes. Teachers set a goal,
   see an aim line against a trend line and decide whether to keep, intensify or exit the intervention.
4. **Class and school dashboards** for data meetings.

## Why Cairn is better
1. **Explainable adaptive engine.** It uses an open Rasch (1PL IRT) model. Every test has a replayable *ability
   trace*: per item, why it was chosen (max Fisher information at the current θ), the estimate and the
   standard error after each answer, and why the test stopped. Nothing is a black box.
2. **Open, generated item bank.** Items are produced by code from parameterised templates
   (number sense, operations, fractions, measurement, ratio) with documented difficulty. Districts
   can read, extend and recalibrate it. No licensing.
3. **Local norms and transparent rules.** Percentiles come from your own district's data. Tier cut
   scores and the progress-monitoring decision rule (4-point rule plus a slope comparison) are visible and
   editable. Every recommendation says which rule fired.
4. Self-hosted: student data never leaves the district.

## Original name
**Cairn**: stacked stones that mark a trail. Each test is a stone, and growth is the path.

## Domain (all logic lives in the Rust API)
- Rasch model: P(correct | θ, b) = 1 / (1 + e^-(θ-b)). Each item has difficulty b (logits), a domain,
  a grade band, a template id, a stem, 4 choices and an answer index.
- CAT: start at θ0 from the grade prior (or the last score). Select the unadministered item with max information
  near θ, with randomesque exposure control (pick at random from the top 5) and domain balancing
  (round-robin across 4–5 domains). Estimate with EAP (normal prior N(grade mean, 1), quadrature 61 points).
  Stop when SE < 0.30, or after 30 items (screening) or 12 items (probe). Minimum 10 items for screening and 6 for a probe.
- Cairn Scale: CS = round(500 + 100·θ), clamped to 100–900. Grade-level expectations are documented.
- Local norms: percentile rank of the student's CS within the same grade and window (district data).
- Tiers: per grade and window cut scores on percentile (defaults: ≥40 On Track, 25–39 Watch,
  10–24 Support, <10 Intensive). Editable in Settings.
- Progress monitoring: goal = target CS by an end date; aim line from the baseline. Trend = OLS slope
  over the latest probes (≥ 6 points needed). Decision rule: if the last 4 points are all below the aim line → "Intensify"; if
  all above → "Raise goal / consider exit"; else compare the trend slope to the aim slope. The response states the rule that fired.
- Student simulator: generate a simulated test taker with a true θ for the demo. This seeds the data and powers
  "Simulate" on the test screen.

## SCOPE BOX (hard caps)
- ≤ 40 API endpoints (a ceiling; only what the screens need). 5 screens plus sign-in:
  1. **Class overview**: roster table with the latest CS, percentile, tier chip and growth sparkline; tier
     distribution bar; window switcher; filter by tier; keyboard row navigation.
  2. **Student**: growth chart (screenings and probes, aim line, trend line, intervention phase bands),
     the decision-rule card, the test history list, a goal editor and an intervention start/stop.
  3. **Test session (SIGNATURE)**: the student-facing adaptive test (big, calm, keyboard 1–4 and Enter)
     with a toggleable **Ability trace** panel for teachers. The θ estimate with a ±SE band narrows live per item,
     each step is annotated with the item's b, information and the reason it was picked, and there is a stop-reason banner.
     A "Simulate" control auto-answers using a simulated student of chosen true ability (step or
     run), so the demo works without typing. The finished test opens the result page with the replayable trace.
  4. **Item bank**: browse and filter items by domain, grade and difficulty; item preview; a difficulty histogram;
     per-item stats (times administered, p-value). Read-only, plus "generate more from template".
  5. **Settings**: screening windows, tier cut scores (live preview of how many students move tier,
     computed by the API), decision-rule parameters.
- Seed: 1 district, 2 schools, 6 classes (grades 2–5), ~140 students, fall and winter screenings complete
  (simulated with realistic growth), spring open, weekly probes for Support/Intensive students
  with interventions, ~800 generated items. Demo teacher plus admin.
- Frontend never re-implements CAT, scoring, norms or rules: it calls the API (debounce live
  previews by ~150 ms).
- OUT of scope: SIS/rostering import, CSV/PDF exports, parent portal, reading/early literacy tests,
  multi-tenancy, user management UI (demo users seeded), standards alignment reports, item
  authoring UI beyond "generate from template", recalibration jobs (documented as next).

## UX bar
Distinctive and calm (it is used by children), keyboard-first for teachers, with good empty states and
dark mode. The test screen must feel focused: one item, big type, no clutter.
