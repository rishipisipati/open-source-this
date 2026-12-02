# Seedline design spec

Tokens: `web/src/tokens.css` (Tailwind 4 `@theme`). Mockup: `design/mockup.html`, `mockup-light.png`, `mockup-dark.png`.
Fonts: `@fontsource-variable/instrument-sans` (UI), `@fontsource-variable/jetbrains-mono` (numbers, handles, kbd).
Theme: `<html class="dark" data-theme="dark">` = dark; `class="light"` = light; neither = `prefers-color-scheme`. Pre-paint inline script reads localStorage `seedline.theme` (light|dark|system).

## 1. Brand
Personality: precise, quiet, fast. A flight-instrument panel for affiliate spend, not a SaaS dashboard.
Not a generic admin template because: (1) cool green-biased neutrals and one verdigris accent, used only for "ours / after / primary"; (2) all numbers, handles and money are mono with tabular numerals, so columns read like a ledger; (3) dense 36px rows, 4px/6px radii, 1px borders instead of shadows and card stacks; (4) every list is keyboard-driven and shows its shortcuts as `kbd` chips; (5) every automated decision shows its evidence (value vs threshold), never a bare score.
Voice: plain, active, specific. No exclamation marks, no emoji. Verbs on buttons ("Approve", "Publish v8").
Color rule: accent = primary action and the "after/ours" chart series. Green/amber/red/blue = status only. Amber outline = "changed by this draft".
Money: integer cents rendered `$9,420` (no decimals ≥ $100 in aggregates, 2 decimals for per-unit like `$12.40`), class `num`. Negative: `-$31` in danger-fg. Rates `52%`, ROI `2.62x`.

## 2. Components
- **Button** 30px high, 6px radius, 13px/550. Primary (accent fill, optional `kbd`), Secondary (surface + border-strong), Ghost, Danger (danger fill, used only for destructive confirm). Loading: spinner replaces label width-stable, `aria-busy`. Disabled 45% opacity, `aria-disabled`. Focus: 2px `--color-focus` outline, 2px offset.
- **Input** 32px, border-border-strong, surface bg, radius-md; focus border accent + 3px accent-subtle ring. Label above in 12px/550; helper below 12px muted; error replaces helper in danger-fg with `aria-describedby` + `aria-invalid`. Numeric inputs mono, right-aligned, unit suffix inside (`$`, `%`, `x`).
- **Select / combobox** same box as input, chevron right; menu = surface-raised, shadow-md, 32px options, typeahead, Enter selects, Esc closes. Role `combobox`/`listbox`.
- **Table** 36px rows (`--layout-row`), sticky header 28px on sunken with `label` style, sortable headers show arrow and `aria-sort`; numeric columns right-aligned mono; row hover sunken; selected row accent-subtle with 2px accent inset-left; focused row (j/k) has 2px focus ring inset. Row actions appear on hover/focus, never the only path.
- **Drawer** right, 30rem, surface-raised, shadow-lg, scrim not applied (table stays live); slides 180ms ease-out; focus moves to drawer heading, Esc closes and returns focus to the row. `role="complementary"` with `aria-label`.
- **Modal** 28rem max, centered, scrim, shadow-lg, radius-lg; focus trap; first focus = least destructive action; Esc closes. `role="dialog" aria-modal`.
- **Sidebar** 13.5rem, surface, 32px items, active = accent-subtle + 2px accent inset-left, `aria-current="page"`; each item shows its `g x` chord; Requests shows pending count pill (warn). Footer: shop name, simulator day, theme segmented control, `? shortcuts`. Under 1200px collapses to 3.5rem icon rail with tooltips.
- **Toast** bottom-center, 360px, surface-raised + shadow-md, 3px left status bar, 5s auto-dismiss (8s with Undo), `role="status"` (errors `role="alert"` and persist). Max 3 stacked.
- **Badge / stage pill** 20px, pill radius, 11.5px/600, 6px dot + label. Stage colors: prospect/invited neutral, accepted/sample_requested info, sample_approved/shipped accent, posted success, selling success (filled dot ring), declined/rejected danger, ghosted warn. Verdict pills: Auto-approve success, Send to review info, Auto-reject danger. Never color alone: label always present.
- **KPI tile** surface, 1px border, 12px padding. `label` caption, 24px mono value, delta chip (success/danger, arrow glyph + sign), 7-point sparkline right. Whole tile is a link to its detail.
- **Chart style** SVG, no gradients/3D. 1px `--color-chart-grid` horizontals only, 11px mono tick labels in fg-subtle, area fill at 12% of series color, 2px line, endpoint dot with value label, series order chart-1..5 (chart-1 = ours/after, comparison = dashed fg-muted). Tooltip: surface-raised, mono values, follows nearest x via arrow keys too. Every chart has a visually-hidden data table (`<table class="sr-only">`) and `role="img"` + summary label.
- **kbd chip** mono 10.5px, 2px bottom border. Shown beside actions; `?` opens the full list.

