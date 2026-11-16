# Lintel UI spec

Tokens: `web/src/tokens.css` (Tailwind utilities: `bg-surface text-muted border-border text-allow bg-deny-bg` ...). Never hard-code colors. Both themes AA verified (text >= 5:1, outcome fg on bg >= 5.4:1).
Mockup: `mockup.html`, `mockup-light.png`, `mockup-dark.png` (reference pixels for Policy Studio).

## 1. Brand
- Lintel = the beam over a door. Visual language: architecture, stone, brass. Calm, dense, exact. Not playful.
- Neutrals are warm stone (not blue-grey). One accent: **brass** (`accent`), used only for primary action, focus-adjacent selection, the logo mark, active nav. Outcome colors are never the accent.
- Fonts: Inter Variable (UI), JetBrains Mono Variable (ids, trace, conditions, counts in chips), Fraunces Variable (page titles H1 and sign-in only, weight 560, never in tables).
- Logo mark: 20px square, 2px brass bar across the top with two 2px posts down (a lintel over a door), text "Lintel" in Fraunces 600.
- Shapes: radius 4 (inputs, buttons, chips), 6 (cards, popovers), 10 (modal, drawer). 1px borders, shadows only on floating layers (menu/palette/modal/drawer/toast). No gradients. No emoji.
- Spacing 4px grid. Row height 36 (dense tables 32). Page gutter 24. Max content width: none (console fills window); text blocks max 65ch.
- Outcomes are ALWAYS paired with a glyph so color is never the only cue: allow = check "✓", MFA = shield-key "◆" (use a 12px SVG), deny = bar "⊘". Changed = 2px `changed` ring + 6px corner dot.
- Dark theme is first-class; theme toggle in sidebar footer: System / Light / Dark, stored in localStorage, sets `data-theme` (System removes the attribute).

## 2. App shell
- Sidebar 232px (collapses to 56px icon rail below 1100px). Items: Overview, People, Groups, Apps, Policies, then footer: theme, signed-in admin, Sign out. Item 36px high, active = `accent-soft` bg + 2px brass left bar + `fg` text. Each item shows its shortcut as `g o` hint in `faint` mono on hover/focus.
- Top bar 48px: breadcrumb (left), search trigger "Search or jump to…  Ctrl K" (center-left, 320px), draft indicator on Policies pages only (right).
- `<nav aria-label="Main">`, current item `aria-current="page"`. Skip link "Skip to content" first in DOM. `<main id="main" tabindex="-1">`; focus moves to its H1 on route change.
- Global keys (ignored when typing in a field): `Ctrl/Cmd+K` palette, `/` focus page search, `g o|p|g|a|l`: Overview, People, Groups, Apps, poLicies (`g l`). `?` opens shortcut sheet. `Esc` closes the topmost layer.

## 3. Components
**Button** (h 32, px 12, text-sm 500). Primary: `bg-accent text-on-accent`, hover accent-hover. Secondary: `bg-raised border border-border-strong`. Ghost: transparent, hover `bg-sunken`. Danger: `bg-danger-bg text-danger border border-danger`; the confirm button in destructive dialogs is solid danger (`bg-danger text-bg`). Disabled: 50% opacity, `aria-disabled`, not removed from tab order if a tooltip explains why. Loading: spinner replaces label width-stable, `aria-busy="true"`. Icon-only needs `aria-label` + tooltip. Min hit 32px (40px on touch).

**Input / Textarea** h 32, `bg-raised border border-border-strong rounded-sm px-3`, placeholder `faint`. Focus: border `focus` + 2px outline. Label above (text-xs 600 `muted`), help below (text-xs `muted`), error below with `danger` + icon, `aria-invalid="true"`, `aria-describedby` to help/error. Search input has leading magnifier and trailing `/` kbd hint when empty.

**Select** native `<select>` styled like Input with chevron for <=8 options; combobox (role=combobox, listbox, `aria-activedescendant`) for groups/users/apps pickers with type-ahead. Multi-select shows chips inside the field.

**Table** `<table>` real semantics, sticky header (`bg-surface`, text-xs 600 uppercase tracking-wide `muted`), rows 36px, hover `bg-sunken`, selected row `bg-accent-soft`. Row is navigable: `j/k` move, `Enter` opens drawer, `x` select. Sortable headers are buttons with `aria-sort`. Numeric columns right-aligned `tabular`. Footer: "Showing 1-50 of 123" + Prev/Next. Cell text truncates with title tooltip; never wraps rows.

