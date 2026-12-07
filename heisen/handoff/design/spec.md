# Heisen UI spec

Reference render: `mockup.html`, `mockup-light.png`, `mockup-dark.png`. Values: `web/src/tokens.css` (Tailwind 4 `@theme`).

## 1. Brand
- **Name** Heisen (Heisenbug: the bug that changes when you look). Voice: precise, dry, evidence-first. Short sentences, real numbers, no exclamation marks, no "oops". Say what happened and what to do.
- **Mark**: 22px rounded square, 3x3 grid of dots; the center cell is split diagonally into fail (upper right) and pass (lower left). It is one matrix cell: the product in one glyph. Source SVG is in `mockup.html` (`.brand`). Wordmark: "Heisen", Geist 600, -0.01em.
- **Look**: cool ink neutrals, one indigo accent, status colors carry all the meaning. 13px body, mono tabular numerals for every number, 1px borders instead of shadows (shadows only on overlays).
- **Fonts**: `@fontsource-variable/geist`, `@fontsource-variable/geist-mono`.
- **Theme**: class strategy. `<html class="dark">` / `class="light"`; no class follows `prefers-color-scheme`. Toggle (system/light/dark) in the sidebar footer menu, stored in `localStorage("heisen-theme")`; inline script in `index.html` applies it before paint. Dark is first-class: every status color has a dark-tuned value.

## 2. Status language (never color alone)
| Status | Color token | Glyph/pattern | Meaning |
|---|---|---|---|
| pass | `pass` (teal) | filled square, 28% opacity in matrix | passed |
| fail | `fail` (vermilion) | solid square | failed, no pass on same commit |
| flaky | `flaky` (amber) | badge dot `◐` | passed and failed on same SHA |
| retry-passed | fail/pass | diagonal split cell | failed then passed on retry (the evidence) |
| broken | `broken` (magenta) | `✕` in badge, solid purple cell | red since commit X |
| quarantined | `quarantined` (blue) | diagonal hatch | may fail without blocking |
| skipped | `skipped` (grey) | hollow, 35% | skipped |
Badge = 18px pill, `*-soft` background, status-color text, glyph + label (`◐ flaky`). Hue and lightness differ pairwise (Okabe-Ito derived), so they stay apart in deuteranopia/protanopia; pattern covers the rest. Contrast: text on `*-soft` >= 4.5:1 in both themes.

