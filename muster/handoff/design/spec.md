# Muster design spec

Brand: **Muster**, "muster your fleet". An open-source RMM inspired by MSP fleet consoles. No vendor names, logos or copy.
Personality: dense, calm, exact. Dark is the primary working theme; light is equally finished. Colour is reserved for state, so a screen full of green-grey with one red tile reads instantly. Accent (blue) is only for selection, links, focus and primary buttons, never for status.
Tokens: `web/src/tokens.css` (Tailwind 4 `@theme inline`). Fonts: `@fontsource-variable/inter` (UI), `@fontsource-variable/jetbrains-mono` (hostnames, ids, script output, numbers in tiles/hover). Body 13px, tabular numerals everywhere digits align. Wordmark: "muster" lowercase, Inter 600, with a 3x3 dot-grid glyph (8 dots health-0, one health-4).
Theme: `data-theme="light|dark"` on `<html>`; absent = follow OS. Toggle lives in the user menu (Light / Dark / System).
Voice: plain, active, specific. Errors say what happened and what to do. No apologies, no exclamation marks.

## Global layout
- App shell: left sidebar 216px (collapses to 52px icons below 1100px or with `[`), top bar 48px, content fills. Content never has a max width on Fleet and Alerts; Device, Automation, Patches use a 1280px max.
- Sidebar items: Fleet, Alerts (open-count badge), Automation, Patches. Bottom: connection status dot ("Live" / "Polling" / "Offline"), user menu. Active item: surface-2 fill + 2px accent left edge. `nav aria-label="Main"`, active has `aria-current="page"`.
- Top bar: page title, scope filters, `⌘K` search field (opens palette), UTC/local clock.
- Global keys: `⌘K`/`Ctrl+K` palette, `g f` Fleet, `g a` Alerts, `g r` Automation (scripts/runs), `g p` Patches, `?` shortcut sheet, `Esc` closes topmost layer. Shortcuts are disabled while focus is in an input.

## Components
**Button**: height 32 (sm 24, lg 40), radius 4, 13px/500, padding 0 12. Primary = accent fill, fg-on-accent. Secondary = surface fill, 1px line-strong. Ghost = no border, hover surface-2. Danger = crit fill, used only in confirm modals. Disabled 45% opacity, `aria-disabled`. Loading: spinner replaces icon, label stays, width fixed, `aria-busy`. Icon-only buttons need `aria-label` and tooltip. Keycap hint (`kbd`, mono 11px, surface-3) may trail the label.
**Input / textarea**: height 32, surface fill, 1px line-strong, radius 4; hover border fg-subtle; focus 2px focus ring, no border change. Error: crit border + message below in crit-fg 12px, `aria-invalid`, `aria-describedby`. Label above, 12px/500 fg-muted. Code fields use mono.
**Select**: same box as input, chevron right. Listbox popover (shadow-2, radius 6, max 320px tall), type-ahead, `role=listbox`/`option`, arrow keys, Enter selects, Esc closes. Multi-filter variant renders a chip count ("Client · 2").
**Table**: row 32px (compact 28), header 28px sticky, 11px uppercase labels (`tracking-label`, fg-subtle), 1px line row dividers, no zebra, no vertical rules. Hover surface-2; selected row accent-soft with 2px accent left edge. Numeric columns right-aligned tabular. Sortable headers are buttons with `aria-sort`. Roving-tabindex rows when keyboard-driven (Alerts, Runs). Long hostnames truncate with title; mono for hostnames.
**Drawer**: right side, 480px (full width under 640px), surface, shadow-3, slides in 200ms ease-out, no scrim on Fleet (grid stays live and clickable), scrim elsewhere. `role=dialog aria-modal=false` with Fleet, `true` otherwise. Header: hostname (mono), status badge, close. Focus moves to the header on open, returns to the originating tile on close. Esc closes.
**Modal**: 440px, radius 10, shadow-3, scrim. Title, body, footer right-aligned (secondary, then primary; danger only when destructive). `role=dialog aria-modal=true`, focus trap, initial focus on the safest control.
**Toast**: bottom-right stack, max 3, 320px, surface + shadow-2 + 3px left stripe in semantic colour. Auto-dismiss 5s (errors persist until dismissed). `role=status` (info/ok) or `role=alert` (crit). Optional single action ("Undo", "View").
**Badge / severity pill**: height 20, radius pill, 12px/500, soft fill + semantic fg + 6px dot. Severity: Critical (crit), Warning (warn), Info (info). Status: Online (ok), Degraded (warn), Offline (offline). State: Open (crit outline), Acknowledged (warn), Resolved (ok). Colour is never the only signal: dot shape + text always present.
**Sparkline**: 96x24 (drawer 440x56). 1.5px stroke in chart-cpu/mem/disk, 12% area fill, last point as 3px dot, faint threshold line in chart-threshold (dashed) when a monitor applies. SVG with `role=img` and `aria-label` such as "CPU last 24 hours, now 91 percent, peak 97 percent".
**Command palette**: `⌘K`. 560px, top-third centered, scrim. Input with `role=combobox`, results `role=listbox`. Sections: Devices (hostname, client, status dot), Pages, Actions ("Run script on ...", "Switch theme"). Fuzzy match with highlighted characters, arrow keys move, Enter opens, `⌘Enter` opens in Fleet drawer, Esc closes. Recent devices shown when empty. Empty: "No device, page or action matches '{q}'."
**Nav/sidebar**: above. **Tabs**: underline style, `role=tablist`, arrows switch, Home/End.