**Badge / outcome chip** h 20, px 6, radius 4, text-2xs 600 mono-free. Variants: status (success/warn/danger/info/neutral: `*-bg` fill, `*` text, 1px same-color 30% border) and outcome chips: `✓ Allow`, `◆ MFA · webauthn`, `⊘ Deny`. Chip text never color-only.

**Drawer** right, 480px (full width <700px), `bg-surface`, shadow-lg, scrim over the page. `role="dialog" aria-modal="true" aria-labelledby`. Header: avatar/initials, title, close `Esc`. Tabs inside use `role=tablist`, arrows to move. Focus trapped, returns to invoking row on close. Footer sticky for actions.

**Modal** 480px (560 for publish), radius 10, shadow-lg, scrim `scrim`. `role="dialog"` (`alertdialog` for destructive). Initial focus: first field, or the safe button in destructive. Actions right-aligned: secondary left of primary.

**Toast** bottom-right stack, max 3, 360px, `bg-raised border shadow-md`, left icon by status, auto-dismiss 5s (errors persist, with close). Container `role="region" aria-label="Notifications"` with `aria-live="polite"` (errors `role="alert"`). Pause on hover/focus. Undo action where possible ("Undo").

**Command palette** Ctrl/Cmd+K. 600px, top 15vh, `role="dialog"` + `role="combobox"` input + `role="listbox"`; results grouped (People, Apps, Policies, Groups, Actions) with group headers; `↑/↓` move, `Enter` go, `Esc` close, `Tab` cycles groups. Each row: icon, name, secondary text (email / client id), type tag right. Fuzzy match with highlighted chars. Actions: "Go to Overview", "New user", "New app", "Publish draft", "Toggle theme". Live region announces "N results".

## 4. Signature components
**Rule list** (Policy Studio left, 440px min, resizable to 560). Each rule is a row card (`bg-raised border rounded-md`, 12px padding, 8px gap), top to bottom order = priority, with a position number (mono, `faint`).
- Row anatomy: drag handle (6-dot grip, 24px hit) | order number | rule name (inline editable on double-click or `F2`) | enable switch | outcome chip | overflow menu (Duplicate, Delete). Second line: conditions as mono chips: `group = Contractors`, `zone ≠ VPN`, `country in [DE, FR]`, `risk >= high`. Click a chip to edit it in a popover (field, operator, value).
- Final row is the fixed "Default rule: Deny" (no handle, not removable, action changeable only between Deny/MFA/Allow via select).
- Changed rows (vs published) get a 3px `changed` left edge + "Edited" / "New" tag. Disabled rows 55% opacity with strike-less "Off" tag. The rule matched by the current simulation is outlined with `accent` 2px and tagged "Matched".
- Drag: pick up on handle (pointer); dragged row lifts (shadow-md, 1.01 scale), a 2px brass drop line shows target; Esc cancels. 
- **Keyboard reorder:** focus the row (`role="listitem"` inside `role="list" aria-label="Rules, in priority order"`, rows `tabindex=0` roving). `Alt+↑` / `Alt+↓` move the focused row one step; `Space` on the handle toggles grab mode (arrows move, Space drop, Esc cancel). Live region (`aria-live="assertive"`, visually hidden) announces: "Contractors outside VPN moved to position 2 of 6." Handle: `aria-roledescription="sortable"`, `aria-label="Reorder Contractors outside VPN"`, `aria-describedby` hint "Press Alt and arrow keys to move".
- `Enter` edits, `Delete` removes (with undo toast), `E` toggles enabled, `N` adds rule below.
- Every change: debounce 150 ms then POST simulate + impact; stale responses discarded by request id.

**Simulator panel** (right top, 'Simulator' H2). Form grid 2 columns: User (combobox), App (combobox), Network zone (select), Country (select), Device platform (select), Risk (segmented low/medium/high). Result card below: big outcome chip (24px text) + one line reason "Matched rule 2: Engineering on Data Warehouse" + toggle "vs published: Allow → MFA" when different. Region `aria-live="polite"` with `aria-busy` while loading (result dims 60%, no layout jump). Sits above the trace.

**Decision trace** (inside Simulator). Ordered `<ol>` of steps in mono text-xs: each = number, rule name, and condition results with `✓`/`✗` per condition (text "pass"/"fail" for screen readers). Failed rule: first failing condition highlighted in `deny` text "zone ≠ VPN: failed (zone is Anywhere)". Skipped (disabled) rules `faint`. Matched rule: `bg-accent-soft`, bold, chip with outcome, trace stops after it ("Remaining rules not evaluated"). Collapsible, default open. "Copy trace" button.

