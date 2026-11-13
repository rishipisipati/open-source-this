# Tranche — Flow specs (F1–F14)

Read `jtbd-ia.md` first (routes, global elements, shortcuts, vocabulary, formats).
Every inline error message below is exact copy. Placeholders in `{braces}` are filled at runtime with formatted values.

## F0. Shared patterns (apply to every flow)

### F0.1 Form fields
- Every input has a visible `<label for>`; helper text below in muted color linked via `aria-describedby`.
- Validation timing: on blur for the first time, then on every change once the field has been touched or a submit was attempted. Cross-field/server checks (e.g. "exceeds available") run debounced 250 ms after the last change via a dry-run validate call (`POST …/transactions:validate`) and render in the same slot.
- Invalid field: `aria-invalid="true"`, error text in `<p id="{field}-error" class="field-error">` appended to `aria-describedby`, red border + error icon (never color alone).
- On submit with errors: focus the first invalid field; show a summary box at top of the form (`role="alert"`, heading "Fix {n} field(s) to continue") with in-page links to each field.
- Required fields are marked "(required)" in the label text, not `*` only.
- Disabled submit is NOT used; submit is always enabled and triggers the summary (more accessible). Exception: while submitting, button shows spinner + text "Saving…", `aria-busy="true"`, `aria-disabled="true"`.

### F0.2 Number inputs
- `type="text" inputmode="numeric"` (shares) or `inputmode="decimal"` (money/%); never `type="number"` (scroll/locale bugs).
- Accept paste of `1,234,567`, `$1.5M`, `1.5m`, `2.5k`, `20%`. Normalize on blur to formatted display (`1,500,000.00`). Shorthand suffixes k/m/b (case-insensitive) allowed for money only.
- Shares: integers only. Generic error: "Enter a whole number of shares, like 10,000."
- Money: up to 2 dp (prices per share: up to 6 dp). Generic error: "Enter an amount like 1,500,000 or 1.5m." / "Enter a price like 0.0001 (up to 6 decimal places)."
- Percent: 0–100 with up to 4 dp; suffix "%" rendered inside the field.
- Show the unit as a non-editable adornment (`$`, `shares`, `%`, `×`).

### F0.3 Drawer
- Right side sheet, 480px (full-screen < 768px). `role="dialog" aria-modal="true" aria-labelledby="{drawer-title}"`. Focus trap; initial focus on first field; `Esc` closes (if dirty: confirm dialog "Discard changes?" [Keep editing] [Discard]). `⌘Enter` submits. Background content gets `inert`.
- Footer sticky: secondary "Cancel", primary action. Closing returns focus to the invoking element.
- URL reflects drawer (`/ledger/new?type=…`, `/ledger/:txid`) so reload re-opens it.

### F0.4 Data tables
- Native `<table>` with `<caption>` (visually hidden if redundant), `<th scope="col">`, numeric columns right-aligned with tabular numerals.
- Sortable headers: `<button>` inside `<th>`, `aria-sort="ascending|descending|none"` on the `<th>`.
- Row navigation: table has `role="grid"` only where rows are interactive (ledger, stakeholders, scenarios); roving tabindex on rows; `j/k` and `↑/↓` move, `Enter`/`o` opens, `Home/End` first/last. Focused row has visible 2px focus ring. Single Tab stop into the grid.
- Explainable numbers inside cells are focusable via `→/←` within the row (cell navigation), `e` explains.
- Sticky header and first column; totals row in `<tfoot>`.

### F0.5 Screen state templates
- **Loading**: skeleton matching final layout (rows/blocks with shimmer, disabled under `prefers-reduced-motion`), container `aria-busy="true"`; a visually hidden "Loading {screen}…" in a polite live region after 400 ms.
- **Empty**: illustration-free calm block: headline, one sentence of why, primary CTA, secondary link to CSV import where relevant.
- **Error**: inline card (see IA §2.3) — "Couldn't load {screen}" + message + request id + [Retry] [Go to Overview].
- **Stale/partial**: if a background refetch fails, keep showing data and display a small banner "Showing data from {time}. Couldn't refresh — [Retry]".
- **Success**: toast (`role="status"`) + the changed row briefly highlighted (1.5 s fade, none with reduced motion) and scrolled into view.

### F0.6 `<Num>` explainable number
Any engine-computed number renders via a `Num` component: dotted underline on hover/focus, `tabindex="0"` (or cell-navigable in grids), `role="button"`, `aria-label="{formatted value} {unit/context}. Press Enter to explain."`, `aria-haspopup="dialog"`, `aria-controls="explain-panel"`. Click/Enter/Space/`e` opens Explain (F13). Tooltip on hover after 600 ms: "Explain this number (E)".

---

## F1. Sign in
**Entry**: any unauthenticated request; `/login?next=…`; after sign-out; 401.
**Layout**: centered card on brand backdrop; logo, `<h1>Sign in to Tranche</h1>`, subtitle "Self-hosted · {instance host}".

**Fields**
| Field | Rules | Error copy |
|---|---|---|
| Username (`autocomplete="username"`) | required | "Enter your username." |
| Password (`type=password`, `autocomplete="current-password"`, show/hide toggle button `aria-pressed`, label "Show password") | required | "Enter your password." |

**States**
- Default: username focused.
- Submitting: button "Signing in…", `aria-busy`.
- Invalid credentials (401): form-level `role="alert"`: "That username and password don't match. Check both and try again." Password cleared and focused; username kept.
- Rate limited (429): "Too many attempts. Wait {n} seconds and try again." with live countdown; button disabled until 0.
- Server unreachable: "Can't reach the Tranche server. Check that the API container is running, then try again."
- Not configured (API reports no admin credential set): card replaced by setup notice: "No admin account is configured. Set `TRANCHE_ADMIN_PASSWORD_HASH` (see README → Configuration) and restart." (no form).
- Success: redirect to `next` (same-origin paths only, else `/`). No toast.

**Keyboard**: Enter submits from either field. **Sign out**: user menu / palette → POST, redirect `/login` with info toast "Signed out."

---

