# Placet design spec

## Brand
Placet is a review workbench where a nurse reads a clinical note and checks it against a policy. The look is quiet paper and ink:
sage-gray neutrals, one ink-blue accent, and color reserved for evidence status and deadlines. Wordmark: "Placet" in 16px/600, no tagline.
Type: Atkinson Hyperlegible Next (UI and note text) and Atkinson Hyperlegible Mono (member IDs, ICD-10/CPT, clocks, character offsets).
It separates 0/O and 1/l/I, which matters in codes. Install `@fontsource-variable/atkinson-hyperlegible-next` and
`@fontsource-variable/atkinson-hyperlegible-mono`, import both in `main.ts`.
Scale 11/12/13/15/18/22/28; note text 15/24, max 70ch. Weights 400, 500, 600 only. Spacing 4/8/12/16/24/32. Radius 4 controls, 6 panels, 10 dialogs.

## Tokens added (all others keep their names)
`override` `override-soft` (changed by a reviewer), `paper` (document page), `hl-met` `hl-not` `hl-attached` `hl-active` (span fills),
`sla-ok` `sla-soon` `sla-over`. Each exists as `--u-*` and `--color-*`.

## Status language
| State | Color | Glyph (12px SVG, aria-hidden) | Label |
|---|---|---|---|
| Met | ok | check | Met |
| Not met | danger | cross | Not met |
| Not found | warn | dashed circle | Not found |
| Overridden | override | pencil | Met (override) / Not met (override) |
Color is never alone: glyph plus text every time. SLA: on track = `sla-ok` "2d 4h left"; due soon (API says so) = `sla-soon` "Due in 5h 12m";
overdue = `sla-over` "Overdue 3h". The API computes state and due time; the UI only counts down the minutes. The engine also runs in the API:
rollup, recommendation, evaluation and replay are displayed, never derived in TypeScript.

## Fixes needed in existing `app.css` and components (frontend lane)
- Remove `border-left: 3px` from `.u-toast*`; show status with a leading glyph in the status color.
- Replace the `inset 2px 0 0` stripe on selected table rows with `accent-soft` fill only.
- `Badge` `dot` prop: do not use it. `.u-section-h`: no uppercase or tracking; 12px/600 `ink-2`.
- `font-[650]` in Modal, Drawer, Logo, SignIn, NotFound, Home: use `font-semibold`.

## Components
**Buttons** (existing). primary = the one commit action per view; secondary = default; ghost = toolbar; danger = Deny, Delete draft. 32px, 28px `sm`. Loading keeps width. Disabled with a reason uses `aria-disabled` and a visible reason next to it.
**Inputs/Select**: visible label above, 32px; error text below in `danger`, tied with `aria-describedby`. No placeholder that repeats the label.
**Table**: 38px rows, sticky header, sortable headers with `aria-sort`, numbers and codes mono. Selected row `accent-soft`. j/k move, Enter opens.
**Drawer/Modal**: Modal for New request and decisions; Drawer (480px) for audit entry detail. Esc closes, focus returns to the trigger.
**Nav** (TopBar): Worklist, Policies, Insights, Audit log; current item `surface-2` fill and `aria-current="page"`. g then w/p/i/a. Right: theme toggle, user menu (name and role).
**Toast**: bottom right, `role="status"` (errors `role="alert"`), one sentence, optional "Undo". 5s; errors stay until closed.

### Signature: case review split view
Grid: header 64px; body = document pane (minmax 0, 1.15fr) + criteria pane (minmax 440px, 1fr); decision bar 64px pinned bottom. Below 1000px the panes become Tabs "Documents" / "Criteria".

**Header**: member `M-482913 · 57 F` (mono id), service name, CPT and ICD-10 codes, urgency ("Expedited" in `sla-soon` text), policy "Lumbar spine MRI, version 3", SLA clock right-aligned: remaining time 18px mono plus "Due Thu 14:00". `role="timer"`, `aria-live="off"`; announce state changes once via a polite region.

**Document pane**: Tabs per document ("Progress note", "PT notes"), each with its date. Page is `paper`, 32px padding, `white-space: pre-wrap`. Spans are `<mark>` with `data-criterion`; fill by status (`hl-met`, `hl-not`, `hl-attached` for reviewer-added), 1px bottom rule in the status color, and the criterion number as a small superscript. Focused span: `hl-active` fill, `scrollIntoView({block:'center'})`, no animation under reduced motion. Clicking a span focuses its criterion. Offsets come from the API; confirm whether they count bytes or characters before slicing.

