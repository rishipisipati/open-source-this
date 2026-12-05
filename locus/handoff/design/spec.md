# Locus design spec

Mood: graph paper at dusk. Cool violet-tinted neutrals, hairline structure, one indigo accent, tabular mono numerals. Calm chrome so the curves are the loudest thing on screen. Reference render: `mockup-light.png`, `mockup-dark.png` (source `mockup.html`). Tokens: `web/src/tokens.css` (names unchanged from the starter; new ones listed in section 1).

## 1. Foundations
- **Fonts (npm):** `@fontsource-variable/hanken-grotesk` (UI) and `@fontsource-variable/spline-sans-mono` (expression input, numbers, kbd). Import both in `main.ts`. Families: "Hanken Grotesk Variable", "Spline Sans Mono Variable".
- **Type scale (px):** 11 axis/kbd, 12 caption/badge, 13 base UI, 15 body/inputs in forms, 18 modal title, 22 screen title, 28 hero/empty. Expression input is mono 14/22, tracking -0.02em. Numbers anywhere use `.num` (tabular, slashed zero).
- **Space:** 4px grid. Row padding 8px, panel padding 12px, card gap 16px, modal padding 20px.
- **Radius:** 4 chips/kbd, 6 buttons/inputs, 10 cards/popovers/modals. Round only swatches, play button, badges (pill).
- **Elevation:** hairline borders first. shadow-1 cards on hover, shadow-2 menus/zoom/tooltips, shadow-pop popovers, shadow-3 modal/palette.
- **Motion:** 90ms hover/press, 160ms popover/toast/drawer, 260ms modal and history overlay crossfade; ease `--ease-out-quick`. No motion on curves except slider playback. All durations collapse under reduced-motion.
- **New tokens:** `curve-1..8`, `canvas`, `grid-minor`, `grid-major`, `axis`, `axis-label`, `poi`, `poi-hover`, `trace`, `--canvas-fill-opacity` (0.16 light, 0.22 dark), `shadow-pop`, `radius-xl`, `duration-*`, `ease-in-out-soft`, `--layout-expr-panel` (380px), `--layout-topbar` (44px). `chart-1..4` alias `curve-1..4`.
- **Curve order (colour-blind safe in sequence):** 1 blue, 2 orange, 3 green, 4 magenta, 5 sky, 6 ochre, 7 slate, 8 vermilion. New rows take the lowest unused number. Colour is never the only cue: swatch shows the row number, and Row menu > "Line style" offers solid/dashed/dotted.
- **Curve widths:** 2.5px default, 4px for the hovered or selected row's curve, 1.5px for table/regression helper lines, 2px dotted at 22% opacity for a ghost (history overlay, previous slider position). Round caps and joins. Points: 6px dot with 2px canvas-coloured ring.
- **Inequality fill:** curve colour at `--canvas-fill-opacity`, no stroke on the fill, boundary stroked as a curve (dashed for strict `<` `>`).

## 2. Brand
- **Name:** Locus. Voice: precise, calm, a little playful ("Nothing plotted yet. Type y = x^2 to start.").
- **Logo (inline SVG, 24x24):** rounded square (rx 6) filled `accent`; inside a faint crosshair (1px, ink-inverse at 35%), a sine arc `M4.5 16.5 C8 16.5 8.5 7.5 12 7.5 S16 16.5 19.5 16.5` stroked 2px ink-inverse with round caps, and a 2.2px dot at the origin (12,12): a point on a curve. Wordmark "Locus" Hanken 700 15px, tracking -0.01em, gap 8px. Favicon is the mark alone. `Logo.svelte` takes `size` and `wordmark` props; `currentColor` is not used, fills use tokens so it works in both themes.
- Footer/embed credit: "Made with Locus" with the mark at 14px.

