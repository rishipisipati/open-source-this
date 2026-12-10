# Stile design spec

## Brand in brief
- Name Stile (a stile is the steps over a fence). Wordmark in Source Sans 3 weight 600, written "Stile". Logo component stays; recolor to accent.
- Voice: plain, second person, short. Say what happened and what to do. No exclamation marks, no emoji, no em dashes, sentence case.
- Look: warm paper background, teal accent, hairline borders, one soft shadow level for overlays only. Nothing glows, nothing is a gradient, no edge stripes, weights 400/500/600 only.
- Math is the hero: equations in JetBrains Mono, 22px, tabular; minus rendered as "−" (U+2212), times as "·" only when the server returns it.
- Motion: 150ms ease-out on color, background and width; skill bars animate width over 400ms from old value to new; all disabled by prefers-reduced-motion (tokens.css does this).

## Tokens and fonts
Values live in `web/src/tokens.css` (names unchanged). Added: `--color-mastery-0..4` and `--color-mastery-0..4-fg`, utility `text-eq` (22/32). Install exactly: `@fontsource-variable/source-sans-3` (family "Source Sans 3 Variable") and `@fontsource-variable/jetbrains-mono` (family "JetBrains Mono Variable"); import both in main.ts. Equation text uses class `num` (mono, tabular, slashed zero).
Mastery buckets for P(L): 0 below .25, 1 below .50, 2 below .75, 3 below .95, 4 at or above .95 (mastered). The number is always printed; color is never the only cue.
Semantic use: ok = accepted step, mastered. danger = rejected step, error flag. warn = struggling, idle flag. accent = focus, primary action, current item.
Spacing 4/8 scale: 4, 8, 12, 16, 24, 32, 48. Page gutter 24, card padding 16 or 24, row height 40 (dense tables 36). Radius: sm 4 for chips and kbd, md 6 for controls, lg 8 for cards, modals, drawers. Max content width 1200; solver column 720.

## Components (extend the template, no new primitives except the three marked NEW)
- Button: sizes 32 and 40. Primary (accent bg, ink-inverse text) once per view. Secondary (surface-2 bg, line border). Ghost for toolbars. Danger only in ConfirmDialog. Disabled at 50% with `aria-disabled`. Labels name the action: "Submit step", "Show hint", "Start simulator", "Save parameters". Press scale none.
- Input: 40px high, line-strong border, surface bg; label always visible above; helper text only for constraints; error text below in danger with `aria-describedby`. Equation inputs use mono 22px.
- Select, Segmented, Tabs: unchanged shape. Segmented is the flag filter on Class live. Tabs underline is 2px accent, no other decoration.
- Table: 36px rows, sticky header on surface-2, 1px row lines, numeric columns right aligned in mono, sortable header buttons with `aria-sort`. Row hover surface-2. Selected row accent-soft.
- Drawer: right side, 480px, surface, shadow-3, focus trapped, Esc closes, returns focus to the opener. Modal 480px, same rules. ConfirmDialog for destructive only.
- Toast: bottom right, 360px, role `status` (errors `alert`), 5s, one line plus optional action. Used for saved, simulator started or stopped, and network errors on polling after 3 failed ticks.
- Nav per role (TopBar, `nav aria-label="Main"`): student sees Workspaces, Solver. Teacher sees Class live, Skills report, Problem templates. Active item has 2px accent underline and `aria-current="page"`. Right side: class select (teacher), theme toggle, user menu. Keys: g w, g s, g c, g k, g p; t cycles theme.
- Badge: only for real flags: Struggling (warn), Idle (warn-soft with ink), Mastered (ok), In progress (info), Not started (neutral). Text always present.
- NEW SkillBar (below). NEW MasteryCell (below). NEW StepLine (below).

## Signature: the step solver
Column 720px centered left of a 320px skill rail (gap 32). Order top to bottom:
1. Problem card: workspace name as plain 14px ink-3 text, the problem in 28px mono ("3(x − 2) = 2x + 7"). The selection reason appears under the card once solved.
2. Step list `ol` (aria-label "Your steps"): each StepLine is a 48px row: equation left in mono 22px ink, right column a verdict chip (text + check or cross glyph that is the meaning, not decoration) and the step name. Rows are separated by hairlines. Line 0 is the given problem (ink-2, no verdict).
   - Accepted: equation ink, right text "Distribute" (the skill/step name) in ok color with a check mark. Background none.
   - Rejected: row bg danger-soft, equation ink with the wrong line kept visible, right text "Not accepted". Below the row, indented 16, the JIT message in 14px ink on danger-soft, one or two sentences, then the explain line "Line above is true only at x = 3; yours is true only at x = 5." in ink-2 mono 14px. The rejected line stays until the next submit, then becomes a muted history row (ink-3) so the transcript stays honest.
   - Pending (request in flight): row ink-3 with Spinner, input stays editable but Enter ignored.
