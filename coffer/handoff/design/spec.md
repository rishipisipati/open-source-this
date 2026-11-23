# Coffer UI spec

Tokens: `web/src/tokens.css` (Tailwind utilities: `bg-surface`, `text-muted`, `border-line`, `bg-reach-3`, `text-label-restricted`...). Never hardcode colors. Reference render: `mockup-light.png`, `mockup-dark.png` (source `mockup.html`).

## 1. Brand
- **Voice**: calm, exact, plain. Say what happened and what it affects, with numbers. No exclamation marks, no "oops", no jargon like "ACL". Sentence case everywhere. Verbs on buttons ("Grant Viewer", not "Submit").
- **Direction**: a ledger-and-vault feel. Cool stone neutrals with a green bias, one accent (verdigris), a single-hue reach ramp, rust hatching for "blocked". Dense, flat, hairline borders, shadows only on floating layers.
- **Type**: Bricolage Grotesque (display: wordmark, screen titles, big numbers, weight 600), Hanken Grotesk (UI, 13px base), JetBrains Mono (ids, paths, counts in tables, curl). Numbers in tables use `tabular-nums`.
- **Wordmark**: "coffer" lowercase in Bricolage 600, tracking -0.02em, with a 14px mark to its left: a rounded square outline split by a horizontal line (a lidded box) whose lid line is accent colored. Rail shows the mark only; sign-in shows mark + wordmark.

## 2. Shell
- Grid: nav rail 56px | content. Top bar 48px over content. Canvas `bg-canvas`, panels `bg-surface` with 1px `border-line`.
- **Nav rail** (`<nav aria-label="Main">`): mark, then Files (g f), Reach (g r), Agents (g a), Audit (g l), Policy (g p); icon 20px + 10px label under it. Active: `bg-accent-soft`, icon `text-accent-ink`, 2px inset left bar. Bottom: theme toggle (light/dark/system), shortcuts (?), user menu. Tooltips show name + shortcut after 400ms.
- **Top bar**: left screen title (display 20px); center global search (`/` focuses; 420px max; placeholder "Search files and text"; results popover grouped Files / Folders); right "View as" indicator and user avatar.
- **View as indicator**: default a quiet chip "Viewing as you (Admin)". When viewing as another principal the whole top bar gets a 2px `bg-warn` underline and the chip turns `bg-warn-soft text-warn`: "Viewing as Maya Okafor . group Contractors" with an "Exit" button (Esc exits when focus is not in an input). `role="status"`. All screens' data reflects that principal; write actions are disabled with tooltip "Read-only while viewing as someone else".
- Page widths: content fills; min supported 1100px. Below that, rail stays, side panels become drawers.
- Global shortcuts: `/` search, `g` then f/r/a/l/p navigate (1s chord window), `?` shortcut sheet (modal, grouped by screen), `Esc` closes topmost layer.

## 3. Components
Heights: controls 32px (`--size-control`), table rows 32px. Radius `rounded-md` controls, `rounded-lg` panels/modals. Focus: 2px `--c-focus` outline, 2px offset, always visible on keyboard focus.