## SIGNATURE: Live fleet health grid
- **Tile**: 22x22px square (Comfortable, default), radius 3, gap 4px (240 devices in 6 client sections fit one 1440x900 screen with the alerts panel). Density toggle: Compact 14px / Comfortable 22px / Large 30px (large shows 2-letter role glyph and CPU number).
- **Grouping**: one section per client, ordered by worst health then name. Section header row: client name (13px/600), device count, a status tally (e.g. "3 critical · 2 offline") in semantic colours, collapse chevron. Within a section tiles sort by worst health descending then hostname, so trouble collects at the start.
- **Colour logic**: fill = health-0..4 from the worst of (CPU %, memory %, disk used %) mapped by bands: <60 -> 0, 60-75 -> 1, 75-85 -> 2, 85-93 -> 3, >=93 or any open Critical alert -> 4. Degraded status adds a 2px health-degraded-ring inset border. Offline = health-off with a diagonal hatch (45deg, 1px fg-subtle at 40%), never a colour alone. Servers get a 6px notch (top-left corner cut) so role is visible without hovering. Open alert count >0 adds a 4px dot top-right (surface colour with crit centre).
- **Pulse**: when an alert opens on a device, its tile plays `tile-pulse` (expanding crit ring, 1.6s x 3) and `tile-changed` flash. Pulses are queued (max 8 concurrent) so an incident burst doesn't strobe. Legend row at the bottom of the header explains colours and hatch.
- **Hover card** (after 120ms, anchored to tile, flips at edges, shadow-2, 260px): hostname (mono), client, OS + role icons, status badge, three metric rows (CPU/MEM/DISK free with 96x24 sparkline and value), open alerts as severity pills with monitor names, "last seen 12s ago". Not shown on touch. Also shown on keyboard focus after 300ms. `role=tooltip`, tile has `aria-describedby`.
- **Click / Enter / Space**: opens the Device drawer (sparklines, alerts, quick actions: Run script, Open full page). Shift-click toggles multi-select (accent outline), selection bar appears: "{n} selected · Run script · Clear".
- **Keyboard**: the grid is ONE tab stop (roving tabindex). Arrow Left/Right move within a row, Up/Down move by visual row (across wrapped lines, spilling to the next client at its section edge), Home/End first/last tile in the section, Ctrl+Home/End first/last overall, PageUp/PageDown jump a client section, Enter/Space open drawer, `x` toggles selection, `a` extends focus to next alert tile, `/` focuses filter, Esc clears selection.
- **ARIA**: container `role=grid`, `aria-label="Fleet health, 240 devices"`, `aria-rowcount`/`aria-colcount` computed from the current layout (recomputed on resize). Each client section is `role=rowgroup` with a labelled header (`aria-label="Harbor Dental, 41 devices, 2 critical"`). Visual wrap rows are `role=row`, tiles `role=gridcell` with `aria-label="HD-FRONTDESK-03, Windows workstation, critical, CPU 96 percent, 1 open alert"` and `aria-selected` when selected. Live updates do not move focus; a polite `aria-live` region announces only new Critical alerts ("New critical alert: nw-db-01, disk free 4 percent").
- **Reduced motion**: no pulse; the tile gets a static 2px crit outline for 10s plus the alert dot, no flash, drawer appears without slide, colour changes are instant.
- **Live behaviour**: SSE deltas patch tiles in place; changed tiles flash 320ms. Connection state shown in the sidebar footer and as a banner when polling ("Live updates paused. Polling every 10 s.").