3. Input line: 56px row, a mono input (`aria-label="Next line of your solution"`), Submit step button (Enter), Show hint button (?). Placeholder is a format example: `x = 5`.
4. Live preview directly below the input, 32px row, "−" and fractions rendered by the server parse result (debounce 150ms). Shows the normalized echo e.g. "3(x − 2) = 2x + 7". If the parse fails: danger text with character position "Not linear at character 7. Remove the x·x or division by x." The preview never evaluates math in TS.
5. Hint panel (appears under the input when asked, accumulates): Level 1 "Goal: get all the x terms on one side." Level 2 "Action: subtract 2x from both sides." Level 3 "Next line: x − 6 = 7". Each level is a row in surface-2 with a level label ("Hint 1 of 3") in 12px ink-3, 500. Level 3 requires a second press: button reads "Show the next line". Using level 3 is recorded as a hint; copy says so on the button's title: "This counts as a hint".
6. Solved state: last row accepted "Solved", panel with the reason "Next: Distribute is at 0.41." and primary button "Next problem" (key n).
Verdict announcement: a single `div role="status" aria-live="polite" aria-atomic="true"` (visually hidden) receives "Line 3 accepted: combine like terms" or "Line 3 not accepted. " plus the JIT message. Rejected also moves no focus; input keeps focus and text selected.
Skill rail: heading "Skills" (16/600), SkillBar per workspace skill, then "Mastered when every skill reaches 95%."
SkillBar: a button (opens the explain trace in a Drawer). Row 40px: name (14, ink) left, percent mono right, below a 8px track (surface-3) with fill in accent; mastered fill ok. A 2px tick at 95%. Fill animates width 400ms ease-out on change; the percent changes with the width. The skill credited by the last step gets a `data-changed` state: percent shows "+3" in ok for 3s next to the value (text, announced in the live region, not a color-only cue).
Explain trace Drawer "Why Distribute is at 41%": parameters P(L0), P(T), P(G), P(S) in a 4-up definition list (mono), then a Table of observations (Step, Result, Prior, Posterior) and under each the arithmetic in mono ("P(L|correct) = 0.38·(1 − 0.1) / (...) = 0.41"). Teacher view of the same trace is on Skills report.

## MasteryCell
Table cell, 56x40, bg `--color-mastery-N`, text `--color-mastery-N-fg`, content P(L) as ".41" mono (two decimals, no leading zero) or "1.0". Empty (no data) shows "–" on surface-2. Hover or focus shows a 1px line-strong inset outline (not a stripe) and the cell is a button opening that student's trace. Legend: five swatches with the bucket ranges, placed below the table as plain text "0 to .25, .25 to .5, .5 to .75, .75 to .95, .95 and up".

## Screens
Common loading: skeleton rows matching the final layout, `aria-busy="true"`. Common error: ErrorState with title, one sentence, "Try again" button. Keyboard: Esc closes overlays, "/" focuses the main filter where one exists, "?" opens hint only inside the solver.

### Sign in
Purpose: authenticate. Layout: centered 360px card on bg, Logo above, fields Email and Password, primary "Sign in". Under the card: nothing. Demo logins are shown only when the server flags demo mode: "Demo: student@stile.dev or admin@stile.dev" as ink-3 text.
- Empty: fields blank, focus on Email.
- Loading: button shows Spinner and "Signing in", fields disabled.
- Error: inline above button, role alert: "Email or password is wrong." Network: "Can't reach the server. Check your connection and try again."
- Success: redirect to Workspaces (student) or Class live (teacher).
Keys: Enter submits. ARIA: form has accessible name "Sign in"; error linked by aria-describedby.

### Workspaces (student home)
Purpose: pick a unit and continue. Layout: page title "Workspaces" (24/600), a "Continue" card first if a problem is open ("Continue: Distributive property, problem in progress" with primary "Continue problem"), then a 2x2 grid of workspace cards (min 360). Card: name (18/600), status Badge, SkillBars for its skills (read-only here, not buttons), footer button "Open workspace" (or "Start workspace", "Review workspace" when mastered).
- Empty: EmptyState "No workspaces yet" / "Ask your teacher to add a class, then reload this page." (no action button; button "Reload page").
- Loading: four skeleton cards.
- Error: "Workspaces did not load" / "The server did not answer. Try again." / "Try again".
- Success: cards as above; locked order is not enforced.
Keys: Tab through cards, Enter opens, g s goes to Solver. ARIA: grid is a `ul`, each card an `li` with the name as heading level 2; skill bars are `role="progressbar"` with `aria-valuenow`, `aria-valuetext="Distribute 41 percent"`.

