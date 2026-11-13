# Tranche — Where the category is weak, and how each flow improves on it

Generic observations about the equity-management / cap-table category (no vendor named or copied). Each weakness maps to concrete, testable Tranche behaviors with the flow that delivers it.

## 1. Category weaknesses → Tranche answer

| # | Typical weakness | What users experience | Tranche answer | Flows | Acceptance check |
|---|---|---|---|---|---|
| W1 | **Spreadsheet-like opacity** — numbers appear with no derivation; exports are flattened values | "Why is my FD% 41.7 and not 42?" → email to counsel, rebuild in a spreadsheet | Every engine number is a `Num` that opens Explain with formula, substituted values, sources (ledger #seq, class terms, scenario inputs) and rounding residuals; copy as text/JSON for audit | F0.6, F13, all | Any KPI/cell → `e` → steps whose final value equals the displayed value to full precision |
| W2 | **Slow, batchy modeling** — scenario edits submit a form, wait, reload | Founders can't explore terms live in a negotiation | Client-side engine (same as server), recompute < 50 ms on every slider move; server is source of truth on save, with a mismatch tripwire | F10, F12 | Drag pre-money slider: results frame-synced; perf budget 50 ms p95 on seed company |
| W3 | **Buried waterfall math** — a single payout table at one exit value; conversion decisions invisible | Can't see where prefs stop mattering or when a class converts | Breakpoint chart across the whole value range with numbered, explainable breakpoints; per-holder chips "Takes preference / Converts / Participates"; jump-to-breakpoint chips | F12, F13 | Seed data shows ≥ 2 labelled breakpoints; each breakpoint's Explain shows the equation solved |
| W4 | **Pool shuffle & SAFE conversion as black magic** — pre-money pool top-up and post-money SAFE circularity hidden | Founders discover dilution after signing | Explicit Pre-money (shuffle) vs Post-money radio, callout quantifying who bears the top-up, per-SAFE row showing which term won (cap vs discount), Explain shows the simultaneous solve | F10, F13 | Toggling pool mode changes founders' Δ pp and the callout text updates |
| W5 | **Mutable records** — rows edited/deleted in place; history lost | Counsel can't reconstruct what changed | Append-only ledger: edit = void + corrected entry, voids require a reason, voided rows stay visible, dependency checks before void/edit | F5, F6.9, F6.10 | No "Delete" anywhere for transactions; history list on edited tx |
| W6 | **No time travel** — "as of" reports require support tickets or exports | Board/audit questions take days | Timeline scrubber with tick per transaction, `[`/`]` stepping, URL `asOf` deep link, live Δ chips while scrubbing | F4, F3 | `/captable?asOf=2024-12-31` reproduces exactly; scrub is live |
| W7 | **Impossible states allowed or vague errors** ("Invalid input") | Over-granted pools, exercising unvested options, cryptic failures | As-of-date-aware validation (authorized, pool available, vested, holdings) with exact, fix-oriented copy and links to Explain the limit; live impact preview before submit | F6 | Every error string in flows.md says what to change |
| W8 | **Mouse-only, deep menus** | Finance leads entering 30 grants click through wizards | ⌘K palette with every action, `n` + `1–7` type accelerators, `j/k` table nav, `⌘Enter` submit, "Add another" retaining stakeholder & date, sequence shortcuts `g x` | IA §2.3–2.4, F5, F6 | Grant options end-to-end with keyboard only in < 30 s |
| W9 | **Lock-in** — proprietary exports, no API, hosted-only | Switching costs, data residency concerns | Self-hosted (docker compose), documented OpenAPI, canonical CSV schema that round-trips (export → import into empty company reproduces the cap table), template download | F14, IA | Round-trip test: export seed ledger, import into new company, cap tables identical |
| W10 | **Painful onboarding/migration** — import fails whole file with one error | Hours of trial-and-error | Column mapping with auto-detect & synonyms, ambiguous date-format prompt, dry-run replay in date order with per-line errors (same copy as drawer), errors CSV download, atomic commit, undo import | F14.2 | A file with 3 bad rows shows 3 line-specific errors and imports nothing |
| W11 | **Poor accessibility** — charts as images, color-only status, inaccessible sliders | Screen reader users locked out of modeling | Every chart has `role="img"` summary + data-table alternative; sliders with `aria-valuetext`; debounced live-region result summaries; status never by color alone; axe-clean | F3, F4, F8, F10, F12, F13 | axe 0 violations on all routes; VoiceOver can complete F10 |
| W12 | **Dense but noisy UIs / weak empty states** | New companies see blank grids | Calm, data-dense layout; every empty state says why and offers the next action (issue founder shares, create pool, import) | F0.5, all | Fresh company: each nav item has a purposeful empty state |
| W13 | **Unshareable views** — filters/scenario state lost on reload | Can't send "look at this" links | All view state in URL (basis, view, asOf, filters, exit value, scenario, explain hash) | IA §2.2 | Copy URL → new tab reproduces exact view incl. Explain panel |
| W14 | **Scenario sprawl, no diff** | Comparing term sheets means two browser tabs | Duplicate + side-by-side compare with baseline deltas per stakeholder | F10, F11 | Compare 3 scenarios; deltas vs selected baseline |

## 2. Per-flow improvement notes

- **F1 Sign in** — honest self-hosted auth; setup-missing state tells the operator exactly which env var to set instead of a generic failure.
- **F2 Companies** — create company seeds Common + pool in one step so the first ledger entry is possible immediately.
- **F3 Overview** — KPIs are explainable; donut has an accessible legend table; empty state leads straight to "Issue founder shares".
- **F4 Cap table** — FD vs OS defined in-product; SAFEs shown as an opt-in labeled estimate (not silently mixed into FD); timeline scrubber replaces "as-of report" requests.
- **F5 Ledger** — filters as chips + URL; voided rows visible, not hidden; keyboard grid.
- **F6 Transaction drawer** — as-of-aware limits, live impact preview, fix-oriented copy, correction model preserving history, "Add another" for batch entry.
- **F7/F8 Stakeholders** — vesting chart with keyboard crosshair + monthly data table; grant actions (exercise/cancel) prefilled from the grant card.
- **F9 Share classes** — plain-language term summary generated from fields ("Paid first. Gets 1.0× back, then…") and a live preference-stack visual so counsel and founders read terms the same way.
- **F10 Round modeler** — live sliders, pool-shuffle callout, SAFE "which term won", infeasible-input explanation, unsaved-changes guard, server/client mismatch tripwire.
- **F11 Compare** — baseline-relative deltas, export.
- **F12 Exit waterfall** — whole-range breakpoint chart, conversion chips, expenses/debt netting, option-treatment toggle, jump-to-breakpoint chips.
- **F13 Explain** — nested sub-explanations, source links back into the ledger/inputs, copy as JSON for audit, live during drags.
- **F14 CSV** — canonical, documented, round-trippable schema; dry-run with line-level errors; atomic import with undo.

## 3. Guardrails (things we deliberately do NOT do)
- No "AI-estimated" numbers; every number is deterministic and explainable.
- No silent rounding: residuals are surfaced in Explain.
- No destructive deletes of ledger history.
- No vendor names, copy, or visual mimicry; footer disclaimer always visible: "Modeling tool — not legal, tax or investment advice."