## 3. Signature: Rules editor with live 90-day replay
Layout: top bar (breadcrumb, `Live vN` pill, `Draft vN+1, k changes` pill, History `h`, Discard, Publish `Cmd+Enter`), left = editor (fluid), right = replay pane (26rem, border-left). See mockup.
**Rule card**: left gutter (sunken) has drag grip and order number; body has name (inline editable, `F2`), action pill, "N of M matched" (from replay, mono), then ordered conditions. Collapsed card shows conditions as mono chips; the focused card expands to rows: index, field select, operator, value input, per-condition "was X" strike-through if changed, delete. Conditions joined by `AND` (all must hold). Rules joined by "first match wins"; fallthrough card (dashed) at bottom shows the default action. Changed values: amber outline + `was` text. Drag reorders both rules and conditions (grip, or `Alt+Up/Down`); announce "Moved rule 2 to position 1" via aria-live.
**Replay pane**: header (`Replay, last 90 days`, live latency `142 ms`, "412 real requests, v7 (live) vs draft v8"). Debounce 150ms; while pending the numbers dim to 60% and a 2px progress line runs under the header (no layout shift).
1. Compare table: Approved, Sample spend, Attributed GMV, Posted rate; columns v7 / v8 / Change. Change colored by whether it is good (spend up = danger-fg, GMV up = success-fg).
2. ROI delta block (accent-subtle): big mono `+0.21x`, `2.41x to 2.62x`, weekly sparkline (solid = draft, dashed = live).
3. Flip list: filter segmented control (All / Would sell / Wasted). Row = handle, tier, direction pill (`Reject -> Approve`), product, realized outcome (`sold $2,140` or `posted 0 videos, -$31`), then **explanation chips**, one per condition: `followers 22,400 >= 20,000`. Chip states: ok (success), failed (danger), "new" amber outline = this condition's result differs because of the edit, border-only. `j/k` move, `e` expands full trace, `Enter` opens creator drawer.
Publish: modal "Publish v8?" showing the compare summary and a required one-line change note; success toast "Published v8. Live now."; History lists versions with author, note, and `Restore as draft`.

## 4. Global keyboard
`g o` Overview, `g r` Requests, `g u` Rules, `g c` Creators, `g m` Outreach, `?` shortcut sheet (modal), `/` focus the screen's search, `Esc` close/blur, `Cmd/Ctrl+K` not used. Chords time out after 1s and show a small "g..." hint bottom-left. Shortcuts are disabled while typing in inputs. Every shortcut has a visible button equivalent.

## 5. Screens
Common ARIA: one `h1` per screen; landmarks `nav`, `main`, `aside`; live regions for toasts and replay result (`aria-live="polite"`, "Replay updated: 45 more approvals"); skeletons `aria-busy="true"`; contrast AA in both themes; targets >= 28px.

### 5.1 Sign-in
Purpose: authenticate the single admin. Layout: centered 24rem panel, wordmark, tagline "Affiliate ops you can explain.", email, password, `Sign in`. Demo hint line when SEED_DEMO: "Demo build. Credentials are in .env.example."
- Empty: fields blank, button enabled. Loading: button "Signing in...", fields disabled. Error: "Email or password is incorrect. Check both and try again." (inline, `role="alert"`, focus returns to email). Network error: "Can't reach the Seedline API. Check that the server is running." Success: redirect to Overview, no toast.
Keys: `Enter` submits. ARIA: form labelled "Sign in", errors linked with `aria-describedby`.

### 5.2 Overview
Purpose: is the program paying off, and what needs me. Layout: header with title + `Advance simulator 1 day` button (`s`); KPI row of 4 (GMV 30d, Sample spend 30d, ROI, Posted rate); below, 2 columns: funnel by stage (horizontal bars, count + % conversion) and GMV-by-day chart (30 days, spend overlay dashed); bottom 2 tables: Top 5 / Bottom 5 creators by ROI. A banner row "14 requests waiting. Triage them" links to Requests.
- Empty: "No activity yet. Advance the simulator to generate requests, videos and orders." + primary `Advance simulator 1 day`. Loading: skeleton tiles/charts at final size. Error: "Couldn't load the overview. Retry" with `Retry` button and error code in mono. Success: toast after advance: "Advanced to day 125. 9 new requests, 31 orders."
Keys: `s` advance, `t` toggles chart range 30/90 days. ARIA: KPI tiles are links with full-sentence labels ("GMV last 30 days, $78,950, up 12 percent"); charts per component spec.