**Criteria tree**: `role="tree"`; groups are rows with rule and rollup: "All of these: 2 of 3 met", "Any one of these: met", "At least 2 of these: 1 of 2 met". Leaf = `treeitem`, 1px `line` separators, indent 16px per level. Row 1: number key (Kbd), criterion text, status pill right. Row 2: evidence chips. Focused leaf: `surface-2` fill, 1px `accent` outline, and shows rule line ("Duration rule: 6 weeks or more. Found 8 weeks.", from API) and "Mark met" / "Mark not met" / "Clear override".
Numbers 1–9 go to the first nine leaves in document order; further leaves are assigned by drag or menu.

**Evidence chip**: button, 24px, quote truncated to 40ch plus document short name. Source is engine (no suffix), negated ("Negated:" prefix, `danger`), or reviewer ("Added by you" / "Added by J. role", `override-soft`, with a remove button "Remove evidence"). Activating focuses the span.

**Override**: choosing a mark opens an inline field "Reason for override" (required), buttons "Save override" / "Cancel". Saved row shows pill "Met (override)", engine result beneath: "Engine result: Not found".

**Assign evidence**: selecting text opens a small toolbar above the selection: "Assign to criterion" menu listing "1  Symptoms for 6 weeks or more". Keys 1–9 assign directly; the selection is also draggable onto a leaf (drop target gets dashed `accent` outline). Keyboard-only path: press `s` to enter select mode, arrow keys move by sentence, Shift+arrows extend, digit assigns. Toast: "Evidence added to criterion 3" with "Undo". While re-evaluating (150ms debounce) the recommendation area gets `aria-busy`; the old value stays in place.

**Decision bar**: left, recommendation from API as text + glyph: "Ready to approve" (ok) or "Needs review" (warn), then "4 met · 0 not met · 1 not found" in words with glyphs. `aria-live="polite"`. Right, nurse: "Request information" (i), "Route to physician" (r), "Approve request" (a, primary). Physician: "Request information", "Deny request" (d, danger), "Approve request". Primary stays primary even when "Needs review"; the dialog then lists unmet criteria.

## Screens
Every error state uses `ErrorState` with a "Try again" button. Loading uses `SkeletonRows`, `aria-busy="true"`, no spinner copy. `?` opens the shortcut list on every screen. Shortcuts are off while typing in a field.

### Sign-in
Purpose: start a session. Layout: 360px card centered; wordmark, heading "Sign in", "Email", "Password", button "Sign in". Enter submits.
- Empty: fields blank, focus in Email.
- Loading: button spinner, fields read-only.
- Error: "Email or password is incorrect." / "Too many attempts. Try again in {n} seconds." / "Can't reach the server. Try again."
- Success: go to `?next=` or Worklist.
ARIA: form labelled by heading; error in `role="alert"`.

### Worklist
Purpose: take the next case by deadline. Layout: h1 "Worklist"; Segmented "Open", "With physician", "Waiting on information", "Decided"; search "Member ID or code"; button "New request" (n). Table: Due (clock), Member, Service (name + CPT), Diagnosis (ICD-10), Urgency, Recommendation, Status. Default sort: due ascending.
- Empty: "No open requests. Start one with New request." Filtered: "No requests match this filter." button "Clear filter".
- Loading: 10 skeleton rows.
- Error: "The worklist didn't load."
- Success: rows; overdue rows show red clock text only.
Keys: j/k, Enter, n, / search, [ ] switch filter. ARIA: table caption (sr-only) "Requests ordered by deadline"; rows focusable with `aria-selected`.
**New request modal** (title "New request"): "Member ID" (format M-000000), "Age", "Sex", "Policy" select, "CPT codes", "ICD-10 codes", "Urgency" (Standard, Expedited), "Clinical note" textarea (mono off, 10 rows). Buttons "Cancel", "Create request". Ctrl/Cmd+Enter submits.
Helper under note: "Use synthetic or anonymized text only." Errors: "Enter a member ID like M-482913." "Paste a clinical note." "The request wasn't created." Success: opens the case; toast "Request created".

