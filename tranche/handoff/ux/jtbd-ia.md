# Tranche — Jobs-to-be-done & Information Architecture

Owner: UX. Consumers: Arch (derive API/resources), FE (routes, layout, global elements), Design (visual identity).
Conventions used across UX docs:
- `:cid` = company id (UUID or slug), `:sid` = stakeholder id, `:txid` = transaction id, `:scid` = scenario id, `:clsid` = share class id.
- Shares are integers (display with thousands separators, never decimals). Money/prices are decimal strings; display money with currency symbol + 2 dp (price per share: up to 6 dp, trailing zeros trimmed to min 4, e.g. `$1.2345`, `$0.000125`). Percentages: 2 dp in tables (`12.34%`), 4 dp inside Explain.
- "FD" = fully diluted; "OS" = outstanding.
- Dates: ISO `YYYY-MM-DD` in URLs/API; display `12 Nov 2026` (locale-aware short month).

---

## 1. Personas & jobs-to-be-done

### P1 Founder / CEO (occasional, high-stakes use; 1–4 sessions/month, spikes around fundraising)
| # | Job (When… I want to… so I can…) | Primary screen |
|---|---|---|
| J1 | When an investor asks "what's your cap table?", I want an accurate FD snapshot I can export, so I can respond in minutes without rebuilding a spreadsheet. | Cap table, CSV export |
| J2 | When negotiating a term sheet, I want to drag pre-money / raise / pool size and see my dilution instantly, so I can know my walk-away terms in the meeting. | Round modeler |
| J3 | When an acquirer floats a price, I want to see what each holder (especially common/employees) receives, so I can judge whether the deal is fair and what prefs cost us. | Exit waterfall |
| J4 | When someone questions a number, I want to see exactly how it was computed, so I can trust and defend it. | Explain panel (everywhere) |

### P2 Finance lead / Ops (frequent, data-entry heavy; weekly)
| # | Job | Primary screen |
|---|---|---|
| J5 | When a new hire signs, I want to record an option grant with vesting in < 30 s from the keyboard, so the ledger stays current. | Ledger drawer (⌘K → "Grant options", `n`) |
| J6 | When an employee leaves or exercises, I want to record cancel/exercise against the right grant with the system checking vested/available quantity, so I can't create an impossible state. | Ledger drawer, Stakeholder detail |
| J7 | When auditors or the board ask "what did the cap table look like on 31 Dec?", I want to view it as-of that date, so I can answer without archaeology. | Cap table timeline scrubber |
| J8 | When migrating from a spreadsheet or another tool, I want to import a CSV ledger with row-level validation, so I can onboard without retyping. | Ledger import |
| J9 | When reporting option pool health, I want granted / exercised / available pool numbers, so I can plan refreshes. | Overview, Cap table by class |

### P3 Startup counsel (precise, review-oriented; per-deal)
| # | Job | Primary screen |
|---|---|---|
| J10 | When drafting a financing, I want to model SAFE conversion and pool top-up (pre vs post-money) exactly as the docs define, so the closing cap table matches. | Round modeler + Explain |
| J11 | When reviewing preferred terms, I want to enter seniority, multiple, participation + cap, conversion ratio precisely and see their effect on the waterfall, so I can advise clients. | Share classes, Exit waterfall |
| J12 | When something is wrong, I want an append-only history with voids (not deletes) and who/when, so I can reconstruct the record. | Ledger |
| J13 | When a deal closes, I want to compare scenarios side by side, so I can show the client the delta between term sheets. | Scenario compare |

---

## 2. Information architecture

### 2.1 App shell
```
┌───────────────────────────────────────────────────────────────────────────┐
│ [Tranche◆] [Company switcher ▾ Northwind Robotics]   [⌘K Search…]  [◐] [👤▾] │  ← top bar (56px)
├──────────────┬────────────────────────────────────────────┬───────────────┤
│ Overview  g o│                                            │ Explain panel │
│ Cap table g c│          main content (route outlet)       │ (right drawer │
│ Ledger    g l│                                            │  400px, opt.) │
│ Stakeholders │                                            │               │
│           g s│                                            │               │
│ Share classes│                                            │               │
│           g k│                                            │               │
│ ── Model ──  │                                            │               │
│ Rounds    g r│                                            │               │
│ Exit      g e│                                            │               │
│ ──           │                                            │               │
│ Settings     │                                            │               │
├──────────────┴────────────────────────────────────────────┴───────────────┤
│ Modeling tool — not legal, tax or investment advice.   v0.1 · API docs ↗    │  ← footer (32px)
└───────────────────────────────────────────────────────────────────────────┘
```
- Sidebar: `<nav aria-label="Company">` with a `<ul>`; active item `aria-current="page"`. Collapses to icons < 1100px, becomes a top-bar hamburger (`aria-expanded`, `aria-controls="sidebar"`) < 768px.
- Landmarks: `<header role="banner">`, `<nav>`, `<main id="main" tabindex="-1">`, `<aside aria-label="Explain">` (only when open), `<footer role="contentinfo">`.
- First focusable element: "Skip to main content" link (visible on focus).
- On route change: move focus to the page `<h1>` (tabindex=-1) and announce via a polite live region `#route-announcer` ("Cap table, Northwind Robotics").