- **Button**: primary (`bg-accent text-on-accent`, hover `accent-hover`), secondary (`bg-raised border-line-strong`), ghost (text only, hover `bg-sunken`), danger (`bg-danger text-on-accent`; destructive confirmations only). 13px/600, px-3. Icon-only buttons are 32x32 with `aria-label`. Disabled: 45% opacity, `aria-disabled`, tooltip says why. Loading: label stays, 14px spinner replaces icon, width fixed.
- **Input**: `bg-raised`, 1px `border-line-strong`, `rounded-md`, 32px; placeholder `text-faint`. Invalid: border `danger`, message below 12px `text-danger` with `aria-describedby`. Label above, 12px 600 `text-muted`.
- **Select / combobox**: input look + chevron. Listbox popover `shadow-pop`, 28px options, active option `bg-accent-soft`, selected has check. ARIA combobox pattern (`role=combobox`, `aria-expanded`, `aria-activedescendant`, `role=listbox/option`). Type to filter; Up/Down, Enter, Esc. Principal picker is a combobox with section headings People / Guests / Groups / Agents, each option shows avatar/glyph, name, secondary text (email or "12 members").
- **Table** (`role=grid` when rows are selectable, else `table`): header 28px `bg-sunken` 12px 600 caps-free, sortable headers are buttons with `aria-sort`. Rows 32px, hairline separators, hover `bg-sunken/60`, selected `bg-accent-soft` with 2px left accent bar. Roving tabindex: Up/Down/Home/End move, Enter opens drawer, Space selects, `x` toggles checkbox, Left/Right in a tree. Numeric columns right-aligned mono.
- **Drawer**: right, 440px, `bg-raised`, `shadow-drawer`, slides 180ms (`--ease-out`), `role="dialog" aria-modal="false" aria-labelledby`. Header: title, subtitle path (mono), close button. Focus moves in on open, returns to the opener on close. `Esc` closes. Content scrolls; footer actions sticky.
- **Modal**: centered 480px (`560px` for previews), scrim `rgb(0 0 0/.4)`, `role="dialog" aria-modal="true"`, focus trap, initial focus on the least destructive action. Footer: Cancel left of primary, right aligned.
- **Toast**: bottom-center stack, max 3, `bg-ink text-canvas rounded-md`, `role="status"` (errors `role="alert"`, persist until dismissed), 5s auto-dismiss, optional "Undo" action. Copy: past tense with the object, "Granted Viewer on Finance to Contractors".
- **Tabs**: `role=tablist`; underline style, active has 2px `accent` bottom border and `text-ink`; Left/Right move, automatic activation. Count badges mono 11px.
- **Label pill**: 20px high, `rounded-pill`, 11px 600, bg `label-*-bg`, text `label-*`, 6px dot of the same text color at left. Text is always the label name (never color alone). Inherited label: 60% opacity dot ring and a "inherited" `title`.
- **Role badge**: 20px, `rounded-sm`, mono 11px uppercase-free, `bg-sunken border-line`; roles previewer/viewer/editor/manager show 1-4 filled pips before the name so order reads at a glance.
- **Principal chip** (draggable): 28px pill, `bg-raised border-line-strong`, glyph (user = circle initials, guest = circle with dashed border and "ext" tag, group = two overlapping circles, agent = hexagon) + name. `cursor: grab`; `draggable`; `aria-roledescription="draggable principal"`; selected chip has accent border and `bg-accent-soft`. While dragging: a ghost copy with `shadow-drag`, original dims to 40%.
- **Trace list**: ordered list `<ol>` of steps, each: 20px step glyph on a 1px vertical connector, bold step name, 12px detail. Step kinds: Grant (accent glyph "G", "Contractors has Viewer on /Engineering"), Inherited (arrow-down glyph, "inherited through /Engineering/Platform"), Label rule (rust shield glyph, `text-blocked`, "Confidential blocks external guests"), Agent scope (circle glyph, "outside agent scope"), Result (final row, bold: "Reach: Viewer" in success or "No access" in danger/muted). Blocked step rows get the `hatch-blocked` strip (4px) at the left.
- **Empty state**: 40px line illustration-free glyph in `bg-sunken` circle, 15px 600 headline, one 13px sentence, one primary action. Left of panel, never centered in a full-screen void.
- **Skeleton**: `bg-sunken` blocks with 1.2s opacity pulse (static under reduced motion); never spinners for panels, matching row/tile geometry.

## 4. Reach map (signature)
Layout, left to right: **principal rail** (240px) | **map** (flex) | **side panel** (320px, trace/preview). Above the map the **summary strip**.

**Principal rail**: search field, then groups People / Guests / Groups / Agents (collapsible `<details>`), each a list of principal chips. Click selects the principal (sets the map subject); drag starts a grant.

**Summary strip** (map header, 64px): subject chip + "reaches 4,812 of 6,240 files (77%)"; by-label stacked bar with legend counts (Public/Internal/Confidential/Restricted, each number mono); "Exposures" count button (items where this principal reaches Confidential/Restricted via a guest or link path), opens a list in the side panel.

**Treemap**: squarified, area = file count in the folder (recursive), top level folders; Alt+click or Enter on a tile drills in one level (breadcrumb above, Backspace goes up). Tile min 56x40px; folders too small collapse into an "N more" tile. 2px gaps, `rounded-sm`.
- **Color** = share of the folder's files the subject reaches: 0% `reach-none`, 1-25 `reach-1`, 26-60 `reach-2`, 61-99 `reach-3`, 100 `reach-full`. Text on tiles uses `--c-reach-ink-light` over reach-3/full, `-dark` otherwise. Legend sits under the map.
- **Blocked**: the unreachable-because-of-a-label-rule portion is shown by `.hatch-blocked` in the tile (a rust 45deg hatch; the hatched share of tile area is shown as a bottom-aligned band of height = blocked share, min 6px). A fully blocked tile is fully hatched, ink `text-blocked`. Hatch always has a `title`/tooltip line "412 files blocked by Confidential rule".
- **Tile content**: name (13px 600), file count mono, label pill (only for Confidential/Restricted tiles to limit noise), reach % bottom right. Hidden progressively as the tile shrinks.
- **States**: hover raises a 1px `ink` outline and shows tooltip (name, count, reach %, blocked count); focus is the standard 2px focus ring; selected (trace open) has a 2px `ink` outline plus a corner notch; drop target (while dragging) has a 2px dashed `preview` outline and `bg` tint; preview delta tiles draw an additional `preview`-colored inner band showing newly reached share.
- Map is `role="application"`-free: it is a `role="grid"` of one row group with `role="gridcell"` tiles in reading order (largest first); each tile `aria-label="Finance, 840 files, Contractors reaches 0 percent, 120 blocked by label rule"`. Arrow keys move spatially (to the nearest tile in that direction), Enter selects (opens trace), `g` then Enter ("Grant...") opens the grant flow, `.` drills in, Backspace goes up.

