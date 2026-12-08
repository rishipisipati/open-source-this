# Fogline design spec

Tokens live in `web/src/tokens.css` (Tailwind 4 `@theme inline`; dark by default, light via `data-theme="light"` or OS preference). Use token utilities only (`bg-surface`, `text-muted`, `border-line`, `text-team-a`). No literal hex in components.
Fonts: `@fontsource-variable/inter` (UI) and `@fontsource-variable/jetbrains-mono` (clock times, cfg text, ids). Any number that lines up uses `.num` (tabular, slashed zero). Mixed units: number in `.num`, unit in `text-muted`: `41:12`, `612 GPM`, `+3.1 LH/min`.

## Brand

Fogline is what you see on the map when the fog lifts: only what you could see, and a line where it ends. The mood is a quiet instrument at night: blue-grey surfaces, one ice-blue accent, lots of air around numbers. No gradients, no glow, no game art.

Logo mark (SVG, 24x24 viewBox, `currentColor`): three horizontal strokes, 2px, round caps, at y=7, 12, 17. Top stroke runs x=3..21 at full opacity, middle x=3..16 at 60%, bottom x=3..10 at 30%. It reads as fog thinning out and as a stacked-lane timeline. Wordmark "Fogline" in Inter 600, letter-spacing -0.01em, 18px, beside the mark. Favicon is the mark in `--accent` on `--bg`.

Teams: you are team A (teal), the opponents team B (violet). Never red/green for teams. Red and green appear only as the semantic bad/good colors, always with an icon or sign so they never carry meaning alone.

Voice: follow `handoff/WRITING.md`. Plain, specific, no exclamation marks.

## Components

**Buttons.** Height 36 (sm 28). Radius `md`. Variants: primary (`bg-accent text-on-accent`), secondary (`bg-surface-2 border-line`), ghost (text only, hover `bg-surface-2`), danger (`text-bad border-bad`, fills on hover). Hover shifts one step; pressed `translate-y-px`; disabled 45% opacity with `aria-disabled`. Loading: label stays, 14px spinner replaces the leading icon, button gets `aria-busy`. Focus ring is the global 2px `--focus` outline.

**Inputs.** Height 36, `bg-surface`, 1px `border-line`, radius `md`, text `base`. Label above (`label` style is for section headers only; field labels are `sm`, `text-muted`). Hint below in `xs text-faint`. Error: border `bad`, message below with an icon, linked via `aria-describedby`, `aria-invalid="true"`. Selects and the filter chips use the same height. Numeric inputs use `.num` and right-align the value.

**Table.** Header row `xs` uppercase `text-muted`, sticky inside its scroller. Rows 40 high, 1px `border-line` between them, no zebra. Numeric columns right-aligned with `.num`. The current row (keyboard cursor) has `bg-accent-soft` and a 2px accent left edge; hover is `bg-surface-2`. Result cell: a pill, "Win" (`good-bg/good`) or "Loss" (`bad-bg/bad`) with a check or cross glyph. Use `<table>` semantics, `aria-rowindex` not needed. At 390px the table scrolls horizontally inside its own container.

**Drawer / modal.** Scrim `bg-scrim`. Modal: 480 wide max, `bg-surface`, radius `xl`, `shadow-3`, 24 padding. Drawer: right side, 420 wide, full height, slides in 180ms (none under reduced motion). Both: `role="dialog"`, `aria-modal="true"`, `aria-labelledby` the title, focus trapped, first control focused, Esc closes, focus returns to the opener. Destructive confirms put the cancel button first and focus it.

**Nav.** Left rail, 208 wide at 1024+, collapses to a top bar with a menu button below 900. Items: Live, Matches, Trends, Setup (Match review is reached from Matches, not the rail). Each is a 36-high row, icon 18px + label; active item has `bg-surface-2` and a 2px accent bar. Live shows a 8px dot: `good` when packets arrive, `faint` when idle. Footer: theme toggle (Dark, Light, System) and "Sign out". `<nav aria-label="Main">`, active link `aria-current="page"`. Shortcuts `g l`, `g m`, `g t`, `g s`.

**Toast.** Bottom-center, max 360, `bg-surface-3`, `shadow-2`, 3px left stripe in the status color, icon + one sentence + optional action. Auto-dismiss 5s (errors stay until closed). Container `role="status"` `aria-live="polite"`; errors use `role="alert"`. Max 3 stacked.