### 2.2 Routes

| Route | Screen | Flow | Auth |
|---|---|---|---|
| `/login` | Sign in | F1 | public |
| `/` | Redirect → last-used company `/c/:cid` or `/companies` if none/more than zero but no last-used | — | yes |
| `/companies` | Company list + "New company" | F2 | yes |
| `/companies/new` | Create company (modal over list) | F2 | yes |
| `/c/:cid` | Overview | F3 | yes |
| `/c/:cid/captable?view=stakeholder\|class&basis=fd\|os&asOf=YYYY-MM-DD` | Cap table | F4 | yes |
| `/c/:cid/ledger?type=&stakeholder=&class=&from=&to=&status=active\|voided\|all&q=` | Ledger | F5 | yes |
| `/c/:cid/ledger/new?type=issue_shares\|grant_options\|exercise\|transfer\|cancel\|issue_safe\|convert&stakeholder=:sid&source=:txid` | Ledger + Add drawer open | F6 | yes |
| `/c/:cid/ledger/:txid` | Ledger + Detail/Edit drawer open | F6 | yes |
| `/c/:cid/ledger/import` | CSV import wizard (full page) | F14 | yes |
| `/c/:cid/stakeholders?type=&q=` | Stakeholders list | F7 | yes |
| `/c/:cid/stakeholders/new` | Stakeholder create drawer over list | F7 | yes |
| `/c/:cid/stakeholders/:sid` | Stakeholder detail | F8 | yes |
| `/c/:cid/classes` | Share classes list | F9 | yes |
| `/c/:cid/classes/new` / `/c/:cid/classes/:clsid` | Class create/edit drawer | F9 | yes |
| `/c/:cid/rounds` | Scenario list | F10 | yes |
| `/c/:cid/rounds/:scid` | Round modeler editor | F10 | yes |
| `/c/:cid/rounds/compare?ids=:a,:b[,:c]` | Scenario compare | F11 | yes |
| `/c/:cid/exit?scenario=:scid\|current&value=DECIMAL` | Exit waterfall | F12 | yes |
| `/c/:cid/settings` | Company settings (name, currency, incorporation date, delete) | F2 | yes |
| `*` | 404 page ("We couldn't find that page." + link to Overview) | — | — |

Explain panel is not a route; its state is in the URL hash `#explain=<explainId>` so it survives reload and can be deep-linked (see F13).
All filter/view state lives in query params (shareable, back-button safe). Use `replaceState` for slider drags (debounced 300 ms), `pushState` for discrete toggles.

### 2.3 Global elements

**Company switcher** (top bar)
- Button `aria-haspopup="listbox"`, `aria-expanded`, label "Company: Northwind Robotics". Opens a listbox popover with a filter input (`role="combobox"`, `aria-controls`, `aria-activedescendant`), items `role="option"` showing name + "as of last tx date". Footer actions: "All companies" (`/companies`), "New company…".
- Shortcut: `g` then `w` opens it. Switching preserves the current section (e.g., `/c/A/ledger` → `/c/B/ledger`), drops entity-specific segments (`:sid`, `:txid`, `:scid`) and query params.
- Remember last company in `localStorage` (`tranche.lastCompany`), fallback safely.

**Command palette (⌘K / Ctrl+K)**
- `role="dialog" aria-modal="true" aria-label="Command palette"`; input is `role="combobox" aria-expanded="true" aria-controls="cmdk-list" aria-autocomplete="list"`; list `role="listbox"`; groups `role="group" aria-label="…"`; Up/Down move, Enter runs, Esc closes and restores focus to previously focused element. Fuzzy match on label + keywords. Shows the shortcut hint on the right of each row.
- Empty input shows "Recent" (last 5 commands) then "Actions".
- Commands:

| Group | Command | Keywords | Action |
|---|---|---|---|
| Navigate | Go to Overview / Cap table / Ledger / Stakeholders / Share classes / Rounds / Exit waterfall / Settings | nav | route |
| Navigate | Switch company… | org | opens nested list of companies |
| Navigate | Find stakeholder… | person, employee, investor | nested: type-ahead over stakeholders → detail |
| Navigate | Open scenario… | round, model | nested list of scenarios |
| Ledger | Issue shares | stock, common | `/ledger/new?type=issue_shares` |
| Ledger | Grant options | iso, nso, equity | `type=grant_options` |
| Ledger | Exercise options | | `type=exercise` |
| Ledger | Transfer shares | secondary | `type=transfer` |
| Ledger | Cancel / forfeit | terminate, repurchase | `type=cancel` |
| Ledger | Issue SAFE | convertible, note | `type=issue_safe` |
| Ledger | Convert SAFE | | `type=convert` |
| Ledger | Import ledger CSV | upload | `/ledger/import` |
| Ledger | Export ledger CSV | download | triggers download |
| Data | Export cap table CSV (current view) | | download |
| Data | New stakeholder | add person | `/stakeholders/new` |
| Data | New share class | preferred, series | `/classes/new` |
| Model | New round scenario | pro forma, raise | creates scenario, routes to editor |
| Model | Compare scenarios… | diff | multi-select then compare |
| Model | Model exit at… | sale, acquisition | prompts for value inline then `/exit?value=` |
| View | Toggle fully diluted / outstanding | basis | (Cap table/Overview only) |
| View | Set as-of date… | timeline, history | inline date input |
| View | Toggle theme (Light / Dark / System) | dark mode | cycles |
| View | Show keyboard shortcuts | help | opens shortcut sheet |
| Account | Sign out | logout | POST logout |

Context-sensitive commands appear only where valid (e.g., "Void this transaction" when a tx drawer is open, "Duplicate scenario" in the modeler) in a top group "This page".

**Theme toggle** (top bar, `◐`)
- Button cycles System → Light → Dark; `aria-label="Theme: System. Switch to Light"`. Persist in `localStorage` `tranche.theme`; applies `data-theme` on `<html>`; System follows `prefers-color-scheme`. No flash: inline script in `index.html` sets attribute before paint.

**User menu**: "Signed in as admin", "API docs" (opens `/api/docs`), "Keyboard shortcuts (?)", "Sign out".

**Toasts**: bottom-right stack, `role="status" aria-live="polite"` (success/info) and `role="alert"` (errors). Auto-dismiss 5 s (success) / sticky (error), pause on hover/focus, include "Undo" where noted (void within 10 s), close button `aria-label="Dismiss notification"`. Max 3.

**Global loading**: route-level skeletons (never full-page spinners); thin top progress bar for navigations > 150 ms.

**Global error**: Network/5xx on initial load of a screen → inline error card in the content area: title "Couldn't load {screen}", body with the server's error message (if any) + request id, buttons "Retry" (primary) and "Go to Overview". 401 anywhere → redirect to `/login?next=<current path>` with toast "Your session expired. Sign in again to continue."

### 2.4 Keyboard shortcut map
Shortcut sheet: `?` opens a modal dialog (`aria-labelledby` heading "Keyboard shortcuts"). Shortcuts are disabled while focus is in a text input/textarea/contenteditable, except `⌘K`, `Esc`, `⌘Enter`, `⌘S`.

| Keys | Action | Scope |
|---|---|---|
| `⌘K` / `Ctrl+K` | Command palette | global |
| `?` | Shortcut sheet | global |
| `g o` `g c` `g l` `g s` `g k` `g r` `g e` | Go to Overview / Cap table / Ledger / Stakeholders / Classes(k) / Rounds / Exit | global (sequence, 1 s window) |
| `g w` | Company switcher | global |
| `n` | New (context: ledger → add transaction type picker; stakeholders → new stakeholder; classes → new class; rounds → new scenario) | list pages |
| `/` | Focus page search/filter input | list pages |
| `j` / `k` | Next / previous row (roving focus) | tables |
| `Enter` / `o` | Open focused row | tables |
| `x` | Toggle row selection | tables with selection (scenarios list, ledger) |
| `e` | Explain focused number / Explain focused row's primary number | anywhere a number is focusable |
| `Esc` | Close top-most overlay (palette > dialog > drawer > Explain panel) | global |
| `⌘Enter` | Submit drawer/form | drawers |
| `⌘S` | Save scenario | round modeler |
| `[` / `]` | As-of scrubber: previous / next transaction date | cap table, overview |
| `f` | Toggle FD/OS basis | cap table, overview |
| `v` | Toggle view by stakeholder / by class | cap table |
| `←/→` (on slider) | step; `Shift+←/→` 10× step; `PageUp/PageDown` 10×; `Home/End` min/max | sliders |
| `t` | Cycle theme | global |