**Impact heatmap** (right bottom). Header: H2 "Impact", counters as chips: `+12 newly denied` (deny), `+7 newly MFA` (mfa), `−30 MFA` (neutral/allow), `0 newly allowed` as applicable, plus "vs published v14" and a Publish-readiness line. Counters have `aria-live="polite"`.
- Grid: rows = groups (name + member count), columns = apps (column header rotated -45deg, truncated, full name in tooltip), cell 28x24, gap 2. Cell fill `*-bg` with the glyph in `*` fg; shows share view: group cell = dominant outcome; a small 3-segment bottom bar shows allow/mfa/deny proportions when mixed. Row chevron expands to users (cells exact outcomes).
- Changed cell: 2px `changed` ring + corner dot; a filter toggle "Show only changed" (key `c`) dims others to 35%.
- Cell = `button`, `aria-label="Contractors, Payroll: 14 deny (was 9). 3 changed"`. Arrow keys move in a 2D grid (`role="grid"`, `role="row"`, `role="gridcell"`), `Enter` opens popover with counts and "Trace a sample user" which loads that user+app into the Simulator. Legend below: Allow, MFA, Deny, Changed.
- Loading: skeleton cells shimmer (disabled with reduced motion). Stale data stays with 60% opacity and "Updating…".

## 5. Common state copy
Loading text for list pages: skeleton rows, `aria-busy`, SR text "Loading {things}". Error pattern: inline panel with icon, message, "Try again" button; toast only for action failures. Success: toast.

## 6. Screens

### 6.0 Sign-in
- Purpose: admin sign-in. Centered 360px card on `bg`, Fraunces "Sign in to Lintel", fields Email, Password, button "Sign in". Footer: "Self-hosted. Your directory, your data."
- Empty: n/a. Loading: button "Signing in…" disabled. Error (401): "That email and password don't match. Check them and try again." (`role="alert"`, focus returns to Password, no field enumerates which is wrong). Error (not admin): "This account can't use the admin console. Ask an admin to grant access." Error (network): "Can't reach the Lintel server. Check your connection and try again." Success: redirect to Overview, toast none.
- Keys: `Enter` submits. Autofocus Email. `autocomplete=username/current-password`.

### 6.1 Overview
- Purpose: health at a glance. Layout: row of 4 count tiles (People, Groups, Apps, Policies; each links) / left 2/3 "Sign-ins, last 24 hours" stacked bar chart per hour (allow/MFA/deny, with legend and table alternative `<details>View as table</details>`) / right 1/3 "Pending draft" card ("Draft has 3 changes · Open Policy Studio") / bottom "Recent denials" table (time, person, app, rule, "Why?" button opens trace in popover).
- Empty (no sign-ins): chart replaced by "No sign-ins in the last 24 hours. Sign-ins through Lintel appear here as they happen."; denials: "No denied sign-ins. Nothing has been blocked recently."
- Loading: tile and chart skeletons. Error: "Couldn't load the overview. Try again."; each panel fails independently. Success: data shown, chart bars `aria-label="14:00 to 15:00: 62 allowed, 14 MFA, 3 denied"`.
- Keys: `g o`, `r` refresh. Chart is `role="img"` with `aria-describedby` to the table.

### 6.2 People (+ user drawer)
- Purpose: directory. Layout: page header "People" + "New person" primary; toolbar: search (`/`), Group select, Status select (All/Active/Suspended), count; table columns: Name (avatar+name+email), Department group, Country, Factors (chips: `webauthn`, `totp`, `none` in warn), Status badge, Last sign-in.
- Drawer tabs: Profile (edit form: name, email, country, department, admin switch; Save/Cancel), Groups (chips + "Add to group"), Factors (read-only list with enrollment flags and `Enroll`/`Remove` toggles for demo), Apps ("Apps this person can reach": app + outcome chip under the published policy, "Why?" opens trace), Activity (audit log: time, app, outcome chip, "Show trace"). Footer: "Suspend" (danger secondary) or "Activate".
- Suspend modal: title "Suspend Dana Okafor?", body "Dana will be signed out and denied everywhere until you activate their account.", buttons "Cancel" / "Suspend". Toast "Dana Okafor suspended." with Undo.
- Empty (no people): "No one in the directory yet. Add the first person or start Lintel with seed data." [New person]. Empty (filter): "No one matches these filters." [Clear filters]. Loading: 10 skeleton rows. Error: "Couldn't load people. Try again." Success toast: "Person created." / "Changes saved."
- Create form errors: "Enter an email address like name@company.com." / "That email is already in the directory."
- Keys: `/`, `j/k`, `Enter`, `Esc`, `n` new person.

