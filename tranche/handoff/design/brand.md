# Tranche brand guide

Owner: Design. Tokens live in `web/src/tokens.css` (Tailwind 4 `@theme`); this file explains them. The reference screen is `handoff/design/mockup.html` (rendered as `mockup-light.png` / `mockup-dark.png`).

## 1. Concept: "Registry"

A *tranche* is a slice of something larger. A share register is the formal record of those slices: who holds what, since when, at what price. Tranche borrows the register's character without imitating its ornament: calm paper, ink you trust, figures that line up exactly, and a highlighter for the one number you are checking.

Three ideas drive every decision:

1. **Paper and ink.** Sage-tinted neutrals (register paper), a deep pine accent (ink), near-black text with a green bias. Nothing glossy; borders over shadows.
2. **Figures are first-class.** Every number is set in a fixed-width ledger face so columns align to the digit. Numbers are the product; type is chosen around them.
3. **Show the trace.** A brass highlighter colour (`trace`) is reserved for one job: marking values that take part in an open Explain derivation. When you see brass, you are looking at math you can audit.

### Logo

Wordmark "Tranche" in Bricolage Grotesque 650, tracking −0.025em, preceded by the mark: three stacked bars of decreasing width (20 / 15 / 10 px, 4 px tall, 2.5 px gap), each indented 5 px from the one above, at 100% / 75% / 50% accent opacity. It reads as slices of a whole and as a dilution step. Minimum size: mark 16 px wide. Mark alone serves as favicon (on `accent-soft` square at 16 px). Never outline it, rotate it, or add a gradient.

## 2. Voice

Tranche talks like a careful finance lead who also writes good software docs.

- **Plain and exact.** "Price per share" not "PPS". "Fully diluted" spelled out in headings; "FD" allowed in column headers.
- **Name what users recognize.** "Option pool", "post-money SAFE", "pre-money shuffle". Never internal names (`scenario_v2`, `engine`), except in the small engine-version meta in Explain.
- **Controls say what happens.** "Save scenario" → toast "Scenario saved". "Record transaction" → "Transaction recorded on 12 Nov 2026".
- **Errors say what's wrong and how to fix it.** "Shares must be a whole number. 1,250.5 has a fraction." Not "Invalid input". No apologies, no exclamation marks.
- **Honest about limits.** Footer on every page: "Modeling tool — not legal, tax or investment advice." Don't claim legal effect ("issued", "signed") for modeled rows; use "modeled", "pro forma", "as of".
- Sentence case everywhere except uppercase overline labels (`caps-label`).
- Dates: `12 Nov 2026` in UI, ISO `2026-11-12` in CSV/API.

## 3. Colour

All values in `tokens.css`. Neutrals are hue-biased toward the accent (green ~140°) so grey never looks unconsidered.

### Light (default)

| Token | Value | Use | Contrast |
|---|---|---|---|
| `bg` | #F3F5F2 | app canvas | — |
| `surface` | #FBFCFA | panels, table body | — |
| `surface-raised` | #FFFFFF | inputs, popovers, modals, Explain panel | — |
| `surface-sunken` | #E9EEE9 | table header, wells, slider track | — |
| `border` / `border-strong` | #D7DDD6 / #B9C2B8 | hairlines / inputs, totals rule | — |
| `text` | #14201C | primary ink | 15.3 on bg, 16.3 on surface |
| `text-muted` | #56635E | labels, secondary | 5.7 on bg, 6.1 on surface |
| `text-subtle` | #7B8782 | placeholders, disabled, em-dash "no value" | decorative only (3.6) |
| `accent` | #0D6B57 | primary buttons, active nav, slider fill, links | 5.9 on bg, 6.3 on surface |
| `accent-contrast` | #FFFFFF | text on accent | 6.45 on accent |
| `accent-soft` | #DCEDE6 | selected row, active nav background | — |
| `trace` / `trace-soft` / `trace-line` | #8A5A00 / #FBEFCF / #D9A63A | Explain highlighting only | trace 5.4 on bg |
| `success` | #1E7338 | gains, "+ pts" | 5.4 |
| `warning` | #8F5300 | vesting cliffs, stale scenario | 5.6 |
| `danger` | #B42318 | dilution "− pts", errors, destructive | 6.0 |
| `focus` | = accent | 2 px outline, 2 px offset | ≥3:1 vs bg |

