# Hashmark design spec

Tokens: `web/src/tokens.css` (names unchanged from the template + `code-1..10`, `code-ink`, `pitch-*`, `playhead`, `lane`, `lane-alt`, `lane-head`, `selection`, `ruler-tick`, `font-display`, `--lane-h`, `--lane-head-w`). Mockup: `mockup.html`, `mockup-light.png`, `mockup-dark.png`.

## Brand
Dark-first analysis suite: cool blue-black neutrals, one teal accent (`accent`), one red-orange reserved for the playhead (`playhead`), 10 code colours that only appear on bars/buttons/matrix chips. Crisp, dense (13px base, 4px grid, 4-6px radii, hairline borders, almost no shadow outside overlays). Logo: component `Logo`, Space Grotesk wordmark "hashmark" lowercase, mark = three short ticks of rising height. Numbers, timecodes, hotkeys always `.num` (JetBrains Mono, tabular). Headings use `font-display`. Copy is plain and imperative; empty states tell the next action.

**Fonts to install (Frontend):** `@fontsource-variable/inter`, `@fontsource-variable/space-grotesk`, `@fontsource-variable/jetbrains-mono`. In `main.ts`: import `@fontsource-variable/inter`, `@fontsource-variable/space-grotesk`, `@fontsource-variable/jetbrains-mono` (family names "Inter Variable", "Space Grotesk Variable", "JetBrains Mono Variable").

**Code colours:** `code-N` fill is the same in both themes and ALWAYS carries dark ink `text-code-ink` (>= 7:1). In light theme add `box-shadow: inset 0 0 0 1px rgb(0 0 0/.28)` to bars/buttons. A code button stores `color_token: "code-1".."code-10"`. Never colour by hue alone: bars show the code name when wide enough, otherwise lane header carries it; matrix cells show numbers.

## App shell
`TopBar`: Logo, nav tabs (Sessions, Playlists, Code windows; Code and Analyze appear as a session breadcrumb "Sessions / Spring Cup v Harbor FC" with `Segmented` Code | Analyze when inside a session), theme toggle, user menu. Full-bleed workspace (no max width) on Code/Analyze/Playlist editor; max 1100px centred on Sessions/Playlists/Code windows lists.

---
# Product components

## Player (Code screen, left/top)
- 16:9 stage, `bg-black`, radius-md, in a `surface` panel. Source is `<video>` (Range-served) or sim `<canvas>` (see Pitch). Both expose the same transport API: `time_ms`, `playing`, `rate`, `seek(ms)`.
- Overlay top-left: session clock chip `.num` "12:34.560" (text-clock, `bg-black/60` text-white). Top-right: period Badge ("1st half"). Telestration SVG overlay sits above stage when viewing a clip.
- Transport bar under stage (height 44): `|<` prev instance, `<` step -1 frame, Play/Pause (primary, 36px), `>` step +1 frame, `>|` next instance, speed `Select` (0.25x 0.5x 1x 1.5x 2x), timecode `12:34.560 / 94:12.000`, volume (video only), "Follow" toggle (timeline auto-scroll, default on). Frame = 40 ms (25 fps) for sim and when video fps unknown.
- Keys (when focus is not in an input): `Space` or `K` play/pause; `J` rewind (press repeatedly: -1x, -2x, -4x; `K` stops); `L` forward (1x, 2x, 4x); `,` / `.` frame -/+; `Shift+,` / `Shift+.` -/+ 5 s; `[` / `]` prev/next instance; `Home`/`End` start/end; `?` opens shortcut Modal. Hotkeys from the active code window take precedence over letters it defines; J/K/L/Space are reserved and rejected by the Code windows editor.
- ARIA: stage `role="group" aria-label="Player"`; transport `role="toolbar"`; scrubber is `role="slider"` with `aria-valuetext="12 minutes 34 seconds"`; play button `aria-pressed`. Live region (polite) announces "Shot added at 12:34" on each hotkey.
- States: loading = Skeleton 16:9 + "Loading footage..."; video error = ErrorState inside stage, "This file can't be played. Check the format (MP4/H.264 plays everywhere) and try again." with Retry; sim loading = pitch drawn with players greyed.

## Pitch (simulator canvas)
Top-down 105x68 m, `pitch-grass` with alternating 7-stripe `pitch-grass-alt`, 2 px `pitch-line` markings (halfway, centre circle, boxes, goals). Players: 11 per side, 9 px discs `pitch-home` / `pitch-away`, shirt number 7 px dark ink inside, 1.5 px dark ring; ball 5 px `pitch-ball` with ring. Positions come from the API at 10 Hz and are linearly interpolated per frame. Possession ring: 2 px `playhead` outline on the ball carrier. Legend chips under the stage: home/away names with their colour dots (pitch colours are colour-blind safe: blue vs amber, also differ by ring: home solid, away dashed).