**Drag-to-grant**: drag a chip over a tile. After 150ms hover on a tile the client debounces and calls `POST /reach/preview` (cancel in-flight on tile change). While waiting the side panel shows skeleton. On drop the tile keeps the preview state and the panel stays open.
- **Keyboard alternative**: Tab to the principal rail, arrow to a chip, Space selects it ("picked up": chip shows accent border, live region announces "Contractors picked up. Move to a folder and press Enter."); Tab into the map, arrows to a tile, Enter on a tile requests the preview for (picked chip, tile). Role select in the panel (Left/Right or select). Esc drops the chip. This is the primary path for screen readers; drag is an enhancement.
- **Preview panel** (side panel, titled "Grant preview"): subject + target "Contractors gets Viewer on /Finance"; role select (default Viewer, previewer-manager); big number row "+412 files" (display 36px, `text-accent-ink`); breakdown: "+409 Internal . +3 Confidential" by label with pills; a blocked row in rust hatch "3 Confidential blocked by rule" with expandable list and reason "Confidential blocks external guests"; "Already reachable: 18 files"; "Members affected: 7 people (2 guests)". Footer: **Commit grant** (primary, shortcut Cmd/Ctrl+Enter) and **Cancel** (Esc). Commit shows spinner, then toast "Granted Viewer on Finance to Contractors", map recolors with a 280ms crossfade, the panel returns to trace/idle. Error keeps the panel open with an inline `role=alert` message.
- Preview must be recomputed (debounced 150 ms) when role changes. The numbers are all from the API; the client never counts files.

## 5. Screens
Common: every list/table has the four states below. Loading uses skeletons. Error panel: danger glyph, title, API message, "Try again" button, request id in mono 12px. Errors never auto-dismiss.

### 5.0 Sign-in
- Purpose: authenticate. Layout: centered 360px card on `bg-canvas`, wordmark above, fields Email, Password, primary "Sign in". Footer line: "Self-hosted. Your files stay in your own storage." Demo hint (only with seed flag): "Demo: admin@fernhill.example".
- States: empty (default); loading ("Signing in", button spinner, fields disabled); error `role=alert`: "Email or password is incorrect. Check both and try again." / network: "Can't reach the Coffer server. Check that it is running."; success: redirect to Files.
- Keys: Enter submits; autofocus Email. ARIA: `<form aria-labelledby>`, errors linked by `aria-describedby`.

### 5.1 Files
- Purpose: browse, classify, share. Layout: tree rail 260px | file table | drawer 440px (opens on Enter/click). Toolbar above table: breadcrumb, Upload, New folder, Share, search-in-folder filter.
- Table columns: Name (icon + name), Label (pill), Size, Modified, Access (count of principals, mono). Folders first. Sort by header or `s` cycles.
- Drawer tabs: Preview (text/markdown/csv; others "No preview for this file type. Download to open."), Access (principals with role badge and one-line why, expandable to trace; "View as" action per row), Label (radio picker with rule summary; changing shows an impact preview before Save), Links (list, create, revoke; blocked links show `hatch-blocked` strip and "Blocked by Confidential rule").
- Share flow: modal with principal combobox + role select; below it a live preview block (same content as the Reach preview panel); button "Grant Viewer".
- States: empty folder: "This folder is empty" / "Upload files or create a folder. Files stay in your own storage." [Upload]. No source: "No storage connected" / "Add a source on the Policy screen." Loading: 8 skeleton rows. Error: "Couldn't load this folder". Success toasts: "Uploaded 3 files", "Renamed to Q3 close", "Moved Q3.csv to trash".
- Keys: Up/Down rows, Left/Right collapse/expand tree, Enter open drawer, `n` new folder, `u` upload, `r` rename (F2 too), Del soft delete (confirm modal "Move 2 items to trash?"), `s` share, `l` label, Esc closes drawer. ARIA: tree `role=tree/treeitem aria-expanded`, table `role=grid`, drawer `role=dialog`.