## 3. Components
- **Button** 30px high (44px under 640px), radius 6, 13px/500. Primary (accent fill, one per view), secondary (surface + strong border), ghost, danger (fail text, confirm step). Loading: spinner replaces label, width fixed. Disabled: 45% opacity, `aria-disabled`. Focus: 2px `focus` outline, 2px offset.
- **Input / select / slider** 32px high (44px phone), radius 6, border `border-strong`, focus ring accent. Label above, 12px muted; helper below; error text in `fail` with `aria-describedby`. Slider: 4px track, 14px thumb (24px hit area), value shown in mono at label right; arrows step 1, Shift+arrows step 5; `aria-valuetext` spells out unit ("12 percent").
- **Table** 36px rows (44px phone), sticky header 11px caps muted, hairline row borders, hover `surface-2`, selected row `accent-soft` with 2px left accent bar. Numerics right-aligned mono. Sort via header buttons (`aria-sort`). Roving focus: `role="grid"` on tables that are keyboard-first (Tests), plain `<table>` elsewhere. Under 640px tables become stacked rows: name on line 1, badges + 2 key numbers on line 2.
- **Drawer** (run detail, quarantine form): right-anchored 480px desktop, full-height bottom sheet 92vh on phone with drag handle. `role="dialog" aria-modal`, focus trapped, Esc closes, returns focus to the trigger, scrim 40%. **Modal** only for confirms (max 420px): title states the consequence ("Release 3 tests from quarantine?").
- **Nav**: desktop >= 1024px sidebar 208px (brand, project switcher, 4 items with `g`+key hints, user + theme at bottom). 640-1023px: 56px icon rail. Under 640px: bottom bar with 4 items (Overview, Tests, Runs, Quarantine), 56px + safe-area; user/theme live in a header avatar menu. Current item `aria-current="page"`.
- **Toast** bottom-right (above bottom bar on phone), 360px max, `role="status"` (errors `role="alert"`), auto-dismiss 5s except errors, optional Undo (release/extend). Copy: past tense, specific: "Quarantined checkout › applies coupon… until 20 Dec."
- **History strip**: row of 12x16px cells (newest right), same encoding as the matrix, 2px gap, up to 60 cells; tooltip = SHA, branch, attempt results, time; click opens run drawer. Wrapped in `role="img"` with `aria-label="Last 60 runs: 41 pass, 5 retry-passed, 3 fail, ..."`.
- **Evidence-pair card**: two halves side by side ("pass" / "fail", status-tinted header) sharing one SHA header: `9d03e7b · main · 2 attempts`. Each half: run id, attempt number, time, duration, link "Open run". Footer: "Same commit, different result." Stacks vertically on phone. This is the proof; it is always visible above failure groups.
- **Wilson CI**: `14% ±6` text plus a 60x6px range bar (point + interval). Tooltip: "Flip rate 14%, 95% Wilson interval 8-22%, 7 flips in 51 runs".
- **KPI tile**: 11px caps label with status dot, 30px mono value, one-line delta, 64x22 sparkline with emphasized endpoint. 4-up desktop, 2x2 phone.
- **FLAKE MATRIX** (SVG on desktop, canvas fallback above 300 rows visible): rows = tests worst first (sort: broken, then flip rate desc, tie by evidence pairs); left 268px label (suite in mono, name ellipsized, full on hover); columns = last 40 runs oldest left, 15px tall cells 2px gap, scaled to width; right column flip rate. Header axis labels: "40 runs ago", first broken SHA, "latest · <sha>". Legend above. Cell tooltip: test, run SHA, branch, attempts ("fail, fail, pass"). Click a row opens Test detail; click a cell opens the run drawer. Rows that the simulator would change get a 2px left marker: blue (+ in) or grey (- out), animating 120ms; broken-classified failures hidden by the draft policy get a magenta outline (risk). Keyboard: matrix is one tab stop; arrows move cell focus, Enter opens, `r` jumps to the row's test detail. `role="grid"` with row labels; each cell `aria-label="checkout › applies coupon…, run 9d03e7b, fail then pass on retry"`. Phone: show last 20 runs, label above the row (2-line rows, 40px), horizontal scroll disabled, flip rate right-aligned on label line.
- **POLICY SIMULATOR** panel (348px, right of the matrix; under the matrix on phone with a sticky bottom summary "21 would quarantine · 2 risks"): header pill "draft, not enforced". Controls: Min flip rate (1-50%, step 1), Min evidence pairs (1-10), Window (7/14/30/90d segmented). Impact tiles: Quarantined (+delta vs current), Re-runs saved, CI min saved, **Risk: hidden fails** (magenta, always present, 0 shows "0, nothing hidden"). Below: "Would change" list (+ in / ! risk / - out, name, flip rate) scrollable; click highlights the matrix row. Footer: Apply policy (primary, opens confirm modal listing counts + expiry field default 14 days), Reset. Live behavior: debounce 150ms, abort stale request, keep last numbers visible at 60% opacity with a 2px indeterminate bar on the panel top while pending; on error keep last result and show inline "Preview failed. Showing the previous result. Retry". `aria-live="polite"` region summarizes: "21 tests would be quarantined, 2 risks." Slider values also in the URL query (`?flip=12&pairs=3&win=30`) so a policy is linkable.

## 4. Global keyboard
`g o / g t / g r / g q` go to screens; `?` shortcut sheet; `/` focus search/filter; `j`/`k` next/prev row; `Enter` open; `Esc` close/blur; `x` toggle select; `q` quarantine selected/focused test; `t` toggle theme. Shortcuts are off while typing in inputs. Skip link "Skip to content" first in tab order. Landmarks: `nav`, `main`, `aside` for simulator (`aria-label="Policy simulator"`).

## 5. Screens
State copy applies to the main region of each screen; error always has "Retry" and the request id in mono.