## 3. Components
**Button** (h 32 md, 28 sm, radius 6, 13px/600). Primary: accent bg, ink-inverse text, hover accent-hover. Secondary: surface bg, 1px line-strong border, hover surface-2. Ghost: transparent, ink-2, hover surface-2. Danger: danger bg only inside ConfirmDialog. Icon buttons are square 32/28 with `aria-label`. Loading shows Spinner and keeps width; `aria-busy`. Disabled uses `aria-disabled`, 45% opacity, no hover. Focus: 2px focus outline, 2px offset.

**Input / Select** (h 32, radius 6, surface bg, 1px line-strong, 13px; placeholder ink-3). Hover border ink-3. Focus: border accent plus 2px focus ring. Invalid: danger border, message below in 12px danger with an icon and `aria-describedby`. Label above, 12px/600 ink-2. Select uses a native `<select>` styled the same with a chevron.

**Table** (dense, 36px rows, header 32px with 11px uppercase ink-3 labels, tracking .06em). Hairline row dividers only, no zebra; hover surface-2; sticky header; numeric columns right-aligned `.num`. Sort header shows an arrow and `aria-sort`. Selected row: accent-soft bg.

**Drawer** (right, 360px, surface, shadow-3, scrim 40% ink). Used for the row menu on narrow widths and mobile expression list (bottom sheet, 70vh). Focus trapped, Esc closes, focus returns to trigger.

**Modal** (width 480, radius 10, padding 20, shadow-3, scrim 40%). Title 18/600, body 13, actions right-aligned, primary rightmost. ConfirmDialog: width 400, destructive primary is danger; default focus on Cancel.

**TopBar** (44px, surface, bottom hairline). Left: Logo, divider, breadcrumb ("Library /") and editable title. Centre: save state ("Saved just now" with ok dot; "Saving..." spinner; "Offline, will retry" warn dot; "Conflict" danger). Right: "Search commands" ghost button with Kbd Ctrl K, Snapshot (Ctrl S), History, Share (primary), ThemeToggle, avatar menu (Sign out). Under 900px: ghost buttons collapse into the Ctrl K palette and a "..." menu.

**Tabs / Segmented** (h 28, radius 6, surface-3 track, active segment surface with shadow-1). Tabs underline variant: 2px accent underline, `role=tablist`, arrows move, Home/End jump.

**Badge** (pill, 11px/600, h 18). Variants: neutral (surface-3), accent-soft, ok-soft, warn-soft, danger-soft. Examples: "Auto", "Snapshot", "Public", "Sample".

**Kbd** (mono 10.5px, 1px line-strong border with 2px bottom, radius 4, surface-2). **Skeleton** shimmers surface-2 to surface-3 at 1.2s; static under reduced motion. **Spinner** 14px ring, accent, 700ms. **EmptyState** (icon 40px drawn from the graph motif in ink-3, title 15/600, one line, one primary action). **ErrorState** (danger-soft icon, what failed, how to fix, "Try again" button, request id in mono 11px).

**ToastHost** (bottom-centre, 360px max, surface, shadow-2, 1px line, 16px status icon, no side stripe). `role=status` (error: `role=alert`), 5s, pauses on hover, optional "Undo". Max 3 stacked.

**Command palette** (Ctrl K; width 560, top 15vh, shadow-3, radius 10). Input row h 44, results grouped (Actions, Graphs, Examples, Theme), 36px rows with Kbd hints right, active row accent-soft. `role=combobox` + `listbox`, `aria-activedescendant`. Empty: "No command matches "{q}". Try "history" or "share"."