## Patch ring lanes
Three horizontal lanes (Canary 5%, Early 25%, Broad rest), each 28px tall bar, radius 4, track lane-pending. Segments left to right: installed (lane-installed), failed (lane-failed), pending (track). Left label: ring name + device count; right: "212 / 240 installed · 4 failed (1.9% of 10% limit)". A tick marks the failure threshold on a small gauge under the bar. Lanes fill live (width transition 320ms). States per lane: Waiting (dashed outline, "Starts after Early"), Running (animated 1px shimmer on the pending edge), Completed (check icon), Halted. Halted: the failing lane gets a crit outline and a banner above the lanes: icon + "Rollout halted at Early: 4 of 30 devices failed (13.3%), over the 10% limit." with "Resume" (secondary) and "Cancel rollout" (danger ghost). Lanes after it stay Waiting. `role=group` per lane with `aria-label="Early ring, 22 of 30 installed, 4 failed"`; bars are `role=progressbar` with valuenow/valuemax; halt banner `role=alert`. Reduced motion: no shimmer, no width transition.

## Screens
Every list screen has the four states below. Loading uses skeletons (surface-2 shapes, no spinners) matching final layout, shown after 150ms. Errors are inline panels with a Retry button, never a lone toast.

### Sign-in
Purpose: authenticate the single seeded admin. Layout: centered 360px card on bg, wordmark above, email, password, "Sign in" (lg, primary, full width), demo hint line beneath. Dark mode default follows OS.
- Empty: fields blank, hint "Demo instance: admin@muster.local / muster-demo".
- Loading: button "Signing in...", fields disabled.
- Error: "That email and password don't match. Check both and try again." (`role=alert`, focus returns to password). After 5 fails: "Too many attempts. Try again in 60 seconds."
- Success: redirect to Fleet, toast not needed.
Keys: Enter submits. ARIA: form `aria-labelledby` the heading; autocomplete `username`/`current-password`.

### Fleet
Purpose: see what is unhealthy, why, and act. Layout: top bar filters (Client, OS, Status, Tag, search "Filter hostnames", density toggle), summary strip (Online 214 · Degraded 9 · Offline 17 · Open alerts 12 as text counters that also act as status filters), then the grid. Drawer on the right.
- Empty (no devices): "No devices have checked in yet. The built-in simulator starts devices within a few seconds. If it stays empty, check MUSTER_SIMULATOR=on." Empty filter: "No devices match these filters." + "Clear filters".
- Loading: 6 client section skeletons with ghost tiles.
- Error: "Couldn't load the fleet. The API didn't respond. Retry". Stream drop: banner as above.
- Success: grid live; header shows "Updated 2s ago".
Keys: grid keys above, `/` filter, `c` client filter, `[` sidebar, `Shift+R` run script on selection.
ARIA: summary strip is `role=group` of toggle buttons (`aria-pressed`).

### Device
Purpose: one machine in depth. Layout: header (hostname mono, status badge, client, OS, role, tags, last seen, "Run script" primary), 3 metric charts (CPU, Memory, Disk free, 24 h, with threshold lines, hover crosshair readout), two-column below: Open alerts (left), Recent runs (right), Pending patches (full width table).
- Empty sections: "No open alerts on this device." / "No scripts have run here yet. Run one" / "No pending patches. This device is up to date."
- Loading: header + chart skeletons. Error: "Couldn't load HD-FRONTDESK-03. It may have been removed. Back to Fleet".
- Offline device: charts show a gap hatch and "Offline since 14:02 (last check-in 14:02:11)".
- Success: charts update on each SSE tick.
Keys: `r` run script, `Esc` back to previous list, `g f`. ARIA: charts `role=img` with summary label and a "View data table" toggle (accessible table).