### 5.1 Overview
Purpose: see what is flaky now, and what a policy would do about it.
- Desktop: header (title, meta line, window 7/14/30/90d segment), KPI row (Flaky tests, Broken tests, Re-runs caused, CI minutes lost), then grid `1fr 348px`: Flake matrix | Policy simulator.
- 390px: header, KPIs 2x2, matrix (20 runs), simulator below it, bottom bar nav.
- Empty (no runs): title "Nothing to analyze yet", body "Heisen needs a few CI runs to find flaky tests. Upload JUnit XML from CI and this page fills in.", button "Set up ingest" (to Runs).
- Loading: KPI skeletons (value bars), matrix 12 skeleton rows with shimmer (static under reduced motion), simulator controls enabled but tiles "–".
- Error: "Couldn't load the overview." + "The API didn't answer. Check that the Heisen server is running, then retry." [Retry].
- Success: as mockup. "All healthy" variant (0 flaky): matrix hidden, "No flaky tests in the last 30 days. 312 runs, 0 pass-and-fail pairs on the same commit."
- Keys: `[` `]` change window, arrows inside matrix/simulator as above.

### 5.2 Tests
Purpose: find any test, triage by status, owner, flip rate.
- Desktop: toolbar (search `/`, filters Status, Suite, Owner as multi-select chips, count "37 of 452"), table: Test (suite mono prefix + name), Status badge, Flip rate ±CI, Evidence pairs, Last flip (relative, SHA on hover), Owner (avatar+name), Quarantine badge (`blue hatch · until 20 Dec`). Default sort: flaky first. Pagination: infinite scroll, 100 rows.
- 390px: filter button opens a bottom sheet; rows stacked (name; badge, flip rate, owner initials).
- Empty (no tests): as Overview empty. Empty (filters): "No tests match these filters." [Clear filters].
- Loading: 12 skeleton rows. Error: "Couldn't load tests." + retry.
- Keys: `j`/`k`, `Enter` open detail, `/` search, `q` quarantine, `o` filter owner, `s` filter status. Grid roving tabindex; `aria-rowcount`.

### 5.3 Test detail
Purpose: decide whether to quarantine, based on proof.
- Desktop: breadcrumb (Tests › suite), title = test name (wraps), status badge, quarantine badge. Row 1: stat tiles (Flip rate ±CI, Evidence pairs, First seen, Avg duration, Re-runs caused). Row 2 (two columns): left = History strip (last 60 runs), Evidence pairs (list of cards, 5 then "Show all 12"), Failure groups (table: normalized message in mono with `<num>`, `<hex>`, `<path>` placeholders, count, last seen; expand shows 20 stack lines); right (320px) = Owner select (with "unassigned"), Quarantine panel.
- Broken variant: replaces evidence block with a banner "Broken, not flaky. Red since a41f9c2 (11 Nov, 14:02), 31 consecutive failures. No pass on any commit since." and link to the commit's run.
- Quarantine panel: if none, button "Quarantine…" opens drawer: Owner (required), Reason (required, 140 chars), Expires (date, default today+14d, max 90d; presets 7d/14d/30d). If active: shows owner, reason, expiry countdown, [Extend…] [Release]. Release is a modal confirm: "Release from quarantine? This test will block merges again."
- 390px: single column; quarantine panel becomes sticky bottom action bar ("Quarantine…"); evidence cards stack.
- Empty (no evidence yet): "No proof of flakiness yet. This test hasn't passed and failed on the same commit, so Heisen doesn't call it flaky." Loading: skeleton blocks. Error: "Couldn't load this test." Success toast: "Quarantined <name> until 20 Dec. Owner: maya." / "Released <name>."
- Keys: `q` quarantine/extend, `e` extend, `Backspace` back to list, `[` `]` previous/next test in list.