### 2.5 Screen → data needs (for Arch)
Server is source of truth; client runs the same engine (WASM or TS port — Arch decides) for live modeling. "Computed" values must carry an `explainId` or be reproducible from an explain endpoint keyed by (computation, inputs).

| Screen | Data needed | Computed (needs Explain) |
|---|---|---|
| Sign in | — ; POST credentials → session | — |
| Companies | list {id, name, currency, stakeholderCount, lastTxDate, fdShares} | — |
| Overview | company; cap table summary as-of today (FD & OS totals, per-class totals, top 8 holders + "Others"); pool {authorized, granted, exercised, cancelled-returned, available}; latest price per share (last priced issuance); outstanding SAFEs {count, total principal}; recent 5 transactions; key dates (last tx, incorporation) | FD shares, OS shares, holder FD%, pool available, last PPS |
| Cap table | as-of date; basis; rows by stakeholder {stakeholder, per-class holdings columns: common, each preferred, options outstanding (vested/unvested), SAFEs (as-converted estimate shown separately, excluded from FD by default)}; rows by class {class, authorized, issued, outstanding, FD, %}; totals; list of transaction dates (for scrubber ticks) | every cell %, totals, as-converted SAFE estimate |
| Ledger | paginated tx list (cursor) {id, seq, date, type, stakeholder(s), class, quantity, price/amount, status active/voided, createdAt, createdBy, voidReason, voidedAt}; filters; option lists for drawer selects (stakeholders, classes, open grants with vested/unvested/exercisable, holdings per stakeholder per class, outstanding SAFEs, pool availability) ; server-side validation errors keyed by field | holdings available, vested-as-of-date |
| Stakeholders list | {id, name, type (founder/employee/advisor/investor/entity), email?, FD shares, FD%, OS shares} | FD% |
| Stakeholder detail | stakeholder; holdings per class (certificates/lots); grants {id, grantDate, qty, strike, vestingStart, schedule (months total, cliff months, frequency), exercised, cancelled, vested-as-of, unvested}; SAFEs; vesting time series (monthly points: vested cumulative per grant); tx history for this stakeholder | vested to date, FD%, value at last PPS |
| Share classes | {id, name, kind common/preferred, authorized, issued, originalIssuePrice, seniority (int, 1 = most senior), liquidationMultiple (decimal), participation (none/full/capped), participationCap (multiple, decimal), conversionRatio (decimal), isPool (for option pool flag on common plan), usedBy tx count} | — |
| Rounds list | scenarios {id, name, updatedAt, preMoney, raise, postMoney, pps, pool mode, status draft/saved, basedOnAsOf} | post-money, pps |
| Round modeler | scenario inputs; current cap table (FD, as-of scenario's base date); outstanding SAFEs with terms; result {pps, newShares per investor, pool top-up shares, SAFE conversion shares + price each, before/after per stakeholder (shares, FD%, Δ pp), post-money FD total} | all outputs |
| Compare | 2–3 scenario results | deltas |
| Exit waterfall | base (current cap table or a scenario's post-money cap table); class terms; exit value; result per holder & per class {payout, % of proceeds, per-share, converted?}; breakpoints [{exitValue, label, class}]; series for chart (payout per holder or class over a value range, sampled at breakpoints + N points) | every payout, breakpoints, conversion decisions |
| Explain | GET explain {title, result, steps[{label, formula (text), inputs[{name, value, sourceRef?}], value}], sources[{kind: tx/class/scenario, id, label}]} | — |
| CSV import | POST file → dry-run {rows[{line, parsed, errors[{column, message}]}], summary}; POST commit (idempotency key) | — |

### 2.6 Domain vocabulary (UI labels — use consistently)
Stakeholder · Share class · Common · Preferred · Option pool · Grant · Vesting · Cliff · Strike price · Exercise · Transfer · Cancel · SAFE · Valuation cap (post-money) · Discount · Convert · Pre-money · Post-money · New money / Raise · Price per share (PPS) · Fully diluted (FD) · Outstanding · Liquidation preference · Multiple · Seniority · Participation (Non-participating / Participating / Participating with cap) · Conversion ratio · Exit value · Breakpoint · Payout · Scenario · As of · Void.
Never "delete" a transaction — always "Void".