### Case review
Purpose: check evidence against criteria and decide. Layout: as in Signature above. Breadcrumb "Worklist / M-482913".
- Empty (no spans at all): criteria show Not found; banner "No evidence found in these documents. Select text to assign it, or request information." No documents: "This request has no documents. Request information from the provider."
- Loading: header skeleton, 12 lines left, 6 rows right.
- Error: "This case didn't load." 404: "No case with this ID." link "Back to worklist". Save failure: toast "The evidence wasn't saved. Try again." Conflict: "Someone else changed this case. Reload to see their changes." button "Reload case".
- Success: decision toast "Request approved" / "Sent to physician review" / "Information requested" / "Request denied", then back to Worklist. Decided cases are read-only with "Approved by {user}, {time}".
Decision dialogs:
| Dialog title | Field | Confirm button |
|---|---|---|
| Approve request | "Note (optional)" | Approve request |
| Route to physician | "Note for the physician" (required) | Route to physician |
| Request information | "What the provider needs to send" (required) | Request information |
| Deny request | "Rationale" (required, lists unmet criteria with checkboxes, at least one) | Deny request |
Approve with unmet criteria shows: "{n} criteria are not met or not found." above the list. Deny dialog footnote: "The denial and rationale are recorded in the audit log." Nurses never see Deny.
Keys: j/k criterion, Enter or e next evidence, [ ] document, 1–9 assign selection, s select mode, m mark met, x mark not met, a/r/i/d decisions, Esc clears selection, then returns to Worklist.
ARIA: panes are `section` with labels "Documents" and "Criteria"; pills carry text; marks have `aria-label` "Evidence for criterion 2"; roving tabindex in the tree.

### Policies
Purpose: edit a criteria tree and see what changes before publishing. Layout: list (240px: policy name, published version, "Draft" only when a draft exists) | tree editor | replay panel (360px). Under the policy name: "Sample policy for demonstration, not clinical guidance".
Editor: group rows with Select "All of" / "Any of" / "At least" (+ number); leaf rows with "Criterion text", "Rule type" (Phrase, Number, Duration, Recency, Code) and its fields; buttons "Add criterion", "Add group", "Remove". Alt+Up/Down reorders. Buttons: "Create draft", "Save draft" (Cmd/Ctrl+S), "Delete draft", "Publish version".
Replay panel heading "Replay": summary "{n} of {total} cases change", one row per transition "3 from Ready to approve to Needs review", each expanding to case links.
- Empty: no policies "No policies yet."; no draft "Create a draft to edit and see which cases change."; no flips "No case changes recommendation."
- Loading: list skeleton; replay keeps last result dimmed with `aria-busy`.
- Error: "The policy didn't load." / "Replay failed. Your draft is saved." button "Run replay again". Invalid rule inline, e.g. "Enter a number of weeks."
- Success: toast "Draft saved" / "Version {n} published". Publish confirm: title "Publish version {n}?", body "{m} open cases will use it from now on. Decided cases keep their version.", buttons "Cancel", "Publish version". (Backend decides pinning; bind this sentence to its answer.) Nurses get read-only view.
ARIA: tree as above; replay summary `role="status"`.

### Insights
Purpose: find slow turnaround and criteria the engine gets wrong. Layout: h1 "Insights"; Segmented "30 days", "90 days". Lead figure: "Met the deadline" percent, large; beside it, smaller text rows "Median turnaround", "Ready on arrival". Below: table "Override rate by criterion": Criterion, Policy, Evaluated, Overridden, Rate (bar + number), sorted by rate. One turnaround chart (standard vs expedited, lines labelled at the end, no legend).
- Empty: "No decisions in this period. Choose 90 days or decide a case."
- Loading: skeleton figure and rows.
- Error: "Insights didn't load."
- Success: values; counts under 5 show "Too few to rate".
Keys: none beyond global. ARIA: chart `role="img"` with a one-sentence `aria-label` and a "Show as table" button.

### Audit log
Purpose: see who did what. Layout: h1 "Audit log"; filters "Action", "User", "Member ID", "From", "To"; table Time, User, Role, Action, Case, Detail. Enter opens a drawer with before/after values and rationale. Append-only: no edit controls.
Actions: "Approved", "Denied", "Routed to physician", "Requested information", "Overrode criterion", "Added evidence", "Removed evidence", "Published policy".
- Empty: "No entries yet." Filtered: "No entries match these filters." button "Clear filters".
- Loading: 10 skeleton rows.
- Error: "The audit log didn't load."
- Success: rows, newest first; "Load older entries" at the bottom.
Keys: j/k, Enter, / filter by member ID. ARIA: table caption "Audit entries, newest first".

## Data in UI
Synthetic only. Members `M-` + 6 digits with age and sex, no member names. Providers are fictional practices. Staff show their account name and role.