### ExpressionRow (new)
Grid `44px 1fr 28px`, min-height 56, padding 8, bottom hairline; active row surface-2.
- **Gutter:** 22px swatch circle in the curve colour with the row number (10.5px mono, ink-inverse). Click or Space toggles visibility; hidden = 2px line-strong ring, no fill, `aria-pressed=false`, label "Show curve 3". Rows with a slider only show a neutral grey swatch.
- **Input:** plain text, mono 14. Caret accent. No autocomplete popups; Tab accepts a hint fix. Placeholder "Type math, e.g. y = sin(x)".
- **Preview line** under the input: KaTeX (serif math, ink-2, 15px) from the API's latex; hidden when it equals the input; `aria-hidden` (the input is the accessible text).
- **Error:** wavy 1.5px danger underline under the exact span; below it the message in 12px danger and a hint line in ink-2 ("Hint: add ")" at the end, or press Tab to apply the fix."). Swatch becomes hollow. `role=alert` on first appearance only; input gets `aria-invalid` and `aria-describedby`.
- **Slider sub-row** (a bare `a = 1.5`): value input, 4px track (surface-3) with accent fill and 14px thumb, min/max numbers at the ends, play/pause 24px circle, and a chip row `min -5 | step 0.1 | max 5` (editable mono chips). Speed menu in "...": 0.5x, 1x, 2x. Track is `role=slider` with `aria-valuemin/max/now/valuetext`; arrows step, Shift+arrows x10, Space toggles play.
- **Undefined variable:** inline action "Add slider for k" (Enter accepts).
- **"..." menu:** Duplicate, Line style, Hide, Delete (Del on an empty row). Kinds with extras (table, regression) render inside the same row, see Regression card.

### GraphCanvas (new)
- **Canvas** fills right pane, bg `canvas`. Minor grid every 0.5 unit-step (`grid-minor`, 1px), major every 1 (`grid-major`); step adapts to zoom on 1/2/5 multiples and always lands 60-120px apart. Axes 1.5px `axis`. Labels 11px mono `axis-label` with a 4px canvas-coloured halo, placed beside the axis and clamped to the viewport edge when the axis scrolls off; "0" at the origin bottom-left.
- **POI dots:** 4.5px grey `poi` with 2px canvas ring, 5.5px and `poi-hover` accent on hover/focus; 16px invisible hit area. Labelled POIs show "(2.73, 0)" mono 12px with a halo.
- **Trace:** hover or arrow-key (when canvas focused) snaps to the nearest curve. Vertical dashed `trace` line at 25%, 6px ring in the curve colour, tooltip (surface, 1px line-strong, radius 8, 12px) with coloured dot, expression, and `(x, y)` mono. Left/Right move 1px-step along x (Shift = 10), Up/Down switch curve, Esc leaves trace.
- **Overlay chips** top-left: viewport range and "Evaluated in 18 ms" (pill, surface, 12px ink-3). When truncated: warn chip "Partial result, some curves simplified". While refetching: 2px accent progress line along the canvas top edge.
- **Zoom controls** bottom-right: vertical group 34px buttons (+, -, Home). Home resets the saved viewport and is the only accent-coloured control. Tooltips: "Zoom in +", "Zoom out -", "Reset view Home".
- **Description card** bottom-left (max 520, surface 88%): bold "Description" then the server text; collapsible (Alt+D); also `aria-describedby` of the canvas.
- Canvas element: `role=application` `aria-label="Graph canvas"` `tabindex=0`; the SVG overlay has `role=img` with the description.

### POI explanation popover (new)
Width 292, surface, 1px line-strong, radius 10, shadow-pop, 10px arrow toward the dot; opens flipped to stay in view. Header: kind ("Root", "Minimum", "Intersection", "y-intercept") plus Kbd Esc. Big value 18/600 mono ("x ≈ 2.7321"). Definition list (12px, label ink-3 left, mono value right): Curve, Method (Brent), Bracket, Iterations, Residual |f(x)|; intersections show "Solved: f(x) - g(x) = 0" in place of Curve. Actions: "Label point" (primary), "Copy value". `role=dialog`, focus moves in, Esc returns focus to the dot.

### Regression card (new)
Lives under the table row, surface-2, radius 10, padding 12. Title line `y1 ~ m x1 + b` mono. Parameters as chips: `m = 2.0413 ± ...` shown as `m  2.0413` mono 14. Big R² tile ("R² 0.9987", ok badge when >= 0.95, warn below 0.8). Segmented tabs "Fit | Residuals | How it was found". Residuals: mini table (36px rows) x, y, predicted, residual with right-aligned numbers, 5 rows then "Show all 12". How it was found: "Levenberg-Marquardt, start m=1, b=0, 9 iterations, converged (step < 1e-10)". Failure: danger-soft card "Fit did not converge after 100 iterations. Try a closer starting guess by adding sliders."

