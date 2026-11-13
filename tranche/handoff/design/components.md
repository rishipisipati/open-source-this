# Tranche component specs

All sizes in px at 1×. Colours reference tokens in `web/src/tokens.css` (Tailwind names: `bg-surface`, `text-text-muted`, `border-border`, `bg-accent`, etc.). Motion uses `--duration-*` / `--ease-*`. Every interactive element shows `:focus-visible` as a 2 px `focus` outline with 2 px offset. Reference implementation of most of these: `handoff/design/mockup.html`.

---

## Buttons

| Variant | Rest | Hover | Active | Use |
|---|---|---|---|---|
| `primary` | `bg-accent text-accent-contrast`, no border, `shadow-sm` | `bg-accent-hover` | translateY(0.5px), no shadow | one per view: Save scenario, Record transaction |
| `secondary` | `bg-surface-raised border-border-strong text-text shadow-sm` | `bg-surface-hover` | `bg-surface-sunken` | Compare, Export, Cancel |
| `ghost` | transparent, `text-text-muted` | `bg-surface-hover text-text` | `bg-surface-sunken` | toolbar actions, icon buttons |
| `danger` | `bg-danger text-white` (dark: `text-bg`) | 8% darker via color-mix | — | Delete scenario, Void transaction (always behind a confirm) |
| `link` | `text-accent` underline-offset 3, underline on hover | | | inline |

Sizes: `sm` h28 px-10 text-xs (12) icon 14 · `md` h32 px-12 text-sm (13) icon 16 (default) · `lg` h40 px-16 text-base icon 16. Radius `sm` (4). Font weight 600. Icon gap 7. A trailing `<kbd>` shortcut hint (`num` 10.5, 70% opacity) is allowed on primary actions (`⌘S`).

States: **disabled** 45% opacity, `cursor-not-allowed`, keep `aria-disabled` + tooltip saying why ("Fix 2 errors to save"). **loading** keeps width, replaces icon with a 14 px spinner (1.5 px stroke ring, 700 ms), label stays ("Saving…"), `aria-busy="true"`. **focus** outline per above. Transitions `duration-instant`.

Icon-only button: square (28/32/40), ghost, `aria-label` required, tooltip after 500 ms.

Segmented control (scenario tabs, By holder/By class): container `bg-surface-sunken border-border radius 5 p-2`; items h26 px-10 text-xs/13 `text-text-muted`; selected item `bg-surface-raised text-text font-600 shadow-sm radius 3`. Compact variant (inside panels): bordered `border-border-strong`, selected = inverted `bg-text text-bg`. Keyboard: arrow keys move selection (`role="tablist"`/`radiogroup`).

---

## Inputs

Base text input: h36 (md) / h32 (sm), px-10, `bg-surface-raised border border-border-strong radius-sm text-sm`. Label above (always visible, `text-xs font-600 text-text`), optional hint below (`text-xs text-text-muted`). Hover: border `text-subtle`. Focus: border `accent` + `shadow-focus`. Placeholder `text-subtle`, never used as a label.

### Number / money / share inputs

- Set in `num`, **right-aligned**. Prefix adornment (`$`, `USD`) and suffix (`%`, `shares`, `×`) sit inside the field in `text-muted`, non-selectable.
- Accept shorthand (`24m`, `1.5k`, `2,000,000`, `$24M`); show the parsed canonical value in a ghost line under the field while typing ("= $24,000,000"); reformat on blur.
- Share inputs reject fractions; percentage inputs clamp 0–100 and keep 2 dp; money keeps the decimal string exactly as typed (no float round-trip).
- ↑/↓ step by a sensible unit (shares 1,000; money $100,000; % 0.25), Shift ×10.

### Inline error

Border `danger`, 1 px inset `danger` ring on focus instead of accent. Message directly under the field: 14 px `triangle-alert` icon + `text-xs text-danger`, linked by `aria-describedby`; field gets `aria-invalid="true"`. Message explains the fix: "Exceeds the 420,000 shares left in the pool. Lower the grant or top up the pool." Validate on blur and on submit, then live once a field has errored. A form-level summary appears at the top of the drawer on submit with links to each error.

Other inputs: **select/combobox** (stakeholder picker) = text input + `chevron-down`, list in a popover (`surface-raised shadow-md radius-md`), type-ahead, shows colour swatch per stakeholder. **Date** = text input `12 Nov 2026` with calendar popover; accepts ISO. **Checkbox/switch** = 28×16 switch, `accent` when on, label to the right, `role="switch"`.