## CodeWindow button grid (right panel, 320-420px, resizable)
- Header: window name `Select` (switch templates), "Edit" link to Code windows. Below: label-group tabs (`Tabs`) only when the window has label groups.
- Grid: CSS grid, `repeat(auto-fill, minmax(112px, 1fr))`, gap 6. Each button 52px high, radius-sm, filled with its `code-N`, `text-code-ink`. Layout inside: name (13px semibold, 2 lines max), hotkey chip bottom-right (`Kbd`-style on `bg-black/20`, `.num` 11px), kind glyph top-right (instance = tick, toggle = switch, label = tag).
- Kinds: **instance** press creates a bar `[t-lead, t+lag]`; button flashes (80 ms scale .96) and a count chip "x14" updates. **toggle** press starts, press again stops; active state: 2px `playhead`-coloured inset ring, pulsing dot, elapsed `.num` "0:42" in place of the hotkey, `aria-pressed="true"`; exclusive-group siblings show ended state automatically when server ends the other. **label** buttons are outlined (transparent fill, 2px `code-N` border, ink text), grouped under the group name; pressing attaches to the most recent instance (highlighted in timeline with a 2px outline); selected label gets filled state and `aria-pressed`.
- Pending (request in flight): button keeps look, small Spinner replaces glyph; failure: toast "Couldn't save that instance. It was not added. Try again." and button shakes once (respect reduced motion: no shake).
- Hotkeys: single key `A-Z 0-9`, optional `Shift+`; chip shows e.g. `Q`, `Shift+1`. Hotkeys work with focus anywhere except text inputs. Buttons are real `<button>`s, `aria-keyshortcuts`, `aria-label="Shot, instance code, hotkey S, 14 so far"`.
- Empty (no window): EmptyState "No code window yet" + "Create code window". Window with no buttons: "This window has no buttons. Add some in the editor."

## Timeline (Code screen, bottom, 220-320px tall, resizable)
- Structure: ruler (24px, `.num` ticks every 1/5/10/30 s depending on zoom, `ruler-tick`), then lanes: header column `lane-head` (`--lane-head-w`: colour swatch, code name, count) + track area. One lane per code that has instances or is a toggle/instance button of the active window (empty lanes dimmed, still shown, "Show empty lanes" toggle). Lane height `--lane-h` 32px, alternating `lane` / `lane-alt`, 1px `line` separators. Vertical scroll when lanes exceed height; ruler and headers sticky.
- Bars: absolutely positioned `code-N` fill, radius-xs, min visible width 3px, text name when >= 56px (`text-code-ink`, 11px). Toggle bars are same style with a left notch glyph. Overlapping instances in a lane stack into two sub-rows (16px each) automatically.
- Interaction: click bar = select + seek to its start (double-click or `Enter` = play it from start-lead and stop at end). Drag body = no move (not supported; avoids accidental time shifts). Drag **left/right edge handle** (6px hit zone, 10px on coarse pointers, `col-resize` cursor, handle shows as 2px `ink` line on hover/focus) = trim; debounce ~150 ms then PATCH; bar shows optimistic position, reconciles to the server's authoritative instance; tooltip `.num` shows "12:34.560 - 12:41.200 (6.64 s)". Esc cancels drag. Delete/Backspace removes selected (undo toast "Instance deleted. Undo" 6 s).
- Playhead: 2px `playhead` line with 10px triangle cap in the ruler; draggable in ruler (scrub), click on ruler seeks; line fades to 60% when not following. Selection: `selection` fill behind selected bar plus 2px `accent` outline. Range selection by shift-drag on ruler (used to zoom to range or create manual instance on active lane).
- Zoom: `Ctrl/Cmd + wheel`, `+`/`-` keys, slider in a footer strip with "Fit" button; 1 s to full session span. Horizontal scroll with wheel/shift-wheel; "Follow" keeps playhead at 40% of viewport.
- Keyboard model (timeline has `role="application"` region, roving focus on bars): `Tab` enters the timeline on the selected bar (or first bar); `Left/Right` move to previous/next bar in the lane; `Up/Down` change lane (nearest-start bar); `Enter` play it; `Shift+Left/Right` trim the END by 1 frame (`Alt+Shift` = start edge; hold `Ctrl` for 1 s steps); `Delete` removes; `Esc` returns focus to player. Timeline-scope shortcuts only while focused; `[`/`]` global.
- ARIA: container `role="grid" aria-label="Coding timeline"`, lane `role="row"` with `aria-label="Shot lane, 14 instances"`, bar `role="gridcell"` `tabindex` roving, `aria-label="Shot, 12:34 to 12:41, labels Right, On target"`, `aria-selected`. Trim announces "End moved to 12:41.240" in live region.
- States: empty "No instances yet. Press a hotkey while the footage plays." (inside lanes area, centred, with the first 3 hotkeys as `Kbd`); loading = SkeletonRows as lanes; error = ErrorState "Couldn't load the timeline." + Retry; success = as above.