### Alerts
Purpose: triage queue. Layout: split pane, left list (about 55%), right explanation pane. Filters: Severity, State (default Open), Client; sorted by severity then age. Row: severity stripe + pill, device (mono), monitor, age, state.
Right pane "Why this alert": rule in words ("CPU above 90% for 3 consecutive samples"), evidence chart of the exact samples with threshold line and the tripped points highlighted, hysteresis block ("Opens after 3 breaches. Auto-resolves after 5 healthy samples. Currently 0 of 5 healthy."), timeline (opened, acknowledged by, resolved by auto/user), actions Acknowledge / Resolve / Open device.
- Empty: "Inbox zero. No open alerts across 6 clients." with the filter chips. Filtered empty: "No alerts match these filters."
- Loading: 8 skeleton rows + empty pane. Error: "Couldn't load alerts. Retry".
- Success: acknowledging shows toast "Acknowledged HD-FRONTDESK-03 · CPU high" with "Undo"; row moves out when the filter excludes it, selection advances to the next row.
Keys: `j`/`k` move, `a` acknowledge, `r` resolve, `Enter` open device, `o` focus right pane, `x` select, `Shift+A` ack selected, `1/2/3` severity filter, `/` search.
ARIA: list is `role=listbox` with `aria-activedescendant`; right pane `aria-live=polite` region title updates on selection; new arrivals announce "3 new alerts".

### Automation
Purpose: scripts, runs, monitors. Tabs: Scripts, Runs, Monitors.
- Scripts: library table left (name, language, description), editor right (mono, 13px, line numbers, language label, no syntax-highlight dependency required). "Run..." opens a modal: device picker (client and tag filters, search, checkbox list with "Select all 41 in Harbor Dental"), preview "Will run on 12 devices", primary "Run on 12 devices".
- Runs: run table (script, targets, started, status mix "9 succeeded · 2 running · 1 failed"); selecting opens results table per device (status pill, exit code, duration) and an output pane (mono, dark surface in both themes, stderr in crit-fg). Rows stream in live.
- Monitors: table (name, metric, rule "CPU > 90%", N/M, severity, scope), edit drawer form: metric select, comparator, threshold, "Open after N breaches", "Resolve after M healthy samples", severity, scope. Helper: "Opens after 3 samples in a row (about 6 minutes at 2 s ticks)."
- Empty: "No scripts yet. Create your first script" / "No runs yet. Pick a script and a few devices." / Monitors never empty (8 seeded; "No monitors. Alerts only open when a monitor matches.").
- Loading: skeleton tables. Error: "Couldn't load scripts. Retry". Run failure per device shows the exit code and stderr tail.
- Success: toast "Run started on 12 devices" with "View" action; save toast "Monitor saved".
Keys: `n` new script, `⌘Enter` run, `⌘S` save, `g r`. ARIA: results table `aria-live=polite` limited to summary row; output pane `role=log`.

### Patches
Purpose: catalogue plus staged rollouts. Layout: tabs Catalogue, Rollouts. Catalogue table (id, title, severity pill, OS, released, devices needing it, status); "Approve" opens a modal ("Approve KB5041-3 for rollout? It deploys to Canary (5%, 12 devices) first and halts automatically if more than 10% of a ring fails."). Rollouts: left list, right rollout view with state badge (Draft/Running/Halted/Completed), controls (Start, Pause, Resume), the three ring lanes, per-ring failure threshold editor, and the failed devices list with error text.
- Empty: "No patches are waiting. Everything on the fleet is current." / "No rollouts yet. Approve a patch to start one."
- Loading: lane skeletons (3 grey bars). Error: "Couldn't load rollouts. Retry".
- Success: running lanes fill live; toast "Rollout started. Canary deploys to 12 devices."; completed shows "Completed in 38 minutes. 0 halts."
- Halted: banner as in ring lanes; Resume asks for confirmation ("Resume anyway? 4 devices in Early failed.").
Keys: `j`/`k` list, `Enter` open, `s` start, `p` pause/resume, `g p`. ARIA: see lanes.
