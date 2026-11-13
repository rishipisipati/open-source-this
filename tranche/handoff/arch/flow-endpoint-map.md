# Flow ↔ endpoint map (freeze gate)

Source flows: `handoff/ux/flows.md` (F0–F14) and `jtbd-ia.md` §2.3 (global elements). Contract: `openapi.yaml` (40 operations, all paths under `/api`).
**Gate rule:** every flow maps to at least one endpoint, and every endpoint maps to at least one flow. Both tables below are complete, so the freeze passes.

"client" means the step is done in the browser with data already loaded, so no endpoint is needed (by design, ADR D6).

## A. Flow → endpoints

| Flow | Step / state | Endpoint(s) (operationId) |
|---|---|---|
| **F0.1** inline validation | debounced 250 ms cross-field check | `validateTransaction` |
| **F0.5** states | error card shows `requestId` | every Problem response + `X-Request-Id` |
| **F0.6 / F13** Num → Explain | live round/exit numbers | client engine trace |
| | server numbers, `#explain=` deep link, reload | `getExplanation` |
| **IA §2.3** shell | session check on load; 401 → `/login?next=` | `getCurrentUser` |
| | company switcher | `listCompanies` |
| | ⌘K "Find stakeholder…", "Open scenario…" | `listStakeholders`, `listScenarios` |
| | ⌘K ledger, data and model commands | same endpoints as the flows they open |
| | Sign out (user menu / palette) | `logout` |
| **F1** Sign in | not-configured notice before the form | `getAuthStatus` |
| | submit; 401, 429 and 503 states | `login` |
| | redirect to `next` | `getCurrentUser` |
| **F2** Companies | list cards (FD shares, stakeholders, last tx date) | `listCompanies` |
| | empty state "Load demo companies" (admin) | `loadDemoData` |
| | create modal (Common + pool) | `createCompany` |
| | settings form, currency lock | `getCompany`, `updateCompany` |
| | danger zone delete (admin) | `deleteCompany` |
| **F3** Overview | KPIs, donut, top holders, pool tile, last PPS | `getCapTable` |
| | outstanding convertibles card | `listSafes` (`status=outstanding`) |
| | "Model conversion in a round →" | `createScenario` |
| | recent activity | `listTransactions` (`limit=5`) |
| **F4** Cap table | view / basis toggles, as-of scrubber ticks | `getCapTable` (`asOf`; `timeline`; `If-None-Match`) |
| | class columns ordered by seniority | `listShareClasses` |
| | Export CSV of the current view | client (from `getCapTable`) |
| **F5** Ledger list | rows, filters, chips, "Load more" | `listTransactions` (cursor) |
| | filter options; names in rows (joined by id) | `listStakeholders`, `listShareClasses` |
| | Export CSV (all / filtered, include voided) | `exportTransactionsCsv` |
| **F6** Drawer, add (all 8 types) | option lists | `listStakeholders`, `listShareClasses`, `listGrants` (`status=outstanding`), `listSafes` (`status=outstanding`), `getCapTable` (holdings, pool availability) |
| | live limits, impact preview, vesting preview, conversion price | `validateTransaction` |
| | inline "+ New stakeholder" | `createStakeholder` |
| | prerequisite "Create option pool" | `createShareClass` |
| | submit; 409 invariant, 412 stale ledger, 422 fields | `createTransaction` |
| **F6** duplicate (`source=:txid`) | prefill | `getTransaction` |
| **F6.8** view existing | detail, history, dependents | `getTransaction` |
| **F6.9** edit = correction | dependents block, submit | `getTransaction`, `validateTransaction` (`replacesTransactionId`), `correctTransaction` |
| **F6.10** void | confirm with reason | `voidTransaction` |
| | Undo within 10 s ("Restored as #N") | `createTransaction` (re-post the original `input`) |
| **F7** Stakeholders | list, search, type filter | `listStakeholders` |
| | share columns and FD % (joined by id) | `getCapTable` |
| | create / edit drawer | `createStakeholder`, `updateStakeholder` |
| | delete (only when there is no history) | `deleteStakeholder` |
| **F8** Stakeholder detail | header, holdings with lots, illustrative value | `getStakeholder` |
| | FD shares, FD %, vested / unvested tiles | `getCapTable` |
| | grant cards and vesting chart | `listGrants` (`stakeholderId`, `include=schedule`) |
| | SAFEs section | `listSafes` (`stakeholderId`) |
| | activity, "View in ledger" | `listTransactions` (`stakeholderId`) |
| | Exercise / Cancel / Grant / Issue actions | F6 endpoints |
| **F9** Share classes | list, preference stack | `listShareClasses` |
| | create / edit drawer | `createShareClass`, `updateShareClass` |
| | delete when unused | `deleteShareClass` |
| **F10** Round modeler | scenario list | `listScenarios` |
| | new / duplicate | `createScenario` |
| | delete | `deleteScenario` |
| | open editor | `getScenario` |
| | client-engine base (as of `baseAsOf`) | `getCapTable`, `listShareClasses`, `listGrants`, `listSafes` |
| | Save (⌘S), Refresh base, change base date; 412 / 422 | `saveScenario` |
| | "Model exit with this →" | F12 with `scenarioId` |
| **F11** Compare | 2–3 columns | `getScenario` × n |
| | optional "Current cap table" column | `getCapTable` |
| | Export comparison CSV | client |
| **F12** Exit waterfall | base select | `listScenarios` |
| | client-engine base, current | `getCapTable`, `listShareClasses`, `listGrants`, `listSafes` |
| | client-engine base, scenario | `getScenario` (`result`) |
| | authoritative result + breakpoints when the slider settles | `getWaterfall` |
| | deleted scenario base | `getWaterfall` / `getScenario` → 404 → fall back to current |
| **F13** Explain panel | see F0.6 | `getExplanation` |
| **F14.1** Export | ledger CSV | `exportTransactionsCsv` |
| | cap table CSV | client (F4) |
| **F14.2** Import wizard | 1 Upload | `uploadImport` |
| | Download template CSV | static web asset (canonical header row) |
| | 2 Map columns, 3 Validate (dry run, errors table) | `validateImport` |
| | Download errors CSV | client (original file + `issues`) |
| | 4 Confirm & import; 412 → "Re-validate" | `commitImport` |
| | success: ledger filtered to the batch | `listTransactions` (`importId`) |
| | Undo import | `undoImport` |