### Solver
As specified above. Route per workspace, header shows workspace name and a link "All workspaces".
- Empty (no problem yet): only the primary button "Start first problem".
- Loading: skeleton problem line and two skeleton rows; skill rail skeleton bars.
- Error submit failure: toast alert "Step not checked. The server did not answer, your line is still here." with retry on Enter. Engine 422: row shows "That number is too large to check." Parse error is in the preview line.
- Success: solved state with next problem.
Keys: Enter submit, ? or h hint (both are intercepted in the input because neither is valid math), Esc clears the input, ArrowUp recalls the last submitted line, n next problem (when solved), g chords as global.
ARIA: step list `ol`, verdict live region as above, hint panel `role="region" aria-label="Hints"`, preview `aria-live="off"` (announced only on parse error via the status region).

### Class live (teacher home)
Purpose: see who is stuck right now. Layout: header row: title "Class live", class Select ("Period 2"), Segmented filter "All / Struggling / Idle" with counts in text, right side simulator button "Start simulator" (becomes "Stop simulator"). Below, a responsive card grid (min 240, 3 to 5 columns). Student card: name (14/600), workspace and problem in mono "Distribute: 3(x − 2) = 2x + 7", then two separate text items "Steps 6" and "Errors 2" (no separator character), flag Badge only when flagged, "Struggling" or "Idle 2 min". Flagged cards have a 1px warn border all around, never a side stripe. Sort: flagged first, then name.
- Empty (no one in a problem): "Nobody is working right now" / "Students show up here when they open a problem. Start the simulator to see a sample class." / "Start simulator".
- Loading: 12 skeleton cards.
- Error (first load): "Class view did not load" / "The server did not answer. Try again." / "Try again". Poll failure after loading: keep stale cards, show a toast "Updates paused. Retrying every 3 seconds." once.
- Filter empty: "No students match" / "Change the filter to see everyone." / "Show all students".
Keys: 1, 2, 3 set the filter, "/" none, Enter on a card opens the Drawer, arrow keys move between cards (rowNav). Drawer "Dana Whitfield, Distribute" lists recent steps as a Table: Time, Line, Verdict, Explanation, newest first; footer button "Close".
ARIA: grid is `ul` of buttons; flag text is in the button name ("Dana Whitfield, struggling, 3 errors"); the card list container `aria-live="off"`; count summary `role="status"` announces "4 students struggling" only when the count changes.

### Skills report (teacher)
Purpose: class x skill mastery, tune BKT. Layout: title "Skills report", class Select. Left 2/3: heatmap table, rows students (sticky first column), columns the 8 skills (header text rotated none, wrapped to two lines, 96px wide), last row "Class average". Right 1/3: parameter editor card for the selected skill: four number Inputs (P(L0), P(T), P(G), P(S), step .01, range 0 to 1), button "Save parameters", ghost "Reset to defaults".. Click a cell or a skill header selects; selected student shows a trace Drawer.
- Empty: "No step data yet" / "Mastery appears after students submit steps. Start the simulator on Class live." / "Go to Class live".
- Loading: table skeleton 10 rows.
- Error: "Skills report did not load" / "The server did not answer. Try again." / "Try again".
- Success save: toast "Saved. Heatmap recomputed from the step log." Validation: "Enter a number from 0 to 1." under the field.
Keys: arrow keys move across cells (grid navigation, roving tabindex), Enter opens trace, Esc closes.
ARIA: real `table` with `caption` (visually hidden "Mastery by student and skill, P(L) from 0 to 1"), `th scope="col"` and `scope="row"`, each cell text is the number, `aria-label` "Dana Whitfield, Distribute, 0.41, in progress". Sorting a column sets `aria-sort`.

### Problem templates (teacher)
Purpose: author generators. Layout: left 320px list grouped by workspace (Tabs per workspace, rows show the pattern in mono), right editor: Input "Pattern" (mono, `{a}(x + {b}) = {c}`), a parameter Table (Name, Min, Max, Nonzero checkbox), Input "Solution range" min and max, buttons "Save template" and "Delete template" (ConfirmDialog). Under the editor, "Preview" with 5 generated instances each followed by its ideal path as mono lines, refreshed 300ms after typing.
- Empty list: "No templates in this workspace" / "Create one to give students problems here." / "New template".
- Loading: skeleton list and a skeleton preview of 5 rows.
- Error preview: danger text under the pattern "Pattern error at character 9: {d} has no range." Server failure: "Preview did not load" / "Try again".
- Success: toast "Template saved."
Keys: n new template, Ctrl+S save, "/" focuses list filter. ARIA: preview is `role="region" aria-label="Preview"` with `aria-live="polite"` announcing "5 problems generated"; list is a listbox with `aria-selected`.

## Responsive and accessibility floor
Desktop first, works at 1024. Below 900 the solver rail moves under the step list. Every control 32px minimum target (40 in solver). Focus ring 2px `--color-focus` offset 2. All text pairs in the token file are 4.5:1 or better in both themes.