## F2. Companies (list, create, settings)
**Entry**: `/companies`, company switcher "All companies"/"New company…", first run with zero companies.
**List**: cards grid (`<ul>` of `<li><a>`): name, FD shares, stakeholders count, last transaction date. Keyboard: arrow keys move between cards (roving), Enter opens.
- Empty (fresh install): headline "Add your first company", body "Tranche keeps one ledger per company. You can also load the demo data to explore.", CTAs [New company] [Load demo companies] (secondary; only if API exposes seed endpoint; else hide).
- Loading: 3 skeleton cards. Error: template.

**Create company (modal dialog `role="dialog"`)**
| Field | Rules | Error copy |
|---|---|---|
| Company name (required) | 1–120 chars, trimmed, unique in workspace (case-insensitive) | "Enter a company name." / "Keep the name under 120 characters." / "A company named “{name}” already exists. Use a different name." |
| Currency | ISO-4217 select, default USD | — |
| Incorporation date | optional, date ≤ today | "Incorporation date can't be in the future." |
| Create common class | checkbox, default on: creates "Common" (authorized input appears) | — |
| Common authorized shares | int ≥ 1 if checkbox on; default 10,000,000 | "Enter the number of authorized common shares, like 10,000,000." |
| Option pool | checkbox default on → "Equity incentive plan" pool class with reserved shares input (int ≥ 0, ≤ common authorized) | "The pool can't reserve more than the {n} authorized common shares." |
Success: navigate to `/c/:cid` with toast "Created {name}. Next, add stakeholders or import a ledger."

**Settings** (`/c/:cid/settings`): same fields (currency locked once any money transaction exists; helper "Currency is locked because the ledger has priced transactions."). Danger zone: "Delete company" → confirm dialog requiring typing the company name: label "Type {name} to confirm", error "The name doesn't match. Type {name} exactly." Button "Delete company and its ledger". Success → `/companies`, toast "Deleted {name}."

---

## F3. Company overview
**Entry**: `/c/:cid`, `g o`, logo click, company switch.
**Layout (desktop, 12-col)**
1. Header: `<h1>{Company}</h1>`, sub "As of {date}" + basis segmented control (FD | Outstanding) + as-of mini date picker (shares URL params with cap table).
2. KPI row (4 tiles, each value is a `Num`): FD shares · Outstanding shares · Last price per share (with source "Series Seed, 14 Mar 2025") · Option pool available (with "of {reserved} reserved").
3. Ownership chart card: donut (by class) with toggle "By class | By stakeholder type | Top holders"; legend is an accessible `<table>` (label, shares, %) beside it; donut is `role="img"` with `aria-label` summary "Ownership by class: Common 58.2%, Series Seed 21.4%, Option pool 20.4%". Hover/focus a legend row highlights the segment.
4. Top holders table (top 8 + "Others (n)") linking to stakeholder detail.
5. Outstanding convertibles card: list of SAFEs (investor, principal, cap, discount) + "Model conversion in a round →" (creates scenario).
6. Recent activity: last 5 ledger transactions + "View ledger →".
7. Quick actions: [Add transaction (N)] [New round scenario] [Model exit].

**States**
- Loading: skeleton tiles + chart circle placeholder.
- Empty (no transactions): KPI tiles show "—"; chart replaced by: headline "No shares on the books yet", body "Record founder share issuances, grants and SAFEs in the ledger, or import a CSV from your spreadsheet.", CTAs [Issue founder shares] (→ `ledger/new?type=issue_shares`) [Import CSV].
- No classes yet: CTA becomes [Create a share class] first.
- Error: template.
**ARIA**: KPI tiles are `<section aria-labelledby>`; chart toggle `role="radiogroup"` of `role="radio"` buttons (arrow keys).

---

## F4. Cap table
**Entry**: `g c`, nav, Overview "View cap table", palette.
**Controls bar** (one `role="toolbar" aria-label="Cap table view"`, arrow-key roving):
- View: segmented radiogroup "By stakeholder | By class" (`v`).
- Basis: "Fully diluted | Outstanding" (`f`). Helper tooltip: FD = issued shares + options outstanding + pool available (+ SAFEs only if "Include SAFEs (as-converted estimate)" checkbox is on, default off; estimate uses cap/discount at the last PPS, labeled "est.").
- Export CSV button (exports exactly the current view + basis + as-of; filename `{company-slug}_captable_{basis}_{asOf}.csv`).
- Search filter (`/`): filters stakeholder rows by name.

**Timeline scrubber** (below toolbar, full width)
- Horizontal track from first transaction date to today; tick per transaction date (clustered when dense: tick shows count badge). Major events labeled (issuances of preferred, conversions).
- Handle = `role="slider"`, `aria-label="As-of date"`, `aria-valuemin/max` as epoch days, `aria-valuenow`, `aria-valuetext="14 March 2025 — 23 transactions in effect"`.
- Keys: `←/→` previous/next transaction date (snaps), `Shift+←/→` ±1 month, `Home` first tx, `End` today; `[`/`]` work from anywhere on the page.
- Adjacent date input (`type="date"`, label "As of") for exact entry; error: "Pick a date between {firstTxDate} and today."
- Non-today as-of: banner above table "Viewing as of {date}. Transactions after this date are hidden. [Back to today]" (`role="status"`).
- Drag updates table live (client computes from cached ledger; < 50 ms); URL `asOf` updated with `replaceState` (debounced). Live region announces on release only: "As of {date}: {fdTotal} fully diluted shares."

**Table — by stakeholder**
Columns: Stakeholder (name + type chip) · Common · each Preferred class (one col each, ordered by seniority) · Options (vested / unvested, as two sub-values in FD; hidden in OS basis) · [SAFEs est.] · Total shares · Ownership % · Δ since previous scrub position (optional chip when scrubbing: "+0.42 pp").
Group rows (collapsible `aria-expanded` disclosure rows): Founders, Employees & advisors, Investors, Option pool (available) — totals per group.
`<tfoot>` Totals row. Every share count and % is a `Num`.
**Table — by class**
Columns: Class · Kind · Authorized · Issued · Outstanding · Options outstanding · Pool available · FD shares · FD % · Liquidation pref ($ total) · Seniority.