### Dark

Not an inversion. Surfaces step *up* in lightness as they rise (`bg` #0E1412 → `surface` #141B19 → `surface-raised` #1B2421); accent lifts to #4FC9A6 with dark ink text on it (#04211A, 8.3:1). Text #E6ECE8 (15.6 on bg), muted #9AA8A2 (7.5), trace #E8B54A (9.9), danger #FF7A6B (7.3), success #5CCB7E (9.1), warning #F0A23B (8.8).

Theme switching: `data-theme="light" | "dark"` on `<html>` wins; with no attribute, `prefers-color-scheme` decides. The theme toggle cycles System → Light → Dark and persists to `localStorage` (`tranche.theme`).

### Rules

- Accent is for *action and selection*, never for data. Semantic colours are for *state*, never decoration.
- Gains/losses always carry a sign and a word or unit ("−12.63 pts"), never colour alone.
- `trace` is never used for anything except Explain. If a designer wants "yellow for attention", use `warning`.

## 4. Typography

| Role | Family | npm package | Where |
|---|---|---|---|
| Display | Bricolage Grotesque Variable (wght + opsz) | `@fontsource-variable/bricolage-grotesque` (import `/opsz.css`) | page titles, wordmark, empty-state headlines. Max one per view. |
| UI / body | Schibsted Grotesk Variable | `@fontsource-variable/schibsted-grotesk` | everything else: labels, body, buttons, table text |
| Figures | Spline Sans Mono Variable | `@fontsource-variable/spline-sans-mono` | every number in tables, inputs, charts, results, Explain; code/formulas |

Why: Bricolage has a slightly inky, humanist bite at large optical sizes that keeps the app from looking like a template, used sparingly. Schibsted is a sturdy news grotesk, compact at 13–14 px. Spline Sans Mono has fixed-width digits with open shapes (distinct 0/O, 1/l), so share counts align to the digit without the "terminal" feel of coding monos. Apply it with the `num` utility (also sets `tabular-nums lining-nums`).

Scale (14 px base, dense product): `2xs` 11 · `xs` 12 · `sm` 13 · `base` 14 · `md` 15 · `lg` 17 · `xl` 20 · `2xl` 24 · `3xl` 30 · `4xl` 38. Page title = display `2xl`–26 px/600, tracking −0.025em. Key result figures = `num` 18–20 px/500, tracking −0.03em (mono runs wide; tighten it at size). Overline labels = `caps-label` (11 px, 600, +0.06em, uppercase, `text-muted`). Weights: 400, 500, 600 only (700 for the wordmark is not needed; it's 650).

## 5. Number formatting

One formatting module (`web/src/lib/format.ts`) owns all of this; components never call `toFixed` themselves. Locale `en-US` for v1; never derive separators from the browser locale silently.

| Kind | Rule | Example |
|---|---|---|
| Share counts | integer, thousands separators, never decimals, never abbreviated in tables | `3,600,000` |
| Ownership % | 2 dp, `%` attached; totals exactly `100.00%` (largest-remainder rounding for display so columns sum) | `20.40%` |
| Change in ownership | percentage *points*, signed with true minus `−` (U+2212), 2 dp, unit `pts` | `−12.63 pts`, `+5.61 pts` |
| Money | currency symbol + thousands separators, 0 dp for valuations and amounts ≥ $1,000 that are whole; 2 dp otherwise | `$24,000,000`, `$1,512.50` |
| Price per share | 4 dp in UI; Explain shows the carried value (10 dp) with `…` | `$1.8133` / `1.8132826581…` |
| Compact money | only in secondary, space-constrained spots (chips, chart axes, investor sub-lists), 2 dp + M/K, full value in `title`/tooltip | `$6.00M` |
| Multiples | 1 dp + `×` | `1.0×` liquidation preference |
| Missing | em dash in `text-subtle`, never `0` or blank | `—` |
| Negative money | leading true minus, not parentheses | `−$250,000` |

- All numeric cells are right-aligned and set in `num`. Units follow the number in the same face.
- API values arrive as strings for decimals; format from the string (decimal library), never via JS `Number` for money.
- Inputs accept `24m`, `24,000,000`, `$24M`, `2.4e7`; they re-display canonically on blur.

## 6. Iconography

`@lucide/svelte`. Stroke 1.6 (set via `strokeWidth={1.6}`), size 16 in UI, 14 in dense tables, 20 only in empty states. Icons sit in `currentColor` and inherit `text-muted`; the active nav icon takes `accent`. Icons accompany labels; icon-only buttons need `aria-label` and a tooltip. Fixed icon vocabulary:

Overview `layout-dashboard` · Cap table `table` · Ledger `list` · Stakeholders `users` · Round modeler `sliders-horizontal` · Exit waterfall `chart-column-decreasing` · Explain `sigma` · Command palette `search` · Settings `settings` · Theme `moon`/`sun`/`monitor` · Add `plus` · Save `check` · Compare `columns-2` · As-of date `calendar-clock` · Import/Export `upload`/`download` · Warning `triangle-alert` · Info `info`.

## 7. Data visualization

- **Categorical palette** `viz-1…8` (pine, cobalt, brass, plum, vermilion, lagoon, moss, rose). Every colour is ≥3:1 against `surface` in both themes. Assign by stakeholder *in cap-table order* and keep the assignment stable across every view of a company (store index on the stakeholder; same holder = same colour on Overview, Round modeler and Waterfall). By-class views use the same palette in class seniority order.
- **More than 8 series:** show the top 7 by FD %, group the rest as "Other (n)" in `text-subtle` grey. Never cycle colours.
- **Unallocated option pool** is always `viz-pool` with the 135° hatch (`hatch-pool` utility / SVG pattern). Hatching = "not owned by anyone yet".
- **Labels inside bars** only when the segment is ≥44 px wide; text colour `--on-viz` (white in light, #0A0F0E in dark). Otherwise the label lives in the legend/table.
- **The table is the legend.** Charts sit above a table whose rows carry the same colour swatch; avoid separate floating legends.
- **Gridlines** `viz-grid`, 1 px, at round values only (0/25/50/75/100%, or nice money steps). Axis text `viz-axis`, `num`, 10.5 px.
- **Live scrub:** while a slider drags, charts redraw with no tween (`--duration-chart: 0ms`). On release, at most a 200 ms settle. Respect `prefers-reduced-motion`.
- **Selection:** a selected holder gets a 1.5 px `text`-colour stroke on its segment and the `accent-soft` row in the table; never a colour change.
- Every chart has a text alternative: `role="img"` + `aria-label` summary, and the adjacent table is the accessible data.

## 8. Layout & density

- Shell: side nav 216 px (`w-sidenav`), top bar 52 px, Explain panel 360 px docked right (pushes content; overlays below 1280 px).
- 4 px grid. Panel padding 16 px; gap between panels 12 px; page side padding 24 px.
- Table rows 36 px default, 30 px compact (`h-row`, `h-row-dense`); user toggle in table toolbar.
- Panels: 1 px `border`, 6 px radius, no shadow. Shadows are for things that float (menus, modals, toasts, slider thumbs).
- Radius scale is deliberately tight (2/4/6/10). Pill radius only for status pills and switches.