### 5.3 Requests (triage inbox)
Purpose: decide pending sample requests fast, with evidence. Layout: left list (table, 36px rows: checkbox, creator, product, requested-ago, verdict pill, est. ROI), right detail pane (26rem) for the focused row: creator stats (followers, avg views, gmv 30d, posting rate, open samples), product cost line (`COGS $8.40 + ship $5.20`), and the **verdict trace**: each condition as a chip with actual vs threshold and the matching rule name/version. Filter bar: tier, category, verdict, search `/`. Bulk bar appears when selection > 0: `Approve 6`, `Reject 6`.
- Empty: "Inbox zero. No requests are waiting. New ones arrive as the simulator advances." Loading: 8 skeleton rows. Error: "Couldn't load requests. Retry". Success toast: "Approved @glowwithmaya, Hydra-Silk Serum 30ml. Undo" (8s); bulk: "Approved 6 requests. Undo".
Keys: `j`/`k` next/prev, `a` approve, `r` reject, `x` toggle select, `Shift+x` select range, `e` expand explanation, `u` undo last, `Enter` open creator drawer. Focus advances to the next row after a decision. ARIA: list is `role="grid"` with roving tabindex; row announces "Maya Chen, @glowwithmaya, Hydra-Silk Serum 30ml, rule would auto-approve"; decisions announced via live region.

### 5.4 Rules
Purpose and layout: section 3. 
- Empty (no rules): "No rules yet. Every request goes to your inbox. Add a first rule to auto-approve proven creators." `Add rule`. Loading: skeleton cards and replay pane with "Replaying 412 requests..." Error (replay): pane shows "Replay failed. Your draft is safe. Retry" and Publish is disabled; error (load): "Couldn't load rules. Retry". Success: toast "Published v8. Live now." Draft with no changes: Publish disabled, tooltip "No changes to publish."
Keys: `n` new rule, `c` add condition, `Alt+Up/Down` reorder, `F2` rename, `h` history, `Cmd+Enter` publish, `Cmd+Z` undo edit. ARIA: rule list `role="list"`, drag handle `button` "Reorder rule 2, press space to lift", conditions in `role="group"` labelled with rule name; replay pane `aria-live="polite"`.

### 5.5 Creators (CRM)
Purpose: find who sells; see honest ROI. Layout: filter bar (tier, stage, category, ROI range, search `/`), table: creator (avatar initials + handle), tier, stage pill, followers, posting rate, GMV 30d, cost, ROI (mono, colored), last activity. Click or `Enter` opens the **drawer**: header (handle, display name, tier, stage pill, `Move stage` select), tabs `Overview | Requests | Videos | Orders | Notes` (`1`-`5`). Overview: ROI breakdown stacked bar (sample COGS, shipping, commission vs attributed GMV) with payback days, stage timeline (vertical, dated), tags (editable chips).
- Empty: "No creators match these filters. Clear filters" (and for a brand-new shop: "No creators yet. Advance the simulator to bring in creators."). Loading: skeleton rows; drawer skeleton. Error: "Couldn't load creators. Retry". Success: toast "Saved note" / "Moved @glowwithmaya to posted."
Keys: `j/k`, `Enter` open drawer, `Esc` close, `[`/`]` previous/next creator while drawer open, `t` add tag, `n` focus note. ARIA: table `aria-sort`; drawer focus management per component spec.

### 5.6 Outreach
Purpose: send invites to the right audience within a daily cap. Layout: left campaign list (name, status pill draft/running/paused/done, sent/accepted/declined counts, outbox progress bar); right composer for selected/new campaign: audience filter (same filter set as Creators) with **live count** "312 creators match" (150ms debounce, from API), message template textarea with `{{handle}}`, `{{first_name}}`, `{{product}}`, `{{commission}}` insert menu, preview card rendered for a sample creator (with `Next sample` `]`), daily cap number input, `Launch` / `Pause`. Outbox table under the campaign: creator, state (queued/sent/accepted/declined), time.
- Empty: "No campaigns yet. Pick an audience, write a message and launch your first outreach." `New campaign` (`n`). Loading: skeleton list and composer. Error: "Couldn't load campaigns. Retry"; validation: "Template uses {{discount}}, which isn't a known variable." Success: toast "Launched Spring Serum Seeding. 40 invites queued today."
Keys: `n` new, `Cmd+Enter` launch, `p` pause/resume, `]`/`[` change preview creator. ARIA: live count `aria-live="polite"`, template field labelled with variable list in `aria-describedby`, outbox table as standard table.