**Stat tile.** `bg-surface`, 1px `border-line`, radius `lg`, 16 padding. Top: `label` text. Middle: value in `3xl` Inter 600 `.num`, unit in `base text-muted`. Bottom: one line of context in `sm text-muted`, e.g. "Your median on Shadow Fiend: 52". A delta chip (`+4 vs median`) uses good/bad color plus a ▲/▼ glyph; if there is no baseline it says "no benchmark yet" in `text-faint`. Tiles in a grid of equal width, never stretched alone on a row.

**Hero monogram.** Heroes appear as the display name plus a generated glyph: a 28px (sm 20, lg 48) rounded square, radius 8, filled with a hue from `hash(hero_id) % 360` at fixed lightness (dark: `oklch(0.42 0.07 h)`, light: `oklch(0.9 0.05 h)`), 1px border one step darker, containing the 1 to 2 initials in Inter 600, color `oklch(0.92 0.04 h)` dark / `oklch(0.35 0.08 h)` light. Initials come from the display name ("Shadow Fiend" is SF, "Axe" is Ax). Compute in a small `Monogram.svelte`; purely cosmetic, so computing a hue in the frontend is fine. Always followed by the text name; the glyph is `aria-hidden`.

**Match timeline (the main component, `MatchTimeline.svelte`).**
One SVG/canvas-backed panel, full content width, 5 stacked lanes sharing one x axis (game seconds, ticks every 5 min, label `mm:ss`; negative pre-horn time not shown). Left gutter 132px holds lane labels; plot area fills the rest. Lane heights: net worth 168, LH/min 72, deaths 40, items 56, moments 44. Lanes are separated by 1px `chart-grid` rules, not boxes.
1. **Net worth.** Line in `chart-1`, 2px. Behind it the benchmark band: your median to p25/p75 of past games on this hero (per-minute values come from the API), fill `chart-band`, edges `chart-band-line`. Y axis in k ("12k"), 3 gridlines. Where the line leaves the band, nothing else changes; the numbers are in the snapshot panel.
2. **LH/min.** Rolling LH/min as a 1.5px line in `chart-3` with the benchmark median as a dashed `chart-axis` line.
3. **Deaths.** One 10px tall tick per death in `bad`, with a 6px circle on top; the death's gold lost sits in the tooltip. Buyback used is a hollow circle.
4. **Items.** One 8px diamond per first-purchase event on a single row, `chart-2`; labels (text only, `xs`) appear for the hovered or nearest diamond and for diamonds spaced more than 64px from their neighbor. Components under 500 gold are not labeled to avoid clutter.
5. **Moments.** One 14px bar per moment span, color by kind: unspent gold and farm stall use `warn`, late death/no buyback and death streak use `bad`, item/LH@10 timing vs median uses `info`. Overlapping spans stack to a second row. Selected moment: 2px outline `fg`, and a translucent column through all lanes in the same color at 10%.
**Scrubber.** 1px vertical line in `accent` through all lanes, with a 12px handle and a `mm:ss` flag at the top. Drag anywhere in the plot, or focus the plot and use: Left/Right 1s, Shift+Left/Right 10s, Alt+Left/Right 60s, Home/End; `[` and `]` jump to the previous and next moment. Click sets it. A value dot appears on each line at the scrubber. Tooltips follow the scrubber only on hover, never on keyboard (the snapshot panel is the keyboard readout).
**Snapshot panel** (right of the timeline at 1100+, below it otherwise, 320 wide). Shows the state at the scrubber second: clock, level, K/D/A, net worth, gold (reliable/unreliable), LH/DN, GPM/XPM, buyback status, and the inventory as 6 slots + backpack 3 + neutral + TP as a text list ("BF: Black King Bar", empty slots dashed). Values that change versus the previous snapshot flash `accent-soft` for 300ms. While a request is in flight (debounced 150ms, previous aborted) the panel keeps old values at 60% opacity with a thin progress line on top; on failure it keeps the old values and shows "Couldn't load this second. Retry".
Accessibility: plot is `role="slider"` with `aria-valuemin=0`, `aria-valuemax=duration`, `aria-valuenow`, `aria-valuetext="18:10, net worth 11,240, 2 kills 5 deaths"`; the panel is `aria-live="off"` (so slider movement doesn't flood a screen reader); a visually hidden table of the 5 lanes' data points is provided (`<details>` "Show data as a table").

## Screens

Global frame: left rail (above) + main, max content width 1280, page padding 24 (16 under 640). Page header: title `2xl`, one-line description `muted`, actions on the right. Every screen handles four states. Loading uses skeleton blocks of the final layout (no centered spinners); after 400ms. Errors show inline in the main area with a retry button, never only a toast.

### Sign-in
Purpose: one local user logs in. Layout: centered card 380 wide on `bg`, mark + "Fogline" above, fields Email and Password, button "Sign in", footer line "Runs on your machine. Nothing leaves it." `muted`.
- Empty: fields blank, focus on Email. Demo hint under the card when `demo` flag is set by the API: "Demo install: demo@fogline.local / fogline-demo" with a "Fill in" ghost button.
- Loading: button "Signing in…", fields disabled.
- Error: wrong credentials: "That email and password don't match." Rate limited: "Too many attempts. Try again in 30 seconds." Server down: "Can't reach the Fogline server at 127.0.0.1. Is it running?" Error appears above the button, `role="alert"`.
- Success: redirect to Live if a match is in progress, else Matches.
Keys: Enter submits. ARIA: form has `aria-labelledby` the heading; password input `autocomplete="current-password"`.

### Live
Purpose: what is happening in the game right now.
Layout: header row with match title ("Shadow Fiend, Radiant side") and connection chip. Row 1: 6 stat tiles (K/D/A, LH/DN, GPM, XPM, Net worth, Level with respawn/buyback state). Row 2, two charts side by side: net worth vs benchmark curve for this hero, and LH/min vs benchmark (same visual language as timeline lanes; x is game clock; the live edge has a pulsing 6px dot). Row 3: item timeline (purchases as a horizontal list with times and "vs your median: 1:20 early/late" when known) and, on the right, "Moments" alerts feed, newest first.
Moment alert card: kind icon, one sentence ("Unspent gold above 2,000 for 1m10s"), `mm:ss` range, the numbers ("2,340 gold, threshold 2,000"). New ones slide in once and get a `warn/bad` stripe.
Connection chip: "Receiving, 0.4s ago" (`good`), "No packets for 12s" (`warn`), "Not connected" (`faint`).
- Empty: centered block, mark, "Waiting for Dota…", body "Start a match with Fogline's config installed. Fogline will pick it up when the first packet arrives.", buttons "Open setup" (primary) and "Run simulated match" (secondary).
- Loading: skeleton tiles and charts; chip "Connecting…".
- Error: "Lost the live connection. Retrying in 3s." with "Retry now"; charts keep last values, dimmed.
- Success: the layout above. When the game ends: banner "Match ended. 41:12, loss." with "Open review".
Keys: `g l` here; `r` toggles pause of chart auto-follow. ARIA: tiles are `role="group"` with `aria-label`; the feed is `role="log"` `aria-live="polite"`; chart has a text summary in `aria-label`.

### Matches
Purpose: find a game and open it.
Layout: header with count ("30 matches"); filter bar: hero select (with "All heroes"), result segmented control (All, Wins, Losses), "Clear filters" ghost. Table columns: Date, Hero (monogram + name), Result, Duration, K/D/A, LH@10, Moments (count with `warn` dot when 5+), chevron. Sorted newest first; header click sorts; selected row has the keyboard cursor.
- Empty (no matches ever): "No matches yet", "Play a game with the Fogline config installed, or run a simulated match from Setup.", buttons "Open setup".
- Empty (filters): "No matches fit these filters." + "Clear filters".
- Loading: 8 skeleton rows.
- Error: "Couldn't load your matches." + "Try again".
- Success: table above. Row action menu (`…`) has "Delete match", which opens a modal: "Delete this match? The Shadow Fiend game from Nov 21 (41:12) and its moments will be removed. This can't be undone." Buttons "Cancel", "Delete match".
Keys: `j`/`k` move cursor, `Enter` open, `/` focus hero filter, `w`/`l` filter wins/losses, `x` delete (opens the confirm), `Esc` clears filter focus. ARIA: table with `aria-label="Recorded matches"`; cursor row `aria-selected="true"`; filters in `role="search"`; result count in `aria-live="polite"`.

### Match review
Purpose: see how the game went minute by minute and jump to the problems.
Layout: back link "Matches", title with monogram ("Shadow Fiend", "Loss, 41:12, Nov 21"), a strip of 5 small stat tiles (K/D/A, LH@10, GPM, Net worth at 20:00, Deaths with gold lost). Main grid: timeline (left, fluid) with snapshot panel (right 320). Moments list under the snapshot (right column), 8 visible, scrolling inside its own region.
Moment row: kind icon + title ("Farm stall"), `mm:ss to mm:ss`, "rule" line ("LH/min over 3 min below 50% of your rolling rate"), actual vs threshold in `.num` ("18 vs 31 LH/min"). Click or Enter jumps the scrubber to the span start and selects it; a "Samples" disclosure shows the underlying values per 30s.
- Empty (no moments): "No moments fired in this game." under the list, timeline still shown. Benchmark absent: band hidden with note in the net worth lane "Benchmark needs 3 games on this hero. You have 1."
- Loading: skeleton of timeline lanes and panel.
- Error: "Couldn't load this match." + "Try again" + "Back to matches". Missing match (404): "This match isn't here. It may have been deleted."
- Success: as above.
Keys: Left/Right/Shift/Home/End as in the timeline; `[` and `]` previous/next moment; `j`/`k` move through the moments list; `Enter` jump; `Esc` clears selection; `?` opens a shortcut help modal. ARIA: moments list `role="listbox"`, rows `role="option"` `aria-selected`; selected moment announced via a polite live region ("Moment 3 of 7, Farm stall, 12:40 to 15:40").

### Trends
Purpose: are you improving against yourself.
Layout: header with a hero select ("All heroes") and range select ("Last 10 / 20 / 30 matches"). Row 1: three line charts in a 3-col grid (LH@10, GPM, deaths per game), each with a median dashed line and the last value in the title. Row 2: "Item timings" card: a small table for the top 6 items (item, your median time, last 5 games as a sparkline, trend in minutes). Row 3: "Your benchmarks" table (median per hero: LH@10, GPM, deaths, games counted).
Points on charts are the matches; hover or focus shows the date and value; clicking a point opens that match.
- Empty: "Not enough games yet", "Trends need at least 3 matches on a hero. You have 1 on Axe." (names the actual hero and count). Benchmark table rows below 3 games show "Not enough games yet" in `faint`.
- Loading: skeleton cards.
- Error: "Couldn't load your trends." + "Try again".
- Success: as above.
Keys: `h` focus hero select, `n` focus range select, arrows move between points of a focused chart. ARIA: each chart `role="img"` with a text summary ("LH@10 went from 38 to 51 over 12 matches") and a "Show data as a table" disclosure.

### Setup
Purpose: connect the game, tune thresholds, drive the simulator.
Layout: single column, max 760, four sections as cards in order.
1. **Connect Dota 2.** Steps 1 to 3 (an actual sequence): copy or download `gamestate_integration_fogline.cfg` (code block in `font-mono`, token shown masked with "Reveal"), paths table for Windows/macOS/Linux, launch option `-gamestateintegration` with a copy button. Under it, "Rotate token" (ghost, confirm modal: "Rotate the token? You'll need to download the config again and restart Dota.").
2. **Connection.** Status chip and "Last packet 0.4s ago" (or "No packet yet").
3. **Simulator.** Start/Stop button, speed segmented control (1x, 2x, 5x, 10x, 20x), status line "Running at 10x, 14:32 of game time".
4. **Moment thresholds.** Form: unspent gold amount (2,000), unspent seconds (60), farm stall percent (50), TP missing seconds (90), death streak count (3) etc., each with a unit and hint; "Save thresholds" (disabled until changed), "Reset to defaults".
- Empty: no packets yet, the connection section reads "No packet yet. Start Dota with the launch option to see it here."
- Loading: skeleton cards.
- Error: save failure: inline "Couldn't save thresholds. Check the values and try again." field-level messages for out-of-range ("Enter a number from 500 to 6,000."). Copy failure: toast "Couldn't copy. Select the text and copy it yourself."
- Success: toasts "Config copied", "Thresholds saved", "Token rotated".
Keys: `c` copy config while the code block is focused; Enter saves the form. ARIA: sections are `<section aria-labelledby>`; segmented speed control is a `radiogroup`.

## Global shortcuts and responsive
`g` then `l/m/t/s` go to screens, `?` shortcut help, Shortcuts are ignored while typing in inputs. Below 900px the rail becomes a top bar; tiles wrap to 2 columns; the timeline keeps full width with the snapshot panel below; the Matches table scrolls sideways. At 390px nothing may overflow the page body.
Motion: only the 180ms drawer slide, the 300ms value flash and the live-edge dot. All off under `prefers-reduced-motion`.
Contrast: body and muted text meet 4.5:1 on their surfaces in both themes; chart marks 3:1.