**States**
- Loading: 10 skeleton rows; scrubber skeleton bar.
- Empty: same as Overview empty state.
- As-of before first transaction: "Nothing on the books on {date}. The first transaction is dated {firstTxDate}. [Jump to {firstTxDate}]".
- Filter no match: row "No stakeholders match “{q}”. [Clear search]".
- Error: template.
**Success feedback**: Export → toast "Exported cap table ({rows} rows)."

---

## F5. Ledger (list & filters)
**Entry**: `g l`, nav, Overview "View ledger", stakeholder detail "View in ledger" (pre-filtered).
**Header**: `<h1>Ledger</h1>` + count "{n} transactions" + [Add transaction ▾] split button (primary = type picker; `n`) + [Import] + [Export CSV].
**Filter bar** (`<form role="search" aria-label="Filter transactions">`):
- Search (`/`) over stakeholder names, certificate ids, notes.
- Type multi-select (listbox with checkboxes): Issue shares, Grant options, Exercise, Transfer, Cancel, Issue SAFE, Convert.
- Stakeholder combobox, Share class select, Date from / to (error: "The ‘to’ date must be on or after the ‘from’ date."), Status: Active (default) | Voided | All.
- Active filters shown as removable chips (`<button aria-label="Remove filter: Type is Grant options">`); "Clear all".
**Table** (grid): Seq # · Date · Type (icon + label) · Stakeholder(s) ("Ada → Ben" for transfers) · Class · Quantity (signed in context: +/−, colored + iconified) · Price / Amount · Status chip (Active / Voided / Edited) · overflow menu (Open, Duplicate, Void).
- Sorted by date desc then seq desc by default. Voided rows: strikethrough text + "Voided" chip, still focusable.
- Pagination: infinite scroll with "Load more" button fallback (button is keyboard reachable; announces "Loaded {n} more transactions").
- Row Enter → `/ledger/:txid` drawer (F6 detail).
**States**: Loading (skeleton 12 rows) · Empty ledger: "The ledger is empty. Every share, option and SAFE starts as a dated transaction here." [Add transaction] [Import CSV] · Filter no results: "No transactions match these filters. [Clear filters]" · Error: template.

---

## F6. Transaction drawer (add / view / edit / void)
**Entry**: `n` on ledger (opens type picker popover: list of 7 types with single-key accelerators `1`–`7`), palette commands, contextual buttons (stakeholder detail "Grant options" pre-fills stakeholder; grant row "Exercise"/"Cancel" pre-fills grant; SAFE row "Convert" pre-fills SAFE), duplicate (pre-fills from `source=:txid`).
**Drawer title**: "{Type label}" for new, "Transaction #{seq} · {Type}" for existing.
**Common fields (all types)**
| Field | Rules | Error copy |
|---|---|---|
| Effective date (required) | valid date; ≤ today; ≥ company incorporation date if set | "Enter a date, like 2026-11-12." / "The date can't be in the future. Ledger entries record what already happened — use the round modeler for what-ifs." / "The date can't be before the incorporation date ({date})." |
| Note | optional, ≤ 1,000 chars | "Keep the note under 1,000 characters ({n} now)." |
| Document reference | optional, ≤ 200 chars (e.g. board consent id, URL) | "Keep the reference under 200 characters." |

**Live impact preview** (bottom of each drawer body, `aria-live="polite"`, updated after valid input): "After this: {stakeholder} holds {n} {class} shares ({pct}% FD, +{pp} pp). Pool available: {n}." Numbers are `Num`s (explainable).

### F6.1 Issue shares
| Field | Rules | Error copy |
|---|---|---|
| Stakeholder (required) | combobox over stakeholders; last option "+ New stakeholder “{typed}”" opens inline mini-form (name, type) | "Choose who receives the shares." |
| Share class (required) | select (non-pool classes) | "Choose a share class." |
| Quantity (required) | integer ≥ 1; ≤ class authorized − issued as of date | "Enter a whole number of shares, like 10,000." / "Only {available} {class} shares are still authorized on {date}. Reduce the quantity or raise the class's authorized shares." |
| Price per share | decimal ≥ 0, ≤ 6 dp; required if class is preferred | "Enter the price paid per share, like 1.2345." / "Price can't be negative." |
| Consideration (read-only `Num`) | qty × price | — |
| Certificate ID | optional; unique within company | "Certificate {id} is already used by transaction #{seq}. Use a different ID." |
Submit: "Issue shares".

### F6.2 Grant options
| Field | Rules | Error copy |
|---|---|---|
| Stakeholder (required) | combobox | "Choose who receives the grant." |
| Option pool (required) | select of pool classes; shows "{available} available" | "Choose the option pool this grant comes from." |
| Quantity (required) | int ≥ 1; ≤ pool available as of date | "Enter a whole number of options, like 25,000." / "The pool has only {available} options available on {date}. Reduce the grant or top up the pool." |
| Option type | radio ISO / NSO / RSU-not-supported(hidden); default ISO | — |
| Strike price (required) | decimal > 0, ≤ 6 dp | "Enter the strike price per share, like 0.42." |
| Vesting start date (required) | default = grant date; ≥ grant date − 1 year | "Enter the vesting start date." / "Vesting start can be at most 1 year before the grant date." |
| Vesting period (months, required) | int 1–120; default 48 | "Enter the total vesting period in months, between 1 and 120." |
| Cliff (months) | int 0..period; default 12 | "The cliff can't be longer than the vesting period ({period} months)." |
| Vesting frequency | radio Monthly (default) / Quarterly / Annually; period must be divisible by frequency months | "A {period}-month period doesn't divide evenly into {frequency} installments. Use a period that's a multiple of {k} months." |
| Expiration date | default grant + 10 y; > grant date | "Expiration must be after the grant date." |
| Vesting preview | mini step chart (same component as F8) + text "{n} vest at cliff on {date}, then {m}/month until {end}." | — |
Submit: "Grant options".