---

## Tables (the cap table)

Container: panel (`bg-surface border radius-md`), `overflow:auto`, toolbar above (view toggle Outstanding / Fully diluted, By stakeholder / By class, density, Export CSV).

- **Header**: sticky (`top:0`), `bg-surface-sunken`, h36, `caps-label` style (10.5/600/uppercase/+0.05em, `text-text-muted`), bottom border `border`. Grouped columns ("Today" / "Post-close") get a second line in `text-subtle` 10 px. Sortable headers show `arrow-up-down` 12 px on hover, `arrow-up`/`arrow-down` when active; `aria-sort` set.
- **Rows**: h36 (compact h30), px-12, bottom border `border`. First column: 10 px colour swatch (radius 2) + name (600) + optional meta in `text-muted`. Class/type columns `text-muted`.
- **Numerics**: right-aligned, `num` 12.5, header right-aligned too. Missing values `—` in `text-subtle`. Signed deltas coloured `danger`/`success`, zero `text-subtle`.
- **Hover**: `bg-surface-hover` across the row, `duration-instant`.
- **Selected row**: `bg-accent-soft` + 2 px inset left bar in `accent` (`box-shadow: inset 2px 0 0 accent`). `aria-selected="true"`. j/k move the selection, Enter opens detail, `e` opens Explain on the focused computed cell.
- **Computed cells are explainable**: on hover show a faint dotted underline; click / `e` opens Explain and the cell turns `traced`.
- **Comparison columns** (post-close / scenario): tinted background `color-mix(accent-soft 35%, transparent)`, header tint 70%.
- **Totals row**: `tfoot`, sticky bottom when the table scrolls, 1.5 px top border `border-strong`, weight 600, `bg-surface`. Totals must equal the sum shown (use largest-remainder rounding for % columns so 100.00% holds).
- **Empty state**: inside the table body, 48 px top padding: icon 20, one-line headline (display face, `lg`), one sentence, primary action ("Record the first issuance"), secondary "Import CSV".
- **Loading**: 8 skeleton rows; bars in `surface-sunken`, widths varied per column, shimmer disabled under reduced motion.
- **Error**: inline panel with `danger-soft` background, message and "Retry".

---

## Modals & drawers

**Drawer** (add/edit transaction, stakeholder edit): right side, width 480 (`w-drawer`), full height under the top bar, `bg-surface-raised`, left border + `shadow-lg`. Header 56: title (`lg` 600) + close (ghost icon). Body scrolls, sections separated by `caps-label` headers. Footer sticky: secondary Cancel left of primary action, right-aligned, top border. Enter/leave: slide 24 px + fade, `duration-slow ease-in-out`. Focus trapped; Esc closes (confirm if dirty: inline bar in footer "Discard changes?" with Discard / Keep editing, never `confirm()`). Backdrop `rgb(text / 0.18)` light, `rgb(0 0 0 / 0.5)` dark.

**Modal** (destructive confirm, scenario rename): centred, width 440, `radius-lg`, `shadow-lg`, padding 20. Title, one paragraph, buttons right. Destructive confirms restate the object: "Void transaction #148 (Grant to Priya Shah, 40,000 options)?" Fade + scale 0.98 → 1, `duration-base`.

---

## Side nav & top bar

**Side nav** 216 wide (collapses to 56, icons only with tooltips; toggle `[`), `bg-surface`, right border. From top: wordmark (mark + "Tranche"), company switcher card (28 px initials tile in `bg-text text-bg`, name 600, entity type `text-muted`, chevron; opens a popover listing companies + "Add company"), section labels (`caps-label`: Company / Modeling), nav items h32 radius 4, icon 16 + label 13.5/500 `text-muted`, right-aligned shortcut hint (`G O`, `G C`…) in `num` 10.5 `text-subtle`. Hover `bg-surface-hover text-text`. Active: `bg-accent-soft text-text font-600`, icon in `accent`, `aria-current="page"`. Bottom: as-of chip (dashed `border-strong` box: "Modeling from the ledger as of 12 Nov 2026 · 148 transactions"; click opens the timeline scrubber), Settings, and the disclaimer in 11 px `text-muted`.

**Top bar** h52, `bg-bg`, bottom border. Breadcrumb (13 px, `text-muted`, `/` separators in `border-strong`, current page `text` 600), status pill (e.g. "Unsaved changes" in `trace-soft`/`trace`, "Saved 2 min ago" in `text-muted`). Right: command palette trigger (300 wide fake input "Search or run a command" + `⌘K` kbd), theme toggle (ghost icon), page actions (secondary, then primary).

