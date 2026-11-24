# Ullage design spec

Tokens: `web/src/tokens.css` (Tailwind 4 `@theme`; utilities `bg-surface`, `text-ink-2`, `border-line`, `text-regular`, `font-mono` ...). Dark mode follows the OS, or `<html data-theme="dark|light">` forces it. Fonts: Inter Variable (text), JetBrains Mono Variable (every gallon, price, time, percentage: class `num`).

## 1. Brand in brief
- Name: Ullage (the headroom in a tank). Voice: plain, exact, calm. No exclamation marks, no emoji.
- Look: control-room instrument panel. Cool slate neutrals, one teal accent (`accent`), colour reserved for state. Dense but quiet: 13px base text, 4px grid, 1px hairlines, almost no shadows (only drawers, menus, drag ghost).
- Mark: a tank-gauge glyph (rounded rect with a horizontal fill line and a notch at the top for the empty headroom) + wordmark "Ullage" in Inter 650. Built as inline SVG; no external asset.
- Colour rules: green/amber/red mean runout risk or fit only. Products always carry a fixed colour: regular = `regular` (blue), premium = `premium` (violet), diesel = `diesel` (ochre). Product is shown as a 8px square chip + name; never colour alone.
- Numbers: right-aligned, mono, tabular. Gallons with thousands separators ("7,420 gal"), prices to 4 decimals ("$2.3417/gal") for rack and landed, cents for totals ("$18,204.55"). Times 24 h ("14:45"), durations "6 h 20 m". Missing value: "n/a" in `ink-3`, never "0".
- Layout shell: 56px top bar (logo, product nav, sim clock, theme toggle, user menu). Content max width none (data screens use full width), 16px page padding, 12px card gap. Min supported width 1100px; below show banner "Ullage is built for desktop planning screens (1100 px or wider)."

## 2. Components

### Buttons
Height 32 (sm 28). Radius `sm`. Variants: primary (bg `accent`, text `ink-inverse`), secondary (surface, 1px `line-strong`), ghost (no border, hover `surface-2`), danger (text/border `danger`, fill on hover). States: hover darken, `:focus-visible` 2px `focus` ring offset 2px, disabled 45% opacity + `aria-disabled`, loading replaces label with a 14px spinner, keeps width, sets `aria-busy`. Icon-only buttons need `aria-label` and 32x32 hit area.

### Inputs
Height 32, radius `sm`, 1px `line-strong`, bg `surface`; focus ring as above. Label above (12px, `ink-2`), helper text below 12px `ink-3`, error text `danger` with `role="alert"` and `aria-describedby`. Numeric inputs: mono, right-aligned, unit suffix inside ("gal", "$/gal"). Inline-edit cell (Setup rack prices): looks like text with dashed underline on hover; Enter saves, Esc reverts; saving shows spinner, failure shows red outline + toast.
Select: native `<select>` styled; Segmented control: `role="radiogroup"`, arrows move.

### Table
`<table>` semantics, sticky header (12px uppercase-free, 600, `ink-2`, bottom 1px `line-strong`), rows 36px (dense) hairline `line`, hover `surface-2`, selected row `accent-soft` with 2px left `accent` inset. Sortable headers are buttons with `aria-sort`. Numeric columns right aligned. Row focus: roving tabindex; Up/Down move, Enter opens drawer. Zebra off. Loading: 8 skeleton rows (pulse 1.2s, reduced motion: static). 

### Drawer / modal
Drawer: right side, 480px (640px on Dispatch "Why"), `surface`, `shadow-3`, header with title + close, scroll body, sticky footer for actions. Opens in 160ms slide, scrim 30% only for modal. `role="dialog" aria-modal="false"` (drawer, page stays interactive on Dispatch) or `aria-modal="true"` (confirm modal, 420px, centered). Focus moves to the heading on open, returns to the trigger on close; Esc closes; Tab trapped for modal only.