### F6.3 Exercise
| Field | Rules | Error copy |
|---|---|---|
| Grant (required) | combobox listing grants: "{holder} · {qty} @ ${strike} · granted {date} · {exercisable} exercisable" | "Choose the grant being exercised." |
| Quantity (required) | int ≥ 1; ≤ vested − exercised − cancelled as of date | "Enter a whole number of options to exercise." / "Only {n} options are vested and unexercised on {date}. Reduce the quantity." [Explain vested] link opens Explain for vested-as-of |
| Resulting class | read-only: pool's underlying class (Common) | — |
| Strike / total exercise price | read-only `Num` | — |
| Date ≤ grant expiration | | "This grant expired on {date}. Expired options can't be exercised." |
Submit: "Record exercise".

### F6.4 Transfer
| Field | Rules | Error copy |
|---|---|---|
| From (required) | stakeholder holding shares | "Choose who is transferring shares." |
| Share class (required) | classes the From holder owns as of date (shows holdings) | "Choose the class being transferred." / "{holder} holds no {class} shares on {date}." |
| Quantity (required) | int ≥ 1; ≤ holdings as of date | "{holder} holds only {n} {class} shares on {date}. Reduce the quantity." |
| To (required) | stakeholder ≠ From (inline create allowed) | "Choose who receives the shares." / "A transfer needs two different stakeholders." |
| Price per share | optional decimal ≥ 0 | "Enter a price like 2.50, or leave it blank." |
Submit: "Record transfer".

### F6.5 Cancel / forfeit
| Field | Rules | Error copy |
|---|---|---|
| What to cancel (required) | radio "Options from a grant" / "Issued shares (repurchase)" | — |
| Grant or holding (required) | combobox (grant list as in F6.3, or holder+class) | "Choose the grant to cancel." / "Choose the holding to cancel." |
| Quantity (required) | int ≥ 1; for grant ≤ outstanding (unexercised, uncancelled); quick-fill buttons "All unvested ({n})", "All outstanding ({n})" | "Only {n} options are still outstanding on this grant. Reduce the quantity." / "{holder} holds only {n} {class} shares on {date}." |
| Return to pool | checkbox (options only), default checked; helper "Cancelled options become available for new grants." | — |
| Reason (required) | select: Termination, Repurchase, Forfeiture, Correction, Other | "Choose a reason." |
| Repurchase price per share | shown for repurchase; decimal ≥ 0 | "Enter the repurchase price, like 0.0001." |
Submit: "Cancel {n} {options|shares}" (destructive style).

### F6.6 Issue SAFE
| Field | Rules | Error copy |
|---|---|---|
| Investor (required) | combobox | "Choose the investor." |
| Principal (required) | money > 0 | "Enter the investment amount, like 500,000." |
| SAFE type | fixed "Post-money" (radio shows Pre-money disabled with "Coming later" tooltip) | — |
| Valuation cap (post-money) | money > 0 or blank | "Enter the post-money valuation cap, like 10m, or leave it blank." |
| Discount | % 0 < d < 100 or blank; stored as decimal fraction | "Enter a discount between 0 and 100%, like 20, or leave it blank." |
| Cap/discount presence | at least one of cap or discount | "Add a valuation cap, a discount, or both. An uncapped SAFE with no discount converts at the round price — if that's intended, set Discount to 0." (Discount = 0 explicitly accepted) |
| Cap ≥ principal | | "The valuation cap ({cap}) is lower than the investment ({principal}). Check both amounts." |
Submit: "Issue SAFE".

### F6.7 Convert SAFE
| Field | Rules | Error copy |
|---|---|---|
| SAFE (required) | combobox of outstanding SAFEs: "{investor} · ${principal} · cap ${cap} · {d}% discount" | "Choose the SAFE to convert." / "This SAFE was already converted in transaction #{seq}." |
| Into share class (required) | preferred classes | "Choose the class the SAFE converts into." |
| Round price per share (required) | decimal > 0 | "Enter the round's price per share, like 1.8456." |
| Company capitalization for cap (required if cap set) | int; prefilled with FD shares as of date (the post-money SAFE "Company Capitalization"); editable with helper "Per the SAFE definition, usually FD shares immediately before conversion including all converting SAFEs and the pool." | "Enter the company capitalization in shares." |
| Conversion price (read-only `Num`, explainable) | min(cap price, round price × (1 − discount)) | — |
| Shares issued (read-only `Num`) | floor(principal ÷ conversion price) — rounding rule shown in helper "Rounded down to whole shares." | — |
| Override shares | optional checkbox "Enter shares from the closing documents" → int ≥ 1; if differs from computed by > 0.5%: warning (not error) "This differs from the computed {n} shares by {pct}%. Double-check the conversion terms." | — |
Submit: "Convert SAFE". Tip in drawer: "Converting as part of a round? Model it in Rounds first, then use the numbers here."

### F6.8 View existing (`/ledger/:txid`)
Read-only summary (definition list `<dl>`), metadata: "Recorded {createdAt} by {user}", sequence number, links to stakeholder/class/grant. If voided: banner "Voided on {date} by {user}: “{reason}”." If edited: "Replaces #{oldSeq} · View history" (history list of versions with diff of changed fields).
Footer actions: [Edit] [Duplicate] [Void…] (Void destructive, right-aligned).

### F6.9 Edit (correction)
Ledger is append-only: Edit = atomic "void original + create corrected entry" (server op), shown to the user as an edit. Drawer switches fields to editable, banner: "Saving creates a corrected entry (#{next}) and voids #{seq}. Both stay in the history."
- Blocked if later active transactions depend on it (exercise of this grant, conversion of this SAFE, transfer out of these shares exceeding what remains): banner `role="alert"`: "This {type} has {n} later dependent transaction(s): {#seq list as links}. Void or edit those first, then change this one." Fields stay read-only.
- Submit: "Save correction". Success toast: "Saved correction #{newSeq}. #{oldSeq} is now voided." with [View] link.