### Graph card (new)
Width flexible (min 240), radius 10, 1px line, surface; thumbnail 16:10 (engine SVG on `canvas` bg, 1px bottom hairline); title 13/600 one line ellipsis; meta "Updated 3 days ago" 12px ink-3; Badges "Public"/"Sample". Hover shadow-1 and a "..." button (Duplicate, Rename, Delete). Whole card is a link; focus ring on the card.

### History version list + overlay legend (new)
List item 56px: Badge (Snapshot/Auto), label or "Auto checkpoint", time mono 12px, expression count. Selected: accent-soft. Group by day. Rename in place (F2). Overlay legend (top-left of preview, pill group): "Current" solid line sample, "Version 4" 2px dotted ghost line at 40% plus a segmented control Overlay | Side by side | Only this version. Diff panel lists rows as `+` added (ok-soft), `-` removed (danger-soft), `~` changed with before/after mono; each line has text prefix, not colour only.

### Share modal (new)
Title "Share this graph". Switch row "Anyone with the link can view" (`role=switch`). When on: read-only URL field plus "Copy link"; Tabs "Link | Embed"; Embed shows a read-only mono textarea with the iframe snippet and "Copy snippet"; note "Viewers can pan, zoom and play sliders. They cannot change your graph." When off: "Only you can open this graph." Copy gives toast "Link copied". Done button closes.

## 4. Screens
Global shortcuts: Ctrl K palette, Ctrl S snapshot, `?` shortcut sheet. Breakpoints: >=1024 two panes; 640-1023 panel 320 and overlay; <640 canvas full with a bottom sheet for expressions.

### Library `/`
Purpose: find, open, create graphs. Layout: TopBar; content max 1200, padding 24; title "Your graphs" 22/600 and "New graph" primary (N); search input 320 (`/` focuses); grid of Graph cards (auto-fill min 240, gap 16); below, "Start from an example" row of 5 example cards (Sine transformations, Projectile motion, Polar roses, Heart curve, Cooling cup of tea (sample readings)).
- Empty: "Nothing plotted yet" / "Create a graph or start from an example below." [New graph]
- Loading: 8 card skeletons (thumbnail block + 2 lines), `aria-busy`.
- Error: "Could not load your graphs" / "The server did not answer. Check that Locus is running, then try again." [Try again]
- Success: grid; search with no match: "No graph matches "{q}"" / "Check the spelling or clear the search." [Clear search]
- Delete: ConfirmDialog "Delete "{title}"?" / "This removes the graph and its history. This cannot be undone." [Cancel] [Delete graph]. Toast "Graph deleted" + Undo for 8s.
- Keys: N new, / search, arrows move through cards, Enter opens, Del delete, D duplicate.
- ARIA: grid is `role=list`; card is `role=listitem` link named "{title}, updated {time}"; search `role=search`.

### Workspace `/g/:id`
Purpose: author and explore. Layout: TopBar 44; expression panel 380 (resizable 280-560 via separator, arrows 16px, double-click resets), header "Expressions . N" 11px uppercase; list scrolls; footer "Add expression (Enter)"; canvas fills the rest.
- Empty (no rows): one blank active row, canvas shows axes only and a centred hint "Type y = x^2 to draw your first curve." with an "Or try an example" ghost button.
- Loading: panel 4 row skeletons, canvas grid with centred Spinner "Loading graph".
- Error: load failure ErrorState "Could not open this graph" / "It may have been deleted, or the server is unreachable." [Back to library] [Try again]. Evaluate failure: banner over canvas "Could not evaluate. Showing the last good result." [Retry]. Rate limit: "Too many requests. Slow down for a few seconds." Save conflict: modal "This graph changed elsewhere" / "Reload to see the newer version, or save yours as a copy." [Save as copy] [Reload].
- Success: curves, POIs, description, "Saved just now".
- Keys: Enter add row below; Up/Down between rows; Alt+Up/Down reorder; Del on empty row deletes; Esc blur to canvas; arrows pan 40px (Shift 200); + / - zoom; 0 or Home reset view; Space toggles the focused slider's play; T trace; Ctrl+Z/Ctrl+Shift+Z undo/redo; Ctrl S snapshot ("Name this snapshot" optional, toast "Snapshot saved").
- ARIA: panel `role=region` "Expressions"; list `role=list`; separator `role=separator` with `aria-valuenow`; canvas as above; live region (`aria-live=polite`) announces the updated description at most once per 2s.