### Nav
Top bar tabs: Inventory, Best Buy, Dispatch, Loads, Setup. Active tab: `ink` text + 2px `accent` underline, `aria-current="page"`. Shortcut hint "g then i / b / d / l / s". Right side: sim clock chip ("Mon 23 Nov 06:00 sim"), theme toggle (system / light / dark, `aria-pressed`), user menu (Sign out).

### Toast
Bottom-left stack, max 3, 360px, `surface` + `shadow-2` + 3px left stripe in semantic colour. Auto-dismiss 5s (errors persist until dismissed). `role="status"` (success/info), `role="alert"` (error). Optional single action ("Undo", "Retry").

### Tank gauge bar
Horizontal bar 8px high (inline in tables) or 14px (drawer), radius `xs`, track `surface-3`. Fill = product colour, width = % full. Ticks: safety level (solid 2px `ink`, label "safety 20%") and reorder level (dashed). Fill below safety turns `danger`, within reorder window `warn`. The remaining headroom is the track itself, hatched (45deg, 4px) when it is "deliverable ullage". Always paired with text "7,420 / 12,000 gal  62%" (`aria-label` repeats it; bar is `role="img"`).

### Runout badge
Pill 20px high, mono: `ok` "OK 31 h", `warn` "WATCH 9 h", `danger` "RUNOUT 3 h". Soft background + semantic text + leading dot. Tooltip/aria carries the date-time.