### F6.10 Void
Confirm `role="alertdialog"`: title "Void transaction #{seq}?", body "It stays in the ledger, struck through, and stops counting toward the cap table. This can't be undone, but you can record a new transaction." Field "Reason (required)" 3–500 chars: "Enter a reason of at least 3 characters so the history explains the change." Dependency block identical to F6.9. Buttons [Cancel] (initial focus) [Void transaction] (destructive).
Success: toast "Voided #{seq}." with [Undo] for 10 s (Undo = re-creates the original via server "unvoid"/re-issue; if Arch prefers immutability, Undo records a new identical transaction and toast says "Restored as #{newSeq}.").

**Drawer states (all types)**
- Loading options (stakeholders/classes/grants): fields render with skeleton selects; submit shows "Loading…".
- Prerequisite missing: e.g. Grant options with no pool class → drawer body: "There's no option pool yet. Create a pool share class first." [Create option pool]; Convert with no SAFEs → "No outstanding SAFEs to convert." [Issue SAFE].
- Server 409 (concurrent change: ledger changed since validation): form-level alert "The ledger changed while you were editing (#{seq} was added). Review the updated limits and submit again." Re-run validation automatically.
- Server 422: map `errors[].field` to fields; unknown fields → summary box.
- Success: drawer closes; toast "{Type} recorded as #{seq}." with [View] [Add another] (Add another re-opens same type with stakeholder & date retained); new row highlighted at top of ledger; cap table caches invalidated.

---

## F7. Stakeholders list & create
**Entry**: `g s`, nav, palette "Find stakeholder…".
**Header**: `<h1>Stakeholders</h1>` + [New stakeholder] (`n`).
**Filters**: search (`/`), type segmented (All / Founders / Employees / Advisors / Investors / Entities).
**Table (grid)**: Name (+ email muted) · Type · Common · Preferred · Options (outstanding) · SAFEs ($) · FD shares · FD % (+ tiny inline bar) · Last activity. Default sort FD % desc.
**States**: loading skeleton; empty: "No stakeholders yet. Add founders, employees and investors — or they'll be created as you import a ledger." [New stakeholder] [Import CSV]; no match: "No stakeholders match “{q}”." [Clear search]; error template.

**Create / edit drawer**
| Field | Rules | Error copy |
|---|---|---|
| Name (required) | 1–160 chars; duplicate name allowed but warned | "Enter a name." / warning: "There's already a stakeholder named {name}. Save anyway if this is a different person or entity." |
| Type (required) | radio Founder / Employee / Advisor / Investor / Entity | "Choose a stakeholder type." |
| Email | optional; valid email | "Enter an email like name@example.com, or leave it blank." |
| External ID | optional ≤ 64 chars, unique (for CSV matching) | "External ID {id} is already used by {name}." |
Success: toast "Added {name}." → navigates to detail (or returns to the originating drawer with the new stakeholder selected when created inline).
Delete stakeholder: only if no transactions; else button disabled-with-reason helper "Stakeholders with ledger history can't be deleted."

---