---

## Toast

Bottom-right, 16 from edges, width 360, stack max 3 (newest bottom). `bg-text text-bg` in light (inverted ink slab), `bg-surface-raised text-text border` in dark; `radius-lg`, `shadow-lg`, padding 12/14. Leading 16 icon: `check` (success, icon in `success` lifted for contrast), `triangle-alert` (warning/danger). Message one line ("Scenario saved"), optional action link ("Undo", "View"). Auto-dismiss 5 s (paused on hover/focus), errors persist until closed. `role="status"` (errors `role="alert"`). Enter: slide up 8 px + fade `duration-base ease-out`.

---

## Command palette (⌘K / Ctrl K)

Modal at 18vh from top, width 600, `bg-surface-raised radius-lg shadow-lg`, no padding at edges. Input row h52 with `search` icon and 15 px text, no border, bottom hairline. Results list max-height 400, grouped by `caps-label` headings: **Jump to** (pages), **Stakeholders**, **Share classes**, **Scenarios**, **Actions** ("Record transaction" `N`, "New scenario", "Toggle theme", "Export cap table CSV"). Row h36, icon 16 + label + right-aligned meta (FD % in `num`, or shortcut kbd). Active row `bg-accent-soft` with 2 px left accent bar; ↑/↓ move, Enter runs, Esc closes, Tab cycles groups. Fuzzy match highlights matched characters in 600 weight (not colour). Empty: "No matches for "halyrd". Try a stakeholder name or a page." Footer hint row 28 px: `↑↓ navigate · ↵ open · esc close` in `text-subtle`. ARIA: `role="combobox"` + `listbox`, `aria-activedescendant`.

---

## Slider (scrubbable term)

Used for pre-money, new money, pool %, exit value. Always paired with an exact-value input: the label row shows `caps-label` name and the value as a clickable `num` field (click → editable input).

- Track: 4 px, `bg-surface-sunken` with 1 px inset `border`, radius 2. Fill from min to value in `accent`.
- Ruler ticks: 6 px ticks under the track every 10% of range in `border-strong` (the "register ruler"); labels at min / mid / max in `num` 10.5 `text-subtle`, compact money allowed.
- Thumb: 12×18 rounded-3 tab, `bg-surface-raised`, 1.5 px `accent` border, centre 1.5 px grip line in `accent`, `shadow-md`. Hover: grows to 14×20. Dragging: `accent-soft` 3 px halo. Focus: same halo + focus outline.
- Keyboard: ←/→ one step (configurable: $250K for valuations, 0.25% for pool), Shift = ×10, PageUp/Down ×10, Home/End to bounds. `role="slider"` with `aria-valuetext` formatted ("$24,000,000").
- Live: emits on every input event; charts redraw without tween. Snap points (e.g. round millions) apply only with Alt held off; thumb settles with `ease-snap` on release.
- Scale may be log for exit value (show "log" pill next to range labels).

---

## Signature A: Ownership bar & donut

**Before/after stacked bars** (round modeler, mockup): two full-width horizontal bars, 20–22 tall, radius 2 per segment with 1 px gap (`surface` showing through). Row labels left in `caps-label` ("Today", "Post-close"), 84 px gutter. Between the bars, each holder's segment is joined to its after-segment by a **tranche band**: a cubic ribbon filled with the holder's colour at `--band` opacity (0.20 light / 0.22 dark). New holders (no "before" share) get a short 10 px stub rising into the after bar. Quartile gridlines run behind the bands with `num` labels under the after bar. Segment labels ≥44 px wide. Selected holder: 1.5 px `text` stroke on its post-close segment and matching table row selection. Hover a segment or band → tooltip (`surface-raised`, `shadow-md`): name, shares before→after, % before→after, Δ pts. Click → selects row + opens Explain for that holder's post-close FD %.

**Single stacked bar** (Overview, Cap table header): one 28-tall bar, legend = table below. Toggle Outstanding / Fully diluted animates segment widths `duration-base` (not during scrubbing).

**Donut** (Overview only, 180 px): 22 px ring, 1.5 px gaps in `surface`, segments in palette order starting at 12 o'clock clockwise; pool hatched. Centre: total FD shares in `num` 20 + "fully diluted" `caps-label`. Hover segment → centre swaps to that holder's % and name. Never more than 8 segments (group "Other").

---