### History `/g/:id/history`
Purpose: compare and restore. Layout: left list 320; centre preview (overlay canvas, same GraphCanvas, read-only); right diff 300 (collapses under 1200).
- Empty: "No versions yet" / "Press Ctrl S in the workspace to save a snapshot. Locus also saves a checkpoint when you pause." [Back to graph]
- Loading: list skeleton rows, preview Spinner.
- Error: "Could not load history" / "Try again, or go back to the graph." [Try again]
- Success: selected version previewed ghosted under the current one; [Restore this version] primary opens ConfirmDialog "Restore version {n}?" / "Your current graph is saved as a snapshot first, so you can undo this." Toast "Version restored".
- Keys: Up/Down select, Enter restore dialog, F2 rename, Esc back to the workspace, O cycles overlay mode.
- ARIA: list `role=listbox` with `aria-selected`; preview labelled "Version {n} compared with current".

### Shared view `/s/:slug`
Purpose: read-only viewing. Layout: slim TopBar (Logo, title, "Make a copy" if signed in, theme toggle), read-only expression list 320 (collapsible, no inputs, sliders live), canvas with zoom controls.
- Empty: graph with no expressions: "This graph is empty." Loading: panel skeleton, canvas Spinner. Error 404: "This link is not shared" / "The owner may have turned sharing off." [Go to Locus]. Error 5xx: "Could not load this graph" [Try again].
- Success: banner chip "Read-only. Your changes are not saved." Keys: same canvas keys; Tab reaches sliders; Ctrl S disabled. ARIA: list `role=list` read-only text rows; canvas as workspace.

### Embed `/embed/:slug`
Purpose: iframe-friendly. No top bar. Canvas full-bleed; expression list becomes a collapsible overlay (top-left "Expressions" button, closed by default, only sliders shown inline as a compact pill stack bottom-left); zoom and Home bottom-right; bottom-right under them, "Made with Locus" link (11px, mark 14px, opens `/` in a new tab, `rel=noopener`). Respects `prefers-color-scheme` and `?theme=light|dark`.
- Empty: "Empty graph". Loading: canvas Spinner. Error: "This graph is not available" with the credit link still visible. Success: plot. Keys: canvas keys, no palette. ARIA: `main` labelled with the graph title; same canvas semantics.

### Sign-in
Purpose: seeded users only. Layout: centred 360px panel on bg, graph-paper grid watermark in `grid-major` at 40% behind; Logo 32, title "Sign in to Locus" 22/600, fields Email and Password, primary "Sign in" full width; footer ink-3 "Self-hosted instance".
- Empty: blank form, Sign in disabled until both fields are filled. Loading: button spinner "Signing in", fields read-only. Error: danger-soft alert above the form "Email or password is not right." (no hint which); rate limited: "Too many attempts. Try again in {n} seconds." Success: redirect to Library.
- Keys: Enter submits, Tab order email, password, button. ARIA: `<form>` labelled, error `role=alert` and `aria-describedby` on the fields, autofocus on email.

## 5. Accessibility rules
Contrast >= 4.5:1 for text, >= 3:1 for curves, POIs and focus rings on `canvas`. Every icon-only button has a label. Focus ring never removed. Touch targets >= 32px (36px under 640). Slider playback pauses under reduced motion until pressed. Graph description is always available as text; keyboard users can do everything pointer users can (pan, zoom, trace, open a POI with Enter on a focused dot, Tab cycles dots in x order).