### 5.2 Reach
- See section 4. Empty (no principal chosen): map area shows "Pick someone to see what they can reach" / "Select a person, guest, group or agent on the left, or drag one onto a folder to preview a grant." Loading: tile skeleton (static squarified blocks). Error: "Couldn't compute reach for Maya Okafor". Success: map plus summary.
- Keys: `[` and `]` move through principals, `Enter` trace, `Esc` cancel preview, `Cmd/Ctrl+Enter` commit, `/` principal filter (when rail focused). ARIA: rail `role=listbox aria-label="Principals"`, side panel `role=complementary aria-live=polite` for preview updates, map as in section 4.
- Trace panel (click/Enter on tile): folder name, path, label pill, "Maya Okafor reaches 0 of 840 files", then Trace list; file-level toggle "Show files" lists top 20 files with their own reach.

### 5.3 Agents
- Purpose: create agents and test them. Layout: left list (280px: name, owner, scope chips, 7-day query count); right tabs: Console | Receipts | Token API.
- Create agent: modal with Name, Owner (combobox), Scope folders (multi-select tree). The token is shown once in a mono box with Copy: "Copy this token now. Coffer stores only a hash."
- Console: query input + "Run as Support assistant" (Cmd/Ctrl+Enter). Results: file, snippet with highlighted match, label pill; "Withheld" strip with reason counts: "5 label blocks agents . 12 outside agent scope . 2 owner lacks access" (each is a link into the receipt). Receipt link "Receipt #r_8f2c".
- Receipts tab: table (time, agent, query, returned, withheld) + drawer detail with returned file ids and withheld by reason.
- Token API tab: curl snippet in a mono block with Copy ("curl -H 'Authorization: Bearer $COFFER_TOKEN' ...").
- States: no agents: "No agents yet" / "An agent is an identity with an owner and a folder scope. Create one to test what an AI client could see." [Create agent]. Console idle: "Run a query to see what this agent can reach." No results: "No files matched. 14 were withheld" with breakdown. Loading: 3 skeleton result rows. Error: "Query failed".
- Keys: `n` new agent, `/` focus query, Cmd/Ctrl+Enter run, `c` copy token/curl. ARIA: results `role=list`, console form `role=search`, tabs as above.

### 5.4 Audit
- Purpose: who did what. Layout: filter bar (Action multiselect, Actor combobox, Date range from/to + presets 24h/7d/30d), table (Time, Actor, Action, Target, Detail summary), detail drawer with formatted JSON (mono, collapsible).
- Action cells use a 20px tag; label changes and blocked events highlight (`text-warn`, `text-danger`).
- States: empty (no events at all): "No activity yet" / "Shares, label changes and downloads are recorded here." Filtered empty: "No events match" [Clear filters]. Loading: 10 skeleton rows. Error: "Couldn't load the audit log". Pagination: "Load more" button at the end, "Showing 100 of 312".
- Keys: Up/Down, Enter drawer, `f` focus filters, Esc closes. ARIA: table `role=grid`, filter group `role=search`, live count `aria-live=polite`.

### 5.5 Policy
- Purpose: set label rules and manage sources. Layout: two panels. **Rule matrix**: rows Public/Internal/Confidential/Restricted (label pill), columns External guests, AI agents, Share links; cells are switches (`role=switch`, labels "Allow"/"Block" shown as text next to the switch, block uses rust). Changing a cell does not save: it marks the cell with a `preview` dot and opens a bottom bar "Confidential: block agents. 38 files become unreachable for 3 agents." with **Save rule** / **Discard** (Esc). Preview is debounced 150ms from the API; multiple pending changes show a combined list.
- **Sources**: cards: name, kind (local/s3), root path (mono), files indexed, last scan "Scanned 4 min ago: 12 added, 3 changed, 1 removed", [Scan now] (spinner, then toast "Scan finished: 12 added, 3 changed, 1 removed").
- States: loading skeleton matrix; error "Couldn't load policy"; no sources: "No source connected" / "Point Coffer at a folder or S3 bucket. Nothing is copied or moved."; success toast "Saved Confidential rule".
- Keys: Arrow keys move between matrix cells, Space toggles, Cmd/Ctrl+S saves pending, `s` Scan now when Sources focused. ARIA: matrix `role=grid` with row/column headers; pending bar `role=region aria-live=polite`.

## 6. Accessibility baseline
Contrast >= 4.5:1 for text (tokens validated for light and dark; `faint` is decoration only). Color is never the only signal: labels carry names, reach carries percentages, blocked carries hatch plus text. All interactive elements reachable by keyboard; visible focus; `prefers-reduced-motion` zeroes durations (tokens handle it). Min hit target 28px (rail 40px).