### 6.3 Groups
- Purpose: who belongs where, and what the group can open. Layout: two-pane: left list (name, member count, search) 320px; right detail with tabs Members (table + "Add members" combobox, remove button per row) and Apps (assigned apps list + "Assign app"). Header: group name, description, "New group".
- Empty (none): "No groups yet. Groups give people access to apps." [New group]. Empty (members): "No members. Add people to give them this group's apps." Empty (apps): "No apps assigned. Members can't reach any app through this group."
- Loading skeletons. Error: "Couldn't load groups. Try again." Remove member modal: "Remove Dana Okafor from Contractors? They lose access to apps assigned only through this group." Success toast: "Added 3 people to Contractors." / "Removed Dana Okafor."
- Keys: `j/k` list, `Enter` focus detail, `a` add.

### 6.4 Apps
- Purpose: register OIDC apps and see which policy guards them. Layout: card grid (3 columns): name, client id (mono, copy), policy name chip, assigned group count. Click opens edit page/drawer: Name, Redirect URIs (one per line, validated), Client ID (read-only, copy), Policy (select), Assigned groups (multi-select).
- Create: after "Create app", modal "Save your client secret": secret in mono with Copy; warning "This is the only time Lintel shows this secret. Store it now." Checkbox "I saved the secret" enables "Done".
- Empty: "No apps registered. Register an app so people can sign in through Lintel." [New app]. Loading: card skeletons. Error: "Couldn't load apps. Try again." Field error: "Redirect URIs must start with https:// (or http://localhost)." Success toast: "App created." / "Changes saved."
- Keys: `n` new app, `Enter` open card, arrows move among cards.

### 6.5 Policies
- Purpose: list policies, open Studio, publish history. Layout: table (Policy, Applies to N apps, Published version "v14", Draft state "3 changes" warn / "No changes" neutral, Updated). Row opens Studio. Header action "New policy".
- Empty: "No policies yet. A policy decides who is allowed, challenged with MFA or denied." [New policy]. Loading skeleton rows. Error: "Couldn't load policies. Try again."

### 6.6 Policy Studio (signature)
- Purpose: edit a draft, see impact before publishing. Layout (>=1280): top bar (policy name, "Draft · based on v14", "3 changes", Discard draft, History, Publish primary) / two columns: left Rule list (flex 5), right Simulator over Impact (flex 7; Simulator ~300px tall, Heatmap fills). <1280: stack. History opens a drawer: versions list (v14 Published by Priya N., date, summary), "View" and "Revert to this version" (modal: "Revert to v12? This replaces your draft with v12. You can still discard it.").
- Publish modal: title "Publish 3 changes to Payroll policy?", list: "Rule moved: Contractors outside VPN, 3 to 1", "Rule added: Block high risk", "Rule changed: Engineering on Data Warehouse, MFA every sign-in"; impact summary "12 people newly denied · 7 newly asked for MFA · 30 no longer asked for MFA"; buttons "Cancel" / "Publish v15". Success toast "Published v15." Error toast "Couldn't publish. Someone else published v15 first. Reload the draft to review changes." (reload action).
- States. Empty rules: "No rules yet. Without rules, everyone is denied by the default rule." [Add rule]. Heatmap empty (no groups/apps): "Nothing to evaluate. Add groups and apps first." Loading: rule skeletons; heatmap "Evaluating 120 people across 10 apps…". Error: heatmap panel "Impact couldn't be calculated. Your draft is saved." [Try again]; Publish disabled with tooltip "Impact must load before you can publish". Success: counters + grid; toast on save "Draft saved" (autosave, status text "Saved just now" in top bar, `aria-live=polite`).
- No changes: Publish disabled, tooltip "No changes to publish". Counters read "No changes vs v14".
- Keys: `Alt+↑/↓` reorder, `n` add rule, `e` toggle, `F2` rename, `Delete` remove, `Ctrl/Cmd+Enter` Publish (opens modal), `Ctrl/Cmd+Z` undo last edit, `c` show only changed, `s` focus simulator user. `Esc` closes popovers.
- ARIA: panes are `<section aria-labelledby>`; rule list per 4; heatmap grid per 4; counters region `aria-live="polite"`; publish modal `role=dialog`.

## 7. Responsive
>=1280 full; 1024-1279 sidebar collapses to rail, Studio stacks; <900 table columns hide secondary (Country, Last sign-in), drawers full width. Supports 360px; console is desktop-first.