## F8. Stakeholder detail
**Entry**: row open in Stakeholders / Cap table / Overview top holders, palette.
**Header**: breadcrumb (`<nav aria-label="Breadcrumb">` Stakeholders › {name}); `<h1>{name}</h1>` + type chip; actions [Grant options] [Issue shares] [More ▾: Transfer, Edit details, View in ledger].
**Summary tiles** (`Num`s): FD shares · FD % · Outstanding shares · Vested options (as of today) · Value at last PPS (labelled "Illustrative at ${pps}/share from {source}").
**Holdings table**: Class · Shares · Acquired via (tx links) · Cost basis.
**Grants section**: one card per grant: header "{qty} options @ ${strike} · granted {date} · {ISO/NSO}"; progress bar (vested/exercised/cancelled/unvested, with text legend, not color only); row actions [Exercise] [Cancel] [View in ledger].
**Vesting chart** (all grants stacked or per-grant selector `role="radiogroup"`): step-area chart x = date (vesting start → end), y = cumulative vested options; markers: cliff, today line ("Today: {n} vested"), exercises as dots; hover/focus crosshair shows "On {date}: {vested} vested, {unvested} unvested". Keyboard: chart focusable (`role="img"` with `aria-label` summary "Vesting for grant of 48,000 options: 12,000 vested at cliff on 1 Mar 2025, then 1,000 monthly until 1 Mar 2028. 20,000 vested today."); plus "Show data table" disclosure exposing monthly table (accessible alternative). `←/→` moves crosshair month by month when chart focused (announces values in polite live region).
**SAFEs section**: principal, cap, discount, status (Outstanding / Converted #seq), "Explain est. conversion".
**Activity**: this stakeholder's transactions (compact ledger rows).
**States**: loading skeleton; 404: "This stakeholder doesn't exist or was removed." [Back to stakeholders]; no holdings: "{name} doesn't hold anything yet." [Grant options] [Issue shares]; error template.

---

## F9. Share classes
**Entry**: `g k`, nav, palette "New share class", Ledger drawer "Create a share class" prerequisite link.
**List**: table ordered by seniority: Name · Kind (Common / Preferred / Option pool) · Authorized · Issued · Original issue price · Liq. multiple · Participation · Seniority · Conversion ratio. Mini "preference stack" visual on the right: vertical stacked bars showing seniority tiers (pari passu classes side by side) with total preference $ amounts.
**Create/edit drawer** fields:
| Field | Rules | Error copy |
|---|---|---|
| Name (required) | 1–60 chars, unique in company | "Enter a class name, like Series A Preferred." / "A class named {name} already exists." |
| Kind (required) | radio Common / Preferred / Option pool. Pool requires "Underlying class" select (common classes) | "Choose the common class these options convert into." |
| Authorized shares (required) | int ≥ 1; on edit ≥ issued (or reserved) | "Enter the authorized share count, like 5,000,000." / "{class} already has {issued} shares issued. Authorized can't be lower." |
| Original issue price (Preferred, required) | decimal > 0, ≤ 6 dp | "Enter the original issue price per share, like 1.2345." |
| Seniority (Preferred, required) | int ≥ 1 where 1 = paid first; equal numbers = pari passu. Control: number stepper + live stack preview. | "Enter a seniority rank of 1 or more (1 is paid first)." |
| Liquidation multiple (Preferred) | decimal 0–10, default 1.0, `×` adornment | "Enter a multiple between 0 and 10, like 1 or 1.5." |
| Participation (Preferred) | radio Non-participating (default) / Participating / Participating with cap | — |
| Participation cap (when capped, required) | decimal > multiple, ≤ 20; expressed as total return multiple of OIP incl. preference | "Enter a cap greater than the liquidation multiple ({m}×), like 3." |
| Conversion ratio (Preferred) | decimal > 0, ≤ 6 dp; default 1.0; helper "Common shares received per preferred share on conversion." | "Enter a conversion ratio greater than 0, like 1." |
| Plain-language summary (read-only) | e.g. "Paid first. Gets 1.0× its $2,000,000 back, then shares in the rest with common up to 3.0× total, or converts to common if that pays more." | — |
Edit of terms affecting history: banner "Changing terms affects every model and waterfall that uses {class}. The ledger itself is unchanged." Delete only when unused: "This class is used by {n} transactions and can't be deleted."
**States**: empty: "No share classes yet. Start with Common and an option pool; add preferred series when you raise." [Create Common] [Create option pool]; loading/error templates. Success toast "Saved {class}."

---

## F10. Round modeler
**Entry**: `g r` → scenario list; [New round scenario] (`n`, palette, Overview SAFE card); open scenario row.

### F10.1 Scenario list (`/rounds`)
Grid: checkbox (x) · Name · Pre-money · Raise · Post-money · PPS · Pool mode · Updated. Toolbar: [New scenario] [Compare selected] (enabled with 2–3 selected; with <2 shows helper "Select 2 or 3 scenarios to compare.") [Duplicate] [Delete].
Empty: "No scenarios yet. Model a priced round to see price per share and everyone's dilution before you sign." [New scenario]. Delete confirm: "Delete scenario {name}? This doesn't touch the ledger." [Cancel] [Delete scenario].
New scenario: creates draft named "Series {next letter} — {Mon YYYY}" based on today's cap table and opens editor with name field focused & selected.

### F10.2 Editor layout (`/rounds/:scid`)
Two-pane: **Inputs** (left, 400px, scrollable `<form aria-label="Round inputs">`) | **Results** (right). Header: editable name (inline text input, label "Scenario name"), status "Saved {relative time}" / "Unsaved changes" (with dot), [Save ⌘S] [Duplicate] [Model exit with this →] [⋯ Delete].
Base: "Based on cap table as of {date}" with [Change] (date picker) and a warning chip when ledger changed after scenario save: "Ledger changed since this was saved. [Refresh base]".

**Inputs**
| Field | Control | Rules | Error copy |
|---|---|---|---|
| Pre-money valuation (required) | money input + slider (log scale, range 10% – 1000% of current post-money estimate or $100k–$1b if none; snaps to $50k under $10m, $250k above) | > 0 | "Enter a pre-money valuation, like 24m." |
| New money investors (≥1 row) | repeatable rows: Investor (combobox existing stakeholder or new name) + Amount (money). [+ Add investor]. Row remove button `aria-label="Remove {name}"`. | name required; amount > 0; no duplicate investor | "Choose or type the investor's name." / "Enter an amount greater than 0." / "{name} is listed twice. Combine the amounts into one row." |
| Total raise | read-only sum `Num` + raise slider when exactly one investor | | |
| New class terms | collapsible: name (default "Series {X} Preferred"), seniority (default: senior to all existing / pari passu toggle), multiple (1.0), participation (Non-participating), cap, conversion ratio (1.0) | same rules as F9 | same copy as F9 |
| Option pool | radio "Pre-money (shuffle)" / "Post-money"; Target available pool after round (%) 0–50 with slider; OR "Add exact shares" mode toggle (int ≥ 0) | % 0–50; if current available already exceeds target: info (not error) "The pool already has {pct}% available — no top-up needed." | "Enter a pool target between 0% and 50%." |
| SAFEs to convert | checklist of outstanding SAFEs (default all checked): each row shows principal, cap, discount, computed conversion price & shares (`Num`) and which term won ("cap" / "discount") | | |
| Rounding | read-only note "Shares rounded down to whole shares; PPS to 6 dp (ROUND_HALF_UP → Arch to confirm)" | | |

**Results pane** (updates live < 50 ms on every input change and during slider drag)
1. KPI strip (`Num`s): Price per share · Post-money · New investor shares · Pool top-up shares · SAFE conversion shares · Founders' combined FD % (before → after).
2. Ownership chart: before vs after stacked horizontal bars (100%) by holder group with labels; toggle donut. `role="img"` + aria summary; data also in table below.
3. Before → After table: Stakeholder · Shares before · FD % before · New shares · Shares after · FD % after · Δ pp (negative = dilution, shown with "−" sign and down-arrow icon) · Sort by Δ. Groups as in F4. New investors & pool rows marked "New". Totals in tfoot (must equal 100.00% — any rounding residual shown in Explain).
4. Callouts (`role="note"`): e.g., "Pre-money pool shuffle dilutes existing holders only: founders bear {pp} pp of the top-up." / "SAFE {name} converts at the cap price ${p} (better than the {d}% discount)."

**Live behavior & a11y**
- Sliders: `role="slider"` with `aria-valuetext="$24,000,000 pre-money"`; text input and slider are two-way bound. During drag, results update visually; the results live region (`aria-live="polite"`, `aria-atomic="true"`, visually hidden) announces only after 500 ms of no change: "Price per share $1.8423. Post-money $30,000,000. Founders now own 52.10%."
- Engine runs client-side; when the client result differs from server's on save (should never happen), show banner "The server computed a different result for {field}. Showing the server's value. [Report details]" (copy diff to clipboard) — this is a correctness tripwire, log it.
- Invalid inputs: results pane keeps last valid result dimmed (opacity .5) with overlay "Fix the highlighted inputs to update results." (`role="status"`).
- Infeasible combos (e.g. pool target ≥ 100% − new money %): "These inputs can't balance: the pool target plus new investors would exceed 100% of the company. Lower the pool target or the raise." on the pool field.

**Save / duplicate / leave**
- ⌘S or [Save]: PUT scenario; success: status "Saved just now", toast "Saved {name}." Server validation errors map to fields.
- Navigating away with unsaved changes: `alertdialog` "Save changes to {name}?" [Save] [Discard] [Keep editing]; browser `beforeunload` guard too.
- Duplicate: creates "{name} (copy)", opens it, toast "Duplicated as {name} (copy)."
- Name rules: 1–80 chars, unique: "Enter a scenario name." / "A scenario named {name} already exists."

**States**: loading (inputs skeleton, results skeleton); scenario 404: "This scenario doesn't exist." [Back to scenarios]; empty cap table base: "There's nothing to model yet — the cap table is empty on {date}. Add transactions in the ledger first." [Go to ledger]; error template.

---

## F11. Scenario compare (`/rounds/compare?ids=a,b,c`)
**Entry**: list selection → [Compare selected]; palette "Compare scenarios…"; editor ⋯ "Compare with…".
**Layout**: columns = scenarios (first = baseline, selectable via "Set as baseline" in column header menu) + "Current cap table" optional column (toggle). Rows:
- Inputs: Pre-money, Raise, Pool mode, Pool target, SAFEs converting.
- Outputs: PPS, Post-money, FD shares after, new class pref total.
- Per stakeholder FD % after (all stakeholders, grouped) with Δ vs baseline (pp) in muted second line.
Differences highlighted (cells that differ from baseline get a subtle marker + `aria-label` suffix "differs from baseline by {x}").
Keyboard: table is a grid; `e` explains a cell. Export: [Export comparison CSV].
**States**: fewer than 2 valid ids: "Pick at least two scenarios to compare." with checklist picker; a scenario deleted: column shows "Scenario not found" with [Remove column]; loading/error templates.

---

## F12. Exit waterfall (`/exit?scenario=…&value=…`)
**Entry**: `g e`, nav, palette "Model exit at…", scenario editor "Model exit with this →", Overview quick action.
**Controls** (`role="toolbar"`):
- Base: select "Current cap table (as of today)" | each saved scenario ("{name} — post-money"). Unsaved scenario changes are not used; helper "Uses the last saved version."
- Exit value: money input + large slider (log scale $0 → max(10 × latest post-money, 2 × total liquidation preference, $10m)); `aria-valuetext="Exit value $45,000,000"`; keys per IA shortcut map; `Shift` 10× step. Quick chips: "1× post-money", "Total preferences", each breakpoint ("Jump to Seed converts").
- Net of: optional "Transaction expenses / debt" money (default 0): "Enter an amount of 0 or more." ; helper "Subtracted before preferences are paid."
- Group by: radio "Class | Stakeholder | Holder type".
- Options treatment: radio "Vested & unvested options exercised (FD)" (default) | "Vested options only" | "Exclude options"; options always pay net of strike (Explain shows).

**Breakpoint chart** (main visual)
- X: exit value (same domain as slider, log/linear toggle); Y: payout ($). One line per group (≤ 8 series; beyond → "Others"). Stacked-area toggle ("Lines | Stacked share of proceeds").
- Breakpoints: vertical dashed rules with numbered markers ①②③ and a legend list beside/below chart: "① $8.0m — Series Seed preference fully paid", "② $31.4m — Series Seed converts to common (better than its preference)", "③ $52.0m — Series A hits participation cap". Each marker and list item is a `Num` (explainable: shows why the breakpoint is at that value).
- Current exit value: vertical solid line synced with slider; draggable on the chart itself (same slider semantics; chart is not a second focus target — the slider is the accessible control).
- Hover/focus tooltip lists each series' payout at cursor value.
- Accessible alternative: chart `role="img"` with summary; "Show breakpoints as table" disclosure.

**Per-holder table** (at current exit value): Holder/Group · Class(es) · Shares (as-converted) · Takes (Preference / Converts to common / Participates — chip) · Preference $ · Participation/common $ · Total payout $ · % of proceeds · Per share $ · Multiple on invested (investors only). tfoot: total = exit value net of expenses (Explain shows any rounding residual allocation). Group rows expandable to stakeholders.
**Distribution summary bar**: horizontal 100% bar "Who gets the {exit value}": preferences vs common vs options, labelled.

**Live behavior**: identical to F10 (live < 50 ms, live region announcement 500 ms after settle: "At $45,000,000: Founders receive $21.3m, Series Seed $9.8m (converts), employees $6.1m."). Exit value in URL via `replaceState`.
**States**:
- Loading skeleton (chart frame + table rows).
- Empty cap table: "Nothing to distribute yet — the cap table is empty." [Go to ledger].
- No preferred classes: info note "All shares are common, so proceeds split pro rata. Add preferred classes to see preferences at work." (chart still shows, no breakpoints).
- Exit value 0: table shows all zeros; note "Move the slider to see who gets paid."
- Expenses ≥ exit value: field error "Expenses can't be larger than the exit value ({value})."
- Scenario base deleted / not found: "That scenario no longer exists. Showing the current cap table." (`role="status"`) and URL corrected.
- Error template.

---

## F13. Explain panel
**Purpose**: every computed number shows its derivation with real inputs.
**Open**: click / Enter / Space / `e` on any `Num` (F0.6); "Explain" links in error copy (F6.3); palette "Explain…" (lists explainable KPIs on the current page). URL hash `#explain={explainId}`.
**Container**: right `<aside id="explain-panel" aria-label="Explain">` (non-modal; page remains interactive; on < 1100px becomes modal sheet `role="dialog" aria-modal="true"`). Focus moves to panel heading on open; `Esc` closes and returns focus to the originating `Num`. Width 400px, resizable (drag handle `role="separator" aria-orientation="vertical" aria-valuenow`, arrow keys resize).
**Content structure**
1. Header: `<h2>` "{Metric name}" (e.g. "Price per share — Series A scenario"), context line ("As of 12 Nov 2026 · Fully diluted"), close button `aria-label="Close explanation"`.
2. Result: large value with unit; secondary precise value (full decimal string, 4 dp % / full-precision decimal).
3. Formula: one line in plain text math, e.g. `PPS = Pre-money ÷ Pre-money FD shares (incl. pool top-up & converting SAFEs)`.
4. Steps: `<ol>`; each step: label, formula with substituted values (`$24,000,000 ÷ 13,027,410 = $1.842271`), resulting value. Step values that are themselves computed are `Num`s → clicking pushes a sub-explanation onto a breadcrumb stack inside the panel ("Price per share › Pre-money FD shares"); `Backspace`/[← Back] pops.
5. Inputs: table Name · Value · Source — source links to the ledger tx (#seq), share class, scenario input field (link focuses that input in the editor), or "Company setting".
6. Conventions: rounding rules applied and residual handling (e.g., "Shares rounded down; 3 residual shares unallocated"), definitions with short glossary ("Fully diluted: …").
7. For waterfall payouts: a per-tier table "Tier 1 (seniority 1): Series A pref $10.0m → paid $10.0m in full; Tier 2 …; Remaining $X split among common-equivalents {n} shares @ ${per-share}"; plus "Conversion decision: Series Seed converts because common per-share $3.21 × 1.0 ratio > preference per-share $1.50."
8. For circular cases (pre-money pool + post-money SAFE): show the solved equation and the closed-form result; label "Solved simultaneously" with the system written out.
9. Actions: [Copy as text] (Markdown) [Copy as JSON] (raw inputs/steps for audit) — toast "Copied explanation."
**Live**: in modeler/exit pages the open panel tracks the same metric and recomputes during drags (no announcements during drag; one polite announcement on settle "Explanation updated: {value}").
**States**: loading (step skeleton); stale metric (the number no longer exists, e.g. row removed): "This number isn't on the page anymore." [Close]; error: "Couldn't load the explanation. [Retry]" — client-side explanations (computed by local engine) should never fail; server fallback only for server-only metrics.

---

## F14. CSV export & import
### F14.1 Export
- Ledger export: `[Export CSV]` on Ledger header / palette. Exports **all** transactions (respecting current filters if any filter active — dialog asks: radio "All transactions ({n})" (default) / "Only filtered ({m})", checkbox "Include voided transactions" default on). Filename `{slug}_ledger_{YYYY-MM-DD}.csv`, UTF-8, comma, RFC 4180 quoting, header row, decimals as plain strings (no thousands separators, `.` decimal), dates ISO.
- Cap table export: see F4.
- Success toast: "Exported {n} transactions."
**Canonical ledger CSV schema** (also the import format; documented in OpenAPI/README):
`seq,date,type,stakeholder,stakeholder_external_id,stakeholder_type,counterparty,counterparty_external_id,share_class,quantity,price_per_share,amount,grant_ref,safe_ref,strike_price,vesting_start,vesting_months,cliff_months,vesting_frequency,expiration_date,option_type,valuation_cap,discount,conversion_price,reason,return_to_pool,certificate_id,ref,status,void_reason,note`
- `type` ∈ `issue_shares|grant_options|exercise|transfer|cancel|issue_safe|convert`.
- `ref` = this row's stable reference (export uses tx id); `grant_ref`/`safe_ref` point to the `ref` of an earlier row.
- `discount` as percent number (`20` = 20%). `status` ∈ `active|voided` (import ignores voided rows unless "Import voided rows as voided" checked).

### F14.2 Import wizard (`/ledger/import`, full page, 4 steps, `<ol aria-label="Import steps">` with `aria-current="step"`)
1. **Upload**: dropzone + "Choose file" button (the dropzone is a `<label>` for a visually hidden file input — keyboard accessible). Accept `.csv`, ≤ 10 MB. [Download template CSV] link. Errors: "Choose a .csv file." / "This file is {size} MB. The limit is 10 MB — split it into smaller files." / "This file is empty." / "We couldn't read this file as UTF-8 CSV. Re-save it as ‘CSV UTF-8’ and try again."
2. **Map columns**: table: Your column · Sample values (first 3) · Maps to (select of schema fields + "Ignore"). Auto-mapped by header name (case/space/underscore-insensitive + synonyms: "shares"→quantity, "holder"/"name"→stakeholder, "class"→share_class, "pps"/"price"→price_per_share). Required mapped: date, type, stakeholder, quantity-or-amount. Error: "Map a column to {field} — it's required." / "{field} is mapped twice ({col1}, {col2}). Map it once." Options: Date format select (auto-detected: `YYYY-MM-DD`, `MM/DD/YYYY`, `DD/MM/YYYY`; ambiguous → required choice "Some dates could be either day-first or month-first. Pick the format your file uses."). "Create stakeholders that don't exist" checkbox (default on), "Create share classes that don't exist" (default off: missing class = row error).
3. **Validate (dry run)**: server replays rows in date order on top of the current ledger (or "Replace — company ledger must be empty" mode; replacing a non-empty ledger is not offered). Shows summary: "{ok} rows ready · {err} rows with errors · {warn} warnings · {newStakeholders} new stakeholders". Errors table (grid): Line · Column · Value · Problem (exact row-level copy, same messages as F6, prefixed with the row context, e.g. "Line 42, quantity: Only 12,000 options are vested and unexercised on 2024-06-01. Reduce the quantity."). Filter: Errors / Warnings / All rows. [Download errors CSV] (original rows + `error` column). Cannot proceed while errors > 0: button text "Fix {n} errors to continue" with helper "Edit your file and upload it again — we'll keep your column mapping." [Re-upload].
4. **Confirm & import**: summary of what will be created (by type counts, new stakeholders/classes list), cap table preview delta (FD before → after). Button "Import {n} transactions". Atomic all-or-nothing with idempotency key. Progress: determinate bar `role="progressbar"` if > 1,000 rows.
   Success: navigate to Ledger filtered to `imported=batchId` with banner "Imported {n} transactions on {date}. [Undo import]" (undo = void all rows in batch with reason "Import undone", confirm dialog). Failure (server rejects at commit due to concurrent change): "The ledger changed during import. Re-run validation to continue." [Re-validate].
**States**: each step has loading (validation spinner with "Checking {n} rows…", polite live region), error template for network failures, and the wizard preserves state on Back.