## Matrix (Analyze)
Table, codes as rows, label groups as column bands (each band's labels are columns; a final "No label" column). Cell shows count (large, `.num`) and total duration under it (`.num`, ink-3 "1:12"). Row header has the code swatch. Heat: cell background is `code-N` of the row at 12-35% alpha scaled by count / max-in-table (text stays `ink`). Totals row/column sticky. Metric `Segmented`: Count | Duration. Every cell is a `<button>` (`aria-label="Shot, Right: 6 instances, 0:48 total"`) that applies it as the sorter filter and scrolls to the instance list; focused cell outline `focus`. Arrow keys move between cells (grid pattern). Empty cells show a muted "0" and stay clickable-disabled.

## Sorter builder (Analyze, left rail 340px)
- Reads like a sentence: rows of **condition chips** joined by a clickable operator pill (AND / OR). Row = [NOT toggle] [code or label `Select`] x. "Add condition" button. Below: Time range (two `.num` inputs mm:ss, or "Whole match"), Period `Segmented` (All | 1st | 2nd | Extra).
- Plain-words query box at top, always visible and updated live: "Shot AND Right AND NOT Blocked, 2nd half" (`aria-live="polite"`). Chips: `accent-soft` bg `accent-ink` text; NOT chips `danger-soft`. Footer: result count "37 instances, 4:12 total", "Reset", "Save as playlist" (primary).
- Query is evaluated by the API; the UI only sends the structure. Invalid state (empty condition) disables Apply with hint "Pick a code or label for every condition."

## Telestration editor
- Opens in a Modal-sized workspace (full-width Drawer on narrow): paused frame of the clip (video frame via the same player at `time_ms`; sim frame redrawn) with an SVG overlay `viewBox="0 0 1000 562"`; shapes stored in that coordinate space (so they scale to any size).
- Left tool palette (vertical, 40px buttons, `role="radiogroup"`): Select (V), Arrow (A), Line (L), Circle (C), Text (T), Freehand pen (P), Eraser/Delete (Del). Colour swatches (6: white, `playhead`, `code-4` yellow, `code-3` green, `code-1` blue, black) and width 2/4/6 px. Top bar: Undo/Redo, "Clear all", frame timecode, "Show for" duration `.num` input (default 3 s), Cancel / Save.
- Shapes: 3 px default stroke with 1px dark halo for legibility on any footage; arrows get a filled head; selected shape shows 8 px square handles (`accent`), arrow keys nudge 1 unit, `Shift+arrow` 10 units, Del removes, Esc deselects.
- ARIA: SVG `role="img"` with `aria-label="Telestration over frame at 12:34, 3 shapes"`; shape list (visually hidden-able sidebar "Shapes (3)") lets keyboard users select/delete shapes. Saving shows toast "Telestration saved."
- States: loading frame = Skeleton; frame error = ErrorState "Couldn't load that frame." + Retry; empty = hint chip "Pick a tool and draw on the frame."

## Playlist clip list
Vertical list of clip rows (56px): drag handle, index `.num`, thumbnail (frame at start, 16:9 72px; sim = mini pitch), title "Shot - Right - On target", source session + time `.num`, duration, telestration Badge ("Drawing") when present, overflow menu (Trim, Telestrate, Remove). Reorder: pointer drag on handle with a 2px `accent` insertion line and ghost row (`ghost` fill); keyboard: focus the handle, `Space` picks up (announce "Picked up clip 2 of 5"), `Up/Down` move, `Space` drops ("Dropped at position 3"), `Esc` cancels. Row `role="listitem"` in `role="list"`; handle `aria-roledescription="sortable"`. Current clip while playing: `accent-soft` row with a "Playing" Badge.

---
# Screens

## 1. Sessions (`/`)
Purpose: library and entry point. Layout: page title "Sessions", search Input, source filter `Segmented` (All | Video | Simulated), primary "New session". Table (`Table`/`SortHeader`): Name (opponent + date line), Source Badge (Video / Simulator), Date, Instances (`.num`), Duration, row action "Open". Row click opens Code. "New session" Modal: `Segmented` Upload video | Match simulator | Practice drill; name, opponent, date, code window `Select`; video: file dropzone ("Drop a video or choose a file. MP4 plays best.") with progress; sim: seed Input with "Random" button.
- Empty: "No sessions yet" / "Upload a match video or start a simulated match to begin coding." [New session]
- Loading: SkeletonRows (6). Error: "Couldn't load your sessions." / Retry. Success: table. Upload error toast: "Upload failed. The file may be too large (limit shown in settings) or not a video."
- Keys: `N` new session, `/` focus search, `Up/Down` + `Enter` row nav (rowNav). Delete via row menu uses ConfirmDialog "Delete this session? Its footage and all coding are removed. This cannot be undone."

## 2. Code (`/sessions/:id/code`)
Purpose: live coding. Layout (workspace fills viewport below TopBar): top row = Player (flex 1) | CodeWindow grid (360px); bottom = Timeline (resizable splitter, `role="separator"`, arrow keys resize). Session header strip 40px: breadcrumb, window select, "Check my coding" shortcut (sim only, goes to Analyze score), save indicator ("Saved" / "Saving...") `aria-live`.
- Empty: new session with no instances shows timeline empty copy (above). No code window: grid EmptyState (above).
- Loading: Skeletons for stage, grid (12 tiles), lanes. Error: page ErrorState "Couldn't open this session." Retry; footage error per Player.
- Success: as mockup. Offline/conflict: toast "Your changes were saved with the server's timing." when server normalises an instance.
- Shortcuts: all in Player + Timeline + CodeWindow above; `?` lists them; `Ctrl/Cmd+Z` undo last create/delete/trim; `G` then `A` jump to Analyze.

## 3. Analyze (`/sessions/:id/analyze`)
Purpose: explainable numbers. Layout: left rail Sorter builder; centre top Matrix; centre bottom Instance list (`Table`: time, code, labels as Badges, duration, play button; row click or `Enter` plays in a docked mini Player on the right, 360px, with prev/next); sim sessions show a Practice score panel as a `Tabs` tab ("Matrix" | "Practice score") above the matrix.
- Practice score panel (sim only): "Check my coding" primary button; result tiles Precision, Recall, Mean offset (`.num`, "142 ms early/late"), tolerance Input (default 1.5 s); two lists "Missed events" and "Extra instances" each click-to-seek. Caption "Scored against the simulator's true events." Empty: "Run a check to compare your coding with what really happened." Error: "Couldn't score this session." Retry. Practice drill with no instances: "Nothing to score yet. Code this drill first."
- Empty matrix: "No instances to count. Code the session first." [Open Code]. Empty sorter result: "Nothing matches this query." [Reset]. Loading: SkeletonRows. Error: ErrorState "Couldn't run this query." Retry.
- Keys: `Up/Down` in list, `Enter` play, `Alt+Enter` add to playlist (opens playlist `Select` popover), `Shift+R` reset query.

## 4. Playlists (`/playlists`, `/playlists/:id`)
List: cards-as-rows table (name, clips count, total duration, last edited, "Present"). Empty: "No playlists yet" / "Build one from the Analyze screen: filter instances, then Save as playlist." [Go to Analyze]. Loading/Error as other lists ("Couldn't load playlists.").
Editor: left = clip list (above) 420px, right = Player/stage with telestration overlay; top bar: name Input (inline edit), "Present" (primary, full-screen, F), "Add clips" (opens Drawer of instances with sorter-lite). Present mode: full-screen black stage, auto-advance, telestration shown for its duration over the paused frame, HUD fades after 2 s: clip title + position "3 / 8"; `Space` pause, `Left/Right` prev/next clip, `Esc` exit; `aria-label="Playlist presentation"`.
Empty playlist: "This playlist has no clips. Add clips from Analyze or press Add clips." Clip failed to load: row shows `danger` Badge "Footage missing" and is skipped in Present. Delete clip: undo toast "Clip removed. Undo".

## 5. Code windows (`/code-windows`)
Purpose: edit templates. Layout: left list of windows (name, button count, "New"); right editor: window name; sections "Buttons" and "Label groups". Buttons table (reorderable like clip list): Name, Kind (`Select` instance|toggle|label), Hotkey (capture field: click, press key; shows `Kbd`; conflict inline "S is already used by Shot"), Colour (10-swatch radiogroup of `code-N`, selected swatch has check + ring), Lead s / Lag s (`.num` Inputs, instance only, hint "Window is 8 s before to 4 s after the press"), Exclusive group (`Input` with datalist, toggle only, hint "Toggles in the same group never overlap"), Label group (`Select`, label only). Live preview of the grid on the right (reuses CodeWindow grid read-only). Label groups: name + ordered label names as chip input.
- Empty: "No code windows yet" / "A code window is the set of buttons you press while coding." [New code window] [Start from football template]. Loading: SkeletonRows. Error: "Couldn't load code windows." Retry. Save: "Saved" toast; validation errors inline, Save disabled with count "2 problems".
- Deleting a window in use: ConfirmDialog "Delete this code window? Sessions keep their coded instances."
- Keys: `Ctrl/Cmd+S` save, `Alt+Up/Down` move button, `Delete` on focused row removes (confirm).

## Sign-in
Template sign-in unchanged except: Logo above the form, tagline "Code the match. Trust the numbers.", dark ground `bg`. Demo hint under the form: "Demo: admin credentials are in the README."