### 5.4 Runs
Purpose: verify ingest works and inspect a CI run.
- Desktop: table: SHA (mono 7), Branch, Status badge (pass / fail / pass-on-retry), Tests, Failures, Retries, Duration, Started (relative). Row opens the run drawer: header (SHA, branch, run id, attempts), counters, failed tests list (grouped by attempt, retry-passed first), links to Test detail.
- 390px: stacked rows (SHA + branch; badge, failures, duration).
- **Empty state teaches ingest**: title "No runs yet. Send your first JUnit report." Step 1: "Create a token" panel showing the project ingest token once (`hsn_…`, copy button; "Shown once. Store it as a CI secret.") Step 2 tabs: **curl** and **GitHub Actions**:
```
curl -X POST "$HEISEN_URL/api/v1/projects/acme-monorepo/runs" \
  -H "Authorization: Bearer $HEISEN_TOKEN" \
  -H "X-Heisen-Sha: $GITHUB_SHA" -H "X-Heisen-Branch: $GITHUB_REF_NAME" \
  -H "X-Heisen-Run-Id: $GITHUB_RUN_ID" -H "X-Heisen-Attempt: $GITHUB_RUN_ATTEMPT" \
  -H "Content-Type: application/xml" --data-binary @junit.xml
```
```
- name: Upload test results to Heisen
  if: always()
  run: >
    curl -fsS -X POST "${{ vars.HEISEN_URL }}/api/v1/projects/acme-monorepo/runs"
    -H "Authorization: Bearer ${{ secrets.HEISEN_TOKEN }}"
    -H "X-Heisen-Sha: ${{ github.sha }}" -H "X-Heisen-Branch: ${{ github.ref_name }}"
    -H "X-Heisen-Run-Id: ${{ github.run_id }}" -H "X-Heisen-Attempt: ${{ github.run_attempt }}"
    --data-binary @junit.xml
```
  Step 3: "Waiting for the first run…" with a live pulse dot (polls every 5s); when it arrives: toast "First run received: 9d03e7b, 1,204 tests." (Exact header names are fixed by the API; the Frontend lead mirrors them.) Hint: "Max body 10 MB. JUnit, Jest, pytest, Playwright, cargo2junit."
- Loading: 10 skeleton rows. Error: "Couldn't load runs." + retry. Drawer error: "Couldn't load this run."
- Keys: `j`/`k`, `Enter` open drawer, `Esc` close, `c` copy SHA. 

### 5.5 Quarantine
Purpose: keep quarantines honest; nothing lives forever.
- Desktop: tabs with counts: **Active** (n), **Expiring ≤ 3 days** (n, amber), **Expired** (n, red). Table: Test, Owner, Reason (ellipsized), Created by (`manual` / `policy` chip), Created, Expires (relative + date; "tomorrow" in amber, "3 days ago" in red), actions Extend / Release (row-level, also `e` / `r`). Multi-select with bulk Extend/Release. Header action: "Apply policy…" (primary), opens the simulator settings in a drawer with the same impact tiles, confirm button "Quarantine 21 tests for 14 days".
- Expired tab banner: "These tests are back on the critical path. Extend with a reason or fix them." (expired quarantines are not hidden).
- 390px: stacked cards with Extend/Release buttons full width; tabs scroll horizontally as a segmented control.
- Empty: "No quarantines." / "Nothing is hiding failures. Quarantine a flaky test from its page, or simulate a policy on Overview." [Open Overview]. Per-tab empty: "Nothing expiring in the next 3 days." / "No expired quarantines."
- Loading: skeleton rows. Error: "Couldn't load quarantines." + retry. Toasts: "Extended until 3 Jan." (Undo), "Released 1 test.", "Applied policy: 21 quarantined, expires 20 Dec."
- A11y: tabs `role="tablist"`, arrow-key navigation; expiry text always has absolute date in `<time datetime>`.

### 5.6 Sign-in
Purpose: get in. Centered 360px card on `bg`, mark + "Heisen" above, tagline "Flaky tests, with proof." Fields: Email, Password (show/hide button), button "Sign in". Footer line (mono, muted): "Self-hosted. Test names and failure messages never leave your network."
- 390px: same card, full width with 16px gutter, inputs 44px, no card border.
- Loading: button "Signing in…" disabled, inputs read-only. Error (401): "Email or password is wrong." under the form, `role="alert"`, focus returns to Email. Error (network): "Can't reach the Heisen server. Check your connection and retry." Rate limited: "Too many attempts. Try again in 60 seconds."
- Success: redirect to last visited screen or Overview. Empty: n/a. Session expired mid-use: redirect with banner "Your session expired. Sign in again."
- Keys: Enter submits; autofocus Email; `autocomplete="username"` / `current-password`.

## 6. Layout rules
Page padding 22px desktop, 16px phone (plus safe-area insets). Content max-width none (dense tools use width). Spacing on 4px grid; gaps 10-14px between cards. Radius: 3 (chips) / 5-7 (controls) / 8-10 (cards, drawers). Breakpoints: 640 (sheet/stack), 1024 (sidebar). No horizontal page scroll at 390px; matrix and wide code blocks scroll inside their own containers. Motion: 120ms ease-out for state changes, none under `prefers-reduced-motion`.