### Dispatch Board (signature)
- Geometry: time axis 04:00 today to 04:00 tomorrow, 24 h; 15-min snap; 1 h = 64px (1,536px wide, horizontal scroll inside the board, lane labels sticky left, 168px wide). Hour ticks hairline `grid`, 4-hour major ticks `line`, shift windows shaded `surface-2` (e.g. 05:00 to 17:00 for the lane's driver). "Now" line = 2px `accent` with a label chip at the top. Header row 28px with hour labels (mono).
- Lane: 72px high, label shows truck id ("T-04"), capacity "5 x 1,800 gal", driver shift "05:00-17:00" and a shift-hours bar (thin, `ok` under 11 h, `warn` 11 to 13 h, `danger` over 14 h = legal max on the lane label).
- Left tray (280px, collapsible): "Unassigned loads" sorted by urgency; each card is a draggable load card; filter chips by product.
- Load card (on lane): height 56, width = trip duration (drive out + unload + return, in px), radius `sm`, bg product colour at 14% on `surface`, 3px left stripe in product colour, 1px border `line-strong`. Content: line 1 "L-1042  Terminal Brook" (600), line 2 mono "9,000 gal  to Northgate #12" and a 4px compartment strip (one segment per compartment, filled = used). Right edge: status dot. Tray card is the same, fixed 240px wide.
- Evaluation badges (shown on the card during drag and after drop, from `POST /api/plan/evaluate`): a row of four chips under the card or inside the ghost:
  1. Runout: "arrives 11:30, 4 h 15 m before runout" green / amber (< 2 h margin) / red (after runout).
  2. Ullage: "fits 8,640 of 9,000 gal" green; "Comp 3 over by 220 gal" red (per-compartment segments in strip turn red).
  3. Shift: "9 h 30 m of 12 h" with mini bar; amber above 85%, red above limit.
  4. Landed: "$2.5810/gal" with delta vs best buy ("+$0.0120"); amber if delta > 1 cent.
  Overall card outline: worst severity colour, 2px.
- Drag ghost: card at 70% opacity, `shadow-3`, snaps to the 15-min grid and lane; drop target lane highlighted `ghost`; a vertical guide line at the snapped start with time chip ("06:45"). Evaluation chips float above the ghost. While the request is in flight (debounce 150 ms) chips show a shimmer and the previous values at 50%. Invalid drop (card collides with another on the lane, or before "now") shows `not-allowed` cursor and a red guide; release returns the card with 200ms motion.
- Commit: drop sends `PATCH /api/loads/{id}`; optimistic place with a spinner dot; on failure card returns and error toast.
- Keyboard mode: Tab to a card (`role="button"`, `aria-roledescription="draggable load"`), Space or Enter picks it up (ghost appears at current/first-lane position, announcement), Left/Right = 15 min, Up/Down = lane, Shift+Left/Right = 1 h, Enter = commit, Esc = cancel, `?` opens the shortcut sheet. A visually-hidden `aria-live="polite"` region announces "Load L-1042, truck T-04, 06:45. Arrives 11:30, 4 h 15 m before runout. Fits. Shift 9 h 30 m. Landed 2.5810 dollars per gallon." (debounced 300 ms).
- Why drawer: right drawer for the selected load (Enter on a placed card or click). Sections: Runout arithmetic (reading, time, forecast gal/h, safety level, projected runout), Ullage (tank capacity, current, delivery, headroom per compartment), Shift (drive legs km x 1.25 / speed, unload, return), Landed cost (rack + freight + tax = landed, allocation left). Each is a mono "equation" block, e.g. `7,420 - 31 gal/h x 8.5 h = 7,157 gal`.

## 3. Screens
Shared state copy rules: loading = skeleton of the final layout, `aria-busy="true"`; error = inline panel with icon, message, "Retry" button, `role="alert"`; empty = one sentence + one action.
Global shortcuts: `g i` Inventory, `g b` Best Buy, `g d` Dispatch, `g l` Loads, `g s` Setup, `/` focus search, `?` shortcut sheet, `t` toggle theme.

### Sign-in
- Purpose: authenticate. Layout: centered 360px card on `bg`, logo above, email + password, primary "Sign in", demo hint line below (from .env.example) "Demo: admin@ullage.test / see .env.example". Right 40% on wide screens: a quiet static illustration of tank gauges (decorative, `aria-hidden`).
- Empty: n/a (fields blank, focus on email). Loading: button spinner, "Signing in", fields disabled. Error: "Email or password is incorrect. Check them and try again." (`role="alert"`, 401); network: "Can't reach the Ullage server. Check your connection and retry." Success: redirect to Inventory, toast none.
- Keys: Enter submits. ARIA: form labelled "Sign in", errors linked by `aria-describedby`, `autocomplete="username"` / `current-password`.

### Inventory
- Purpose: which tanks run dry when. Layout: toolbar (search, product segmented All/Regular/Premium/Diesel, "Show only reorder window", sort select default "Urgency") + table: Site (name, city), Product, Gallons, % full gauge, Hours to runout badge, Reorder window ("08:00 to 19:30" or "Open now"), 48 h sparkline (history solid + forecast dashed, 120x28). Summary strip above: counts "Runout < 12 h: 4", "In reorder window: 9", "Healthy: 41". Row click or Enter opens the site drawer: per-tank chart 48 h history + 24 h projection (safety line, reorder band, runout marker), "Why this runout time" equation, button "Find best buy" (-> Best Buy preselected) and "Create load".
- Empty: "No tank readings yet. Open Setup and step the simulator to generate readings." [Go to Setup]. Loading: 10 skeleton rows. Error: "Couldn't load inventory. {reason}" [Retry]. Success: table; filtered-empty "No tanks match these filters." [Clear filters].
- Keys: Up/Down rows, Enter open drawer, `1/2/3/0` product filter, `r` toggle reorder-only. ARIA: table with `aria-sort`, sparkline `role="img"` with label "Last 48 hours, falling, 2,100 gal to 1,260 gal", chart has a visually hidden data table in the drawer.

### Best Buy
- Purpose: cheapest allowed landed cost for product + site. Layout: left controls (Product segmented, Destination site combobox, Volume input default 9,000 gal) ; right ranked table: Rank, Terminal, Supplier, Rack, Freight, Tax, Landed (bold, mono), Allocation left (number + thin bar), Why. Row 1 highlighted `ok-soft` with "Best buy" tag; rows without allocation greyed with "Allocation exhausted" and not rankable. Under table: small 7-day price chart per terminal (5 sparklines in a grid, today highlighted). "Why" opens the arithmetic drawer ("2.3417 rack + 0.0612 freight (84 km x 1.25 x rate) + 0.1840 tax = 2.5869").
- Empty (no destination): "Choose a product and a site to rank terminals." Loading: skeleton rows. Error: "Couldn't rank buying options. {reason}" [Retry]. No options: "No terminal can supply this product with allocation left. Review contracts in Setup." Success: ranked table.
- Keys: `[`/`]` previous/next product, Enter on row opens why, `c` "Create load from this option". ARIA: ranking in an ordered table, best row labelled "Best buy" via visually hidden text.

### Dispatch Board
- Purpose: assign loads to trucks and times with live checks. Layout: tray + board as specified in 2; top toolbar: date chip (fixed "today 04:00 to tomorrow 04:00"), "Auto-suggest loads", legend (green/amber/red), count of unassigned.
- Empty: tray "All reorder windows are covered. No loads to place." and lanes show faint drop hint "Drop a load here". Loading: skeleton lanes. Error: board banner "Couldn't load the plan. {reason}" [Retry]; evaluate failure: chips replaced by "Check unavailable" (neutral) and drop still allowed with a warning toast "Placed without a check. Retry the evaluation from the load menu." Success: toast "L-1042 placed on T-04 at 06:45".
- Keys: as keyboard mode above; `Delete` unassigns selected load (back to tray, toast with Undo). ARIA: board `role="application"` with label "Dispatch board"; lanes `role="group"` labelled by truck; cards in DOM order by lane then start time.

### Loads
- Purpose: execution tracking planned > dispatched > loaded > delivered. Layout: status filter chips with counts (All, Planned, Dispatched, Loaded, Delivered), table: Load, Status pill, Product, Terminal > Site(s), Truck, Start, Gallons, Landed $/gal, Total $. Row Enter opens detail drawer: compartments table, sites, cost breakdown (rack, freight, tax, total cents), status timeline (vertical, timestamps), primary action "Advance to Dispatched".
- Empty: "No loads yet. Place suggested loads on the Dispatch Board." [Open Dispatch]. Loading: skeleton rows. Error: "Couldn't load loads. {reason}" [Retry]. Success: after advance toast "L-1042 is now Dispatched". Delivering: toast "L-1042 delivered. Tank levels updated." Invalid transition: "L-1042 can't move to Delivered before it is Loaded."
- Keys: Up/Down, Enter drawer, `a` advance selected load (confirm modal only for Delivered: "Mark L-1042 delivered? 9,000 gal will be added to inventory."), `1 to 5` filter. ARIA: status pill text always present, timeline is an ordered list.

### Simulator & Setup
- Purpose: drive the demo clock and view reference data. Layout: top "Simulator" card: sim clock (large mono "Mon 23 Nov 06:00"), buttons "+1 h", "+6 h", "Reset seed" (danger secondary, confirm modal "Reset the simulation to the seed data? Loads and readings will be replaced."), last step log (what happened: "3 deliveries landed, 2 tanks below safety"). Below: tabs Sites (24), Terminals (5), Trucks (6), Rack prices (today); read-only tables except Rack price cells (inline edit, $/gal 4 decimals, validation "Enter a price like 2.3417").
- Empty: n/a for seeds; tab empty: "Nothing here yet. Reset the seed to load demo data." Loading: skeleton. Error: "Couldn't step the simulator. {reason}" [Retry]. Success toasts: "Advanced 6 h. 3 deliveries landed." / "Rack price saved. Best Buy rankings updated."
- Keys: `+` step 1 h, `Shift+6` step 6 h only when focus is not in an input; inline edit Enter/Esc. ARIA: sim clock `aria-live="polite"` updates, tabs per WAI-ARIA tabs pattern.

## 4. Accessibility and motion
- Contrast: body text >= 4.5:1, semantic text on soft backgrounds >= 4.5:1 (verified in both themes by token choice). State never colour-only (icon/label/text always accompany).
- Motion 120 to 200ms ease-out-quick; `prefers-reduced-motion` removes slides and shimmers.
- Every interactive element has a visible `:focus-visible` ring; drag always has the keyboard equivalent; screen reader live announcements for evaluation results and toasts.