## Signature B: Exit waterfall breakpoint chart

Purpose: payout per holder across the whole exit-value range, with the points where behaviour changes.

- **Axes**: x = exit value (linear default, log toggle) with nice money ticks in compact form (`$10M`, `$50M`…); y = payout (money, compact) or toggle to "% of proceeds". `num` 10.5 `viz-axis`, gridlines `viz-grid` on y only.
- **Series**: one line per holder (or class, per toggle), 1.75 px, palette colour, `stroke-linejoin: round`. Lines are piecewise linear; draw with exact breakpoints from the engine (no smoothing). Common-holder lines can be shown as a stacked area alternative ("Stacked" toggle) at 0.85 opacity with 1 px `surface` separators.
- **Breakpoints**: vertical dashed rules (1 px, 3/3 dash, `border-strong`) at each engine-reported breakpoint, full chart height, with a marker diamond (7 px, `surface-raised` fill, 1.5 px `text` stroke) where it meets the affected holder's line. Labels sit in a dedicated 28 px band *above* the plot: short `num` value + reason, e.g. `$12.0M · Seed pref covered`, `$41.3M · Series A converts`. Collisions: stagger to a second row, then collapse to numbered pins with a list below.
- **Exit cursor**: the current slider value is a solid 1.5 px `accent` vertical rule with a value flag on the x axis (`bg-accent text-accent-contrast`, radius 3, `num` 11). Dots on every line at the cursor; the per-holder table below reflects that x. Dragging on the chart moves the cursor (same as slider). Keyboard: ←/→ step, `[`/`]` jump to previous/next breakpoint.
- **Regions**: alternate faint bands between breakpoints (`surface-sunken` at 50%) so the "regimes" read without colour.
- **Hover**: crosshair + tooltip listing all holders' payouts at that x, sorted by payout, money full precision.
- **Explain hook**: clicking a breakpoint opens Explain for "Why does Series A convert at $41.3M?" (pref amount vs as-converted value equation).
- Accessible: `role="img"` summary ("7 holders, 3 breakpoints: …"); the per-holder table and a breakpoints list are the data equivalent.

---

## Signature C: Explain panel

Docked right, 360 wide, `bg-surface-raised`, left border + soft left shadow; below 1280 px it overlays as a drawer. Opens via click on any computed number, `e` on a focused cell, or ⌘K "Explain…". Enter `duration-slow ease-in-out`; content swaps without re-animating the panel.

Structure (top → bottom):
1. **Header**: `sigma` icon + "EXPLAIN" `caps-label` in `trace`; close button (Esc).
2. **Title**: what is being explained, plain words ("Price per share, Series A"; "Maya Okafor, post-close FD %").
3. **Result**: value in `num` 34/500, tracking −0.04em; unit/precision note in `text-muted` ("USD · 4 dp").
4. **Formula**: `surface-sunken` well, `num` 12, symbolic formula with named terms in `text`, operators in `text-muted`. One extra line for any solving note ("pool and price solved together").
5. **Steps**: ordered list; this is a real sequence, so numbered. Each step: 20×18 number box (`border-strong`), label (12.5/`text`), detail line (11.5/`text-muted`) showing the actual arithmetic with inputs as `traced` chips, and the step result right-aligned in `num` 12.5 with the operator (`+`, `=`, `×`) before it. The **final step** gets a `trace-soft` → transparent gradient, a 1.5 px `trace-line` top rule, a filled `trace` number box, and the result in `trace` 14 px.
6. **Feeds into**: list of downstream values that use this result (dotted-underlined links; clicking re-targets the panel).
7. **Notes**: rounding and convention notes with `info` icon ("Shares round down to whole shares. Price carried at 10 dp, shown at 4 dp.").
8. **Footer**: "Copy as text" (plain-text derivation for email/memos), engine version + compute time in `num` 11 `text-subtle`.

Cross-highlighting: while open, every on-screen value that is an input to the derivation gets the `traced` utility (brass highlight + underline), and the explained value itself gets `traced` plus a one-time `animate-trace-pulse`. Hovering a traced chip in the panel pulses its source on the page; clicking it focuses the source control (e.g. the pre-money slider).

Accessibility: `role="complementary"` with `aria-label="Explain: <title>"`; steps are an `<ol>`; each traced chip has `aria-describedby` pointing to its source label. Focus moves to the panel title on open and returns to the triggering cell on close.

Empty state (panel pinned open, nothing selected): "Select any computed number to see how it was worked out." with a small diagram of a traced cell.