## B. Endpoint → flows

| # | operationId | Method + path (under `/api`) | Flows |
|---|---|---|---|
| 1 | getAuthStatus | GET /auth/status | F1 |
| 2 | login | POST /auth/login | F1 |
| 3 | logout | POST /auth/logout | IA §2.3 user menu / palette, F1 |
| 4 | getCurrentUser | GET /auth/me | IA §2.3 shell, F1 redirect |
| 5 | listCompanies | GET /companies | F2, company switcher |
| 6 | createCompany | POST /companies | F2 |
| 7 | loadDemoData | POST /demo-data | F2 empty state |
| 8 | getCompany | GET /companies/{companyId} | F2 settings, shell header |
| 9 | updateCompany | PATCH /companies/{companyId} | F2 settings |
| 10 | deleteCompany | DELETE /companies/{companyId} | F2 danger zone |
| 11 | getCapTable | GET /companies/{companyId}/cap-table | F3, F4, F6, F7, F8, F10, F11, F12 |
| 12 | listTransactions | GET …/transactions | F3, F5, F8, F14.2 |
| 13 | createTransaction | POST …/transactions | F6, F6.10 undo |
| 14 | validateTransaction | POST …/transactions/validate | F0.1, F6, F6.9 |
| 15 | exportTransactionsCsv | GET …/transactions.csv | F5, F14.1 |
| 16 | getTransaction | GET …/transactions/{transactionId} | F6 duplicate, F6.8, F6.9 |
| 17 | correctTransaction | POST …/transactions/{transactionId}/correction | F6.9 |
| 18 | voidTransaction | POST …/transactions/{transactionId}/void | F6.10 |
| 19 | listGrants | GET …/grants | F6.3, F6.5, F8, F10, F12 |
| 20 | listSafes | GET …/safes | F3, F6.7, F8, F10, F12 |
| 21 | listStakeholders | GET …/stakeholders | F5, F6, F7, ⌘K |
| 22 | createStakeholder | POST …/stakeholders | F6 inline, F7 |
| 23 | getStakeholder | GET …/stakeholders/{stakeholderId} | F8 |
| 24 | updateStakeholder | PATCH …/stakeholders/{stakeholderId} | F7 edit, F8 "Edit details" |
| 25 | deleteStakeholder | DELETE …/stakeholders/{stakeholderId} | F7 |
| 26 | listShareClasses | GET …/share-classes | F4, F5, F6, F9, F10, F12 |
| 27 | createShareClass | POST …/share-classes | F9, F6 prerequisite |
| 28 | updateShareClass | PATCH …/share-classes/{shareClassId} | F9 |
| 29 | deleteShareClass | DELETE …/share-classes/{shareClassId} | F9 |
| 30 | listScenarios | GET …/scenarios | F10.1, F12 base select, ⌘K |
| 31 | createScenario | POST …/scenarios | F10.1, F3 SAFE card, ⌘K |
| 32 | getScenario | GET …/scenarios/{scenarioId} | F10.2, F11, F12 |
| 33 | saveScenario | PUT …/scenarios/{scenarioId} | F10.2 |
| 34 | deleteScenario | DELETE …/scenarios/{scenarioId} | F10.1 |
| 35 | getWaterfall | GET …/waterfall | F12 |
| 36 | getExplanation | GET …/explain | F13, F0.6 |
| 37 | uploadImport | POST …/imports | F14.2 step 1 |
| 38 | validateImport | POST …/imports/{importId}/validate | F14.2 steps 2–3 |
| 39 | commitImport | POST …/imports/{importId}/commit | F14.2 step 4 |
| 40 | undoImport | POST …/imports/{importId}/undo | F14.2 success banner |

## C. Notes for FE and UX (contract deltas against the UX text)

- **F1 copy:** the UX field is "Username", and the API uses `username`. The setup notice names `TRANCHE_ADMIN_PASSWORD_HASH` (and `TRANCHE_ADMIN_USERNAME`).
- **F6 concurrent-change state:** UX copy says "Server 409" for a concurrent change. The API returns **412 `ledger_conflict`** with `newTransactions[]` (use its `seq` in the copy). A **409** is either `ledger_invariant` (a backdated write breaks a later row; `errors[].seq` names it) or `void_has_dependents`.
- **F6 type picker:** add **"Increase option pool"** (`authorize_pool`) as the 8th type (accelerator `8`), with the fields pool, quantity, date, note and document ref. It is also a palette command under Ledger. (This was a lead decision; UX should confirm the copy.)
- **F6.7 override warning:** the "differs by > 0.5%" warning arrives as a `validateTransaction` error with `severity: warning`, code `conversion_override_deviation`.
- **F7 / F8 positions** come from the cap table rows, joined by `stakeholderId`. The stakeholder endpoints carry identity fields only.
- **Explain ids** follow the grammar in `getExplanation`. For numbers the client engine computes, the trace is local and never calls the server.
