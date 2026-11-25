# Winnow UI spec

Tokens: `web/src/tokens.css` (utilities `bg-surface`, `text-ink-2`, `border-line`, `bg-ok-soft`...). Never hardcode
colours. Reference render: `mockup-light.png`, `mockup-dark.png` (source `mockup.html`, Review screen, 1440x900).
Contrast results: section 8 (script `contrast.mjs`, run `node handoff/design/contrast.mjs`).

## 1. Brand
- **Name**: to winnow is to toss threshed grain in the wind so the chaff blows away and the grain falls back.
  That is review: keep what matters, let the rest go, and be able to say why each piece landed where it did.
- **Voice**: calm, exact, plain, a careful paralegal's voice. Say what happened, to how many documents, with
  numbers. Sentence case. Verbs on buttons ("Code 12 documents", "Run elusion test", not "Submit"). No
  exclamation marks, no "oops", no hype. Suggestions are phrased as suggestions: "Possibly privileged: counsel
  address matched", never "Privileged". Footer of Matter and Privilege: "Winnow suggests. Reviewing lawyers decide."
- **Look**: archival paper. Warm, slightly yellowed neutrals (light) and warm charcoal (dark), hairline rules,
  flat panels, shadows only on floating layers. Chrome is near-monochrome ink with one ink-blue accent for focus,
  selection and primary actions. **Colour means coding state only** (section 1.1). Dense tables everywhere except
  the document pane, which reads like a printed page.
- **Type**: UI `--font-sans` (system sans, 13px base). Document body `--font-read` (system book serif stack:
  Iowan Old Style, Charter, Georgia; 16px/1.6, measure 72ch). `--font-mono` only for message headers block,
  hashes, Bates numbers, doc ids, scores and counts in tables (`.num`, tabular, slashed zero).
- **Mark** (`Logo.svelte`): a shallow winnowing basket (arc) with three grains falling below it, the middle
  one dropped lower than the others. Basket stroke `ink`, grains `accent`. Rail/top bar: mark + "winnow"
  wordmark lowercase 600, tracking -0.01em.

```svg
<svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
  <path d="M3.5 7.5c2.2 3.2 5 4.8 8.5 4.8s6.3-1.6 8.5-4.8" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>
  <path d="M6.5 6.5h11" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" opacity=".5"/>
  <ellipse cx="8" cy="16.5" rx="1.4" ry="1.9" fill="var(--u-accent)"/>
  <ellipse cx="12" cy="19.5" rx="1.4" ry="1.9" fill="var(--u-accent)"/>
  <ellipse cx="16" cy="16.5" rx="1.4" ry="1.9" fill="var(--u-accent)"/>
</svg>
```

### 1.1 Colour rules
| Meaning | Text / border token | Soft bg token | Glyph (always shown with text) |
|---|---|---|---|
| Responsive | `ok` | `ok-soft` | filled circle ● + "Responsive" |
| Not responsive | `ink-2` | `surface-3` | hollow circle ○ + "Not responsive" |
| Privileged (AC / WP) | `chart-4` | `info-soft` | shield + "Privileged · AC" / "· WP" |
| Hot | `warn` | `warn-soft` | flame/triangle ▲ + "Hot" |
| Uncoded | `ink-3` | none, dashed `line-strong` border | dashed circle + "Uncoded" |
| Suggestion (not a code) | `ink-2` | none, dotted border | "?" glyph + "Possibly privileged" |
- No other UI element uses ok/warn/chart-4 hues. Accent (ink blue) = focus, selection, primary buttons, links.
  `danger` is reserved for system errors (always with icon + text). Charts: `chart-1` (ink blue) for neutral
  series (score histogram, custodian bars); `chart-3` secondary series.
- **Never colour alone**: every coded state carries its word or short label (R, NR, P·AC, P·WP, H) plus glyph.
- Search highlight: `bg-ghost` with a 1px `accent` underline (not a coding hue). Diff: insert = underline +
  `bg-ghost` + "+" in the gutter; delete = strikethrough `ink-3` + "−" gutter. No red/green diff.

## 2. Shell
- Grid: top bar 48px; left nav rail 56px (mark, Search `g s`, Review `g r`, Privilege `g p`, Productions `g o`,
  Matter `g m`; icon 20px + 10px label); content fills. Min width 1180px; below that the Review right column
  becomes a drawer (`c` toggles).
- Top bar: screen title; matter name "Harrow Bay Freight v. Coldwater Logistics" (static text, switcher only if
  cheap); right: global quick search (`/` when not in Review), theme toggle, `?` shortcuts, user menu.
- Global keys: `g`+letter navigate (1s chord), `?` shortcut sheet, `Esc` closes topmost layer.
- Data needs (shell): `GET /api/me`, active matter `{id, name, corpus_kind: generated|imported}`.

## 3. Components
Controls 32px, table rows 32px (queue rows 52px, two lines). Radius `md` controls, `lg` panels. Focus 2px `focus`
outline, 2px offset. Template components (Button, Input, Select, Table, Drawer, Modal, Toast, Tabs, Segmented,
Badge, Kbd, EmptyState, ErrorState, Skeleton) keep their behaviour; new ones:

- **Coding chip**: 20px high, `rounded-sm`, 11px 600, glyph + short label (R / NR / P·AC / P·WP / H / Uncoded),
  colours per 1.1. In the coding panel the chips are large toggle buttons (36px, full label + key hint
  `<kbd>r</kbd>`), `aria-pressed`. Group "Responsiveness" is a radio pair (`role=radiogroup`); Privileged and Hot
  are toggles; basis AC/WP is a radio pair that appears after `p`.
- **Keyboard legend**: 28px strip at the bottom of the coding panel, `bg-surface-2`, Kbd + verb pairs
  ("j/k move · r n p h code · f family · / note · Enter save & next"). `?` opens the full sheet. `aria-hidden`
  is NOT used; it is a `<p>` with real text.
- **Diff view** (near-dup vs pivot): modal 960px, two headers (this doc id / pivot id, mono) and Jaccard
  score; body inline word diff in `--font-read`, 72ch. Inserted words underlined on `bg-ghost` with gutter "+";
  deleted words struck through `ink-3` with gutter "−". Summary line "41 words added, 6 removed, Jaccard 0.87,
  212 of 244 shingles shared". Keys: `n`/`p` next/previous change, `Esc` closes.
- **Thread tree**: `role=tree`, indent 12px per reply level, 1px connector lines. Row: date (mono 11px), sender
  name, coding chip, and "Inclusive" badge (outlined, text "Incl.") on inclusive messages; current doc row
  `bg-accent-soft` + 2px left accent bar, `aria-current="true"`. Header line: "14 messages · 3 inclusive ·
  linked by Message-ID" (or "by subject + participants" with an info icon explaining fallback). Up/Down move,
  Enter jumps, Left/Right collapse.
- **Facet list**: `<fieldset>` with legend; rows 24px: checkbox, value, count right-aligned mono `ink-3`, plus
  a hairline bar behind the count (width ∝ count, `bg-surface-3`). "Show 8 more" button. Date facet = 18
  monthly bars (`chart-1`), click/drag selects a range, keyboard: arrows move, Space toggles.
- **Score bar**: 48x6px track `surface-3`, fill `chart-1`, value printed beside it in mono ("0.82"). Never
  coloured by threshold. `role=meter aria-valuenow`.
- **Arithmetic card**: a ledger of labelled lines, numbers right-aligned mono, operators in a 16px gutter
  (`+ − =`), rule above the total, result bold. Used for production preview and elusion. Each line has a
  one-sentence explanation in `ink-3` 12px. Card ends with the formula used in mono
  ("Wilson 95%: (p + z²/2n ± z√(p(1−p)/n + z²/4n²)) / (1 + z²/n)").
- **Why panel**: definition list. Privilege: rule kind (Counsel address / Phrase / Participant), the matched
  input in mono ("j.okafor@pellmaw-law.example", "“privileged & confidential”"), where it matched (From/Cc/body
  line 3). Ranking: score bar + top 6 contributing terms as rows "penalty clause +0.41" (sign shown in text,
  bar to the right for + and left for −, single hue `chart-1`). Near-dup: Jaccard + shared shingle counts.
- **Document pane**: centered column `max-width: 72ch`, `--font-read` 16px, line-height 1.6, paragraph gap
  0.8em, `text-ink` on `bg-surface`. Header block above it in mono 12px (From/To/Cc/Date/Subject/Message-ID,
  Doc id, hash short "sha256 3f9c…a1"), family strip (tabs: "Message", "contract_v3.docx (text)", ...).
  Quoted reply text (`>` or "On ... wrote:") shown in `ink-2` with a 2px `line-strong` left rule and collapsed
  after 6 lines ("Show 34 quoted lines").

## 4. States (all screens)
Loading: skeletons matching geometry (pulse static under reduced motion). Empty: EmptyState with one sentence
and one action. Error: ErrorState with API `detail`, "Try again", request id mono. Success: toast past tense
("Coded WIN-DOC-004812 Responsive"). Errors never auto-dismiss.

## 5. Screens

### 5.0 Sign-in
- Purpose: authenticate. Centered 360px card, mark + wordmark, Email, Password, "Sign in". Footer: "Self-hosted.
  Your evidence stays on your disk." Demo hint (seed flag only): "Demo: reviewer1@winnow.example".
- States: loading ("Signing in", fields disabled); error `role=alert` "Email or password is incorrect."; network
  "Can't reach the Winnow server." Keys: Enter submits, autofocus Email.
- Data: `POST /api/auth/login`.

### 5.1 Search
- Purpose: find documents and turn a search into a review batch.
- Layout: query bar across the top (syntax help popover: `"phrase"`, AND/OR/NOT, `from:` `to:` `custodian:`
  `date:2024-03..2024-06` `has:attachment` `tag:` `code:responsive`), toggles "Collapse duplicates" and
  "Inclusive only" (Segmented/switches with text), "Save search", primary "Review these (1,284)". Left facets
  260px: Custodian, Date (month histogram), Has attachment, Coding status, Tags. Results list: per hit subject
  (600), from → to, date mono, snippet in `--font-read` 14px with highlights, chips (coding), "Family 3 · Thread
  12 · 4 duplicates" counts, score bar if prioritized sort. Sort: relevance / date / predicted score.
- States: empty query = saved searches list + example queries; no hits "No documents match" + "Clear filters";
  syntax error inline under the bar (`aria-describedby`) with position; loading 8 skeleton rows.
- Keys: `/` focus query, Enter run, `j/k` move hits, `o`/Enter open in Review, `s` save search, `x` select.
- ARIA: `<form role=search>`, results `role=list` with `aria-setsize`, live count `aria-live=polite`.
- Data: `POST /api/search {q, filters, collapse_dups, inclusive_only, sort, page}` → `{total, took_ms, hits[{doc_id,
  subject, from, to[], date, custodians[], snippet_html (server-escaped, <mark> only), family_count,
  thread_count, dup_count, codes, score?}], facets{custodian[{value,count}], month[{ym,count}], has_attachment,
  coding_status, tags}}`; saved searches CRUD; `POST /api/batches {saved_search_id|q}` → batch.

### 5.2 Review (signature; mockup)
- Purpose: read and code fast with explanations at hand.
- Layout (1440): queue 300px | document pane flex (min 640) | right column 360px. Right column = coding panel
  (top, fixed) then tabs Thread / Near-dups / Why (`t`, `d`, `w` focus them) filling the rest; keyboard legend
  pinned at the bottom.
- Queue: header with source Segmented "Batch: Penalty clause (412)" / "Prioritized", progress "188 of 412
  coded" + thin bar. Rows (52px): position mono, subject (1 line, ellipsis), from · date, coding chip or
  "Uncoded", score bar for prioritized. Current row accent bar + `bg-accent-soft`.
- Document pane: header block, family tabs, body (section 3), attachments as tabs. Top-right: "Open in
  Search", doc position "189 / 412", prev/next.
- Coding panel: Responsiveness radios, Privileged toggle + basis, Hot toggle, Note textarea (500 chars,
  counter), "Apply to family (4 docs)" checkbox, primary "Save & next" (Enter), suggestion line under
  Privileged if a rule hit ("Possibly privileged: counsel address. See Why"). Saved state line: "Saved 2s ago
  by you" / "Coded by demo-reviewer".
- States: queue empty "This batch is fully coded" + "Back to Search" / "Open prioritized queue"; doc loading:
  header + 12 text-line skeletons (queue stays interactive); save failure: chip reverts, toast `role=alert`
  "Couldn't save the code for WIN-DOC-004812. Your change was undone." with Retry; no near-dups "No
  near-duplicates at 0.80 or above"; thread of one "This message is not part of a thread"; Why empty "No
  privilege rules matched. Ranking terms appear after the model is trained (12 of 50 codes)".
- Keys: `j`/`k` next/prev, `r` responsive, `n` not responsive, `p` privileged then `a`/`w` basis (Esc cancels),
  `h` hot, `f` family toggle, `/` note (Esc leaves), `t` thread, `d` diff with pivot, `w` why, Enter save & next,
  `[`/`]` previous/next family tab. Keys are inactive while typing in the note.
- ARIA: three landmarks (`<nav aria-label="Queue">`, `<main aria-label="Document">`, `<aside aria-label=
  "Coding">`); queue `role=listbox` with `aria-activedescendant`; doc change announced in a polite live region
  ("Document 189 of 412, from Dana Whitlock, uncoded"); code buttons `aria-pressed`, `aria-keyshortcuts`.
- Data: `GET /api/batches/{id}/queue?cursor` or `GET /api/queue/prioritized` → `[{position, doc_id, subject,
  from, date, codes, score}]`, `{coded, total}`; `GET /api/documents/{id}` → `{doc_id, headers{from,to[],cc[],
  date,subject,message_id}, custodians[], hash, body_text, highlights[{start,end}] (for ?q), family{parent_id,
  members[{doc_id, kind: message|attachment, filename, extraction_note?}]}, codes{responsive: bool|null,
  privileged: null|ac|wp, hot, note, coded_by, coded_at, version}}`; `PUT /api/documents/{id}/codes {...,
  apply_to_family, version}` (409 on stale version); `GET /api/documents/{id}/thread` → `{linked_by:
  message_id|subject_fallback, nodes[{doc_id, parent_id, date, from, inclusive, codes}]}`;
  `GET /api/documents/{id}/near-dups` → `{pivot_id, members[{doc_id, jaccard, subject, date}]}`;
  `GET /api/documents/{id}/diff?against=` → `{ops[{op: eq|ins|del, text}], jaccard, shingles_shared,
  shingles_total}`; `GET /api/documents/{id}/why` → `{privilege_hits[{rule_kind, rule_id, matched, field,
  line?}], ranking{score, model_version, terms[{term, weight}]} | null}`. Next document must render < 100 ms:
  prefetch the next 2 documents.

### 5.3 Privilege
- Purpose: confirm or clear privilege suggestions and maintain the log.
- Layout: Tabs "Possibly privileged (37)" | "Confirmed (112)" | "Privilege log". First two are tables (Doc id
  mono, date, from, subject, rule hits as mono tags, current code) with a right drawer showing the document and
  Why; actions "Confirm AC", "Confirm WP", "Not privileged". Log: table date / author / recipients (read-only,
  `ink-2`, lock icon with "From the document") and editable basis (Select AC/WP) and description (inline Input,
  saves on blur, 300 chars). "Export privilege log (CSV)".
- States: queue empty "No open suggestions" ; log empty "Confirm privileged documents to build the log";
  loading 10 skeleton rows; save failure inline under the cell, value reverts.
- Keys: `j/k` rows, Enter drawer, `a`/`w` confirm basis, `x` not privileged, `e` edit description.
- ARIA: tables `role=grid`, editable cells labelled "Description for WIN-DOC-…".
- Data: `GET /api/privilege/suggestions`, `GET /api/privilege/confirmed`, `GET/PATCH /api/privilege/log/{doc_id}
  {basis, description}`, `GET /api/privilege/log.csv`.

### 5.4 Productions
- Purpose: build an immutable production set.
- Layout: list of productions (name, Bates range mono "WIN000001–WIN004211", docs, status, built at) | "New
  production" panel: source (saved search or tag Select), Bates prefix (Input, default "WIN") and start number,
  arithmetic card: "Responsive in source 4,380 / − privileged 212 / + family members 318 / − duplicates 275 /
  = documents to produce 4,211", Bates preview "WIN000001 → WIN004211". "Build production". Job progress bar
  with "1,240 of 4,211 documents" (`role=progressbar`), then "Download zip (38 MB)". Built productions show a
  lock and "Immutable since 25 Nov 2026 14:02".
- States: no productions "No productions yet"; preview loading skeleton card; build failure ErrorState in the
  card with Retry; empty source "Nothing to produce from this source".
- Keys: `n` new, Enter build when focused. Data: `GET /api/productions`, `POST /api/productions/preview`,
  `POST /api/productions` → job, `GET /api/jobs/{id}`, `GET /api/productions/{id}/download`.

### 5.5 Matter
- Purpose: understand the corpus, the model and the stop decision.
- Layout: Tabs Overview | Model | Validation | Audit. Overview: stat tiles (messages, attachments, families,
  threads, exact-dup savings "26.4 % (5,280 copies)", near-dup groups), per-custodian table, "Reindex"
  (job progress). Model: card (trained on N codes, last trained, version), score histogram (20 bins,
  `chart-1`), top positive/negative terms lists, "Retrain now". Validation: sample size picker (Segmented 385 /
  600 / 1,000 + custom), "Run elusion test" → creates validation batch (link "Review 385 sampled docs");
  result arithmetic card: null set 15,204; sample 385; responsive found 7; elusion 1.82 % (Wilson 95% 0.88–3.71 %);
  estimated missed 134–564; produced responsive 2,190; recall 79.5–94.2 %. Beside it (generated corpus only) a
  boxed "Actual recall 91.3 % · demo corpus only". Demo reviewer card (generated only): count, error rate,
  "Run demo reviewer", labelled "Demo reviewer". Audit: filters user/action/date, table time/user/action/doc/
  detail; "Load more".
- States: model untrained "The model trains after 50 codes (12 so far)"; validation never run "No elusion test
  yet"; imported corpus hides demo panels with a note. Loading skeleton tiles. Footer "Winnow suggests.
  Reviewing lawyers decide."
- Data: `GET /api/matter/summary`, `POST /api/matter/reindex`, `GET /api/model`, `POST /api/model/train`,
  `POST /api/validation/elusion {sample_size}` → `{null_set, sample_size, hits, rate, ci_low, ci_high,
  est_missed_low/high, produced_responsive, recall_low/high, actual_recall?, batch_id}`, `GET /api/validation`,
  `POST /api/demo/auto-review`, `GET /api/audit?user&action&before`.

## 6. Accessibility baseline
Text ≥ 4.5:1 in both themes (section 8), focus always visible, colour never alone, all actions keyboard
reachable, `prefers-reduced-motion` zeroes transitions, hit targets ≥ 28px, live regions polite (errors
assertive). Document pane honours browser zoom to 200% without horizontal scroll (measure in ch).

## 7. Motion
120ms opacity/transform for doc change (none under reduced motion); drawers 180ms `ease-out-quick`.

## 8. Contrast check
Output of `node handoff/design/contrast.mjs` (WCAG 2.x relative luminance; ghost highlight composited over surface). The `prefers-color-scheme: dark` block holds the same values as `[data-theme="dark"]`. `line`/`line-strong` are decoration only, never text.

| theme | text | background | ratio | ≥4.5 |
|---|---|---|---|---|
| light | ink | bg | 15.38 | pass |
| light | ink | surface | 16.49 | pass |
| light | ink | surface-2 | 14.59 | pass |
| light | ink | surface-3 | 13.06 | pass |
| light | ink | accent-soft | 13.83 | pass |
| light | ink-2 | bg | 8.95 | pass |
| light | ink-2 | surface | 9.60 | pass |
| light | ink-2 | surface-2 | 8.49 | pass |
| light | ink-2 | surface-3 | 7.60 | pass |
| light | ink-2 | accent-soft | 8.05 | pass |
| light | ink-3 | bg | 6.52 | pass |
| light | ink-3 | surface | 6.99 | pass |
| light | ink-3 | surface-2 | 6.19 | pass |
| light | ink-3 | surface-3 | 5.54 | pass |
| light | ink-3 | accent-soft | 5.86 | pass |
| light | accent | bg | 8.14 | pass |
| light | accent | surface | 8.73 | pass |
| light | accent | surface-2 | 7.72 | pass |
| light | accent | surface-3 | 6.91 | pass |
| light | accent | accent-soft | 7.32 | pass |
| light | accent-ink | bg | 11.16 | pass |
| light | accent-ink | surface | 11.97 | pass |
| light | accent-ink | surface-2 | 10.59 | pass |
| light | accent-ink | surface-3 | 9.48 | pass |
| light | accent-ink | accent-soft | 10.04 | pass |
| light | ok | ok-soft | 5.71 | pass |
| light | ok | surface | 6.56 | pass |
| light | warn | warn-soft | 5.61 | pass |
| light | warn | surface | 6.60 | pass |
| light | chart-4 | info-soft | 6.74 | pass |
| light | chart-4 | surface | 8.05 | pass |
| light | ink-2 | surface-3 | 7.60 | pass |
| light | danger | danger-soft | 5.23 | pass |
| light | danger | surface | 6.26 | pass |
| light | ink-inverse | accent | 8.73 | pass |
| light | ink-inverse | accent-hover | 11.29 | pass |
| light | ink | ghost/surface | 13.37 | pass |
| light | ink | ok-soft | 14.36 | pass |
| light | ink | warn-soft | 14.01 | pass |
| light | ink | info-soft | 13.80 | pass |
| dark | ink | bg | 15.22 | pass |
| dark | ink | surface | 14.13 | pass |
| dark | ink | surface-2 | 12.92 | pass |
| dark | ink | surface-3 | 11.34 | pass |
| dark | ink | accent-soft | 11.88 | pass |
| dark | ink-2 | bg | 9.82 | pass |
| dark | ink-2 | surface | 9.12 | pass |
| dark | ink-2 | surface-2 | 8.33 | pass |
| dark | ink-2 | surface-3 | 7.32 | pass |
| dark | ink-2 | accent-soft | 7.67 | pass |
| dark | ink-3 | bg | 6.79 | pass |
| dark | ink-3 | surface | 6.31 | pass |
| dark | ink-3 | surface-2 | 5.77 | pass |
| dark | ink-3 | surface-3 | 5.06 | pass |
| dark | ink-3 | accent-soft | 5.30 | pass |
| dark | accent | bg | 9.14 | pass |
| dark | accent | surface | 8.48 | pass |
| dark | accent | surface-2 | 7.75 | pass |
| dark | accent | surface-3 | 6.81 | pass |
| dark | accent | accent-soft | 7.13 | pass |
| dark | accent-ink | bg | 12.84 | pass |
| dark | accent-ink | surface | 11.93 | pass |
| dark | accent-ink | surface-2 | 10.90 | pass |
| dark | accent-ink | surface-3 | 9.57 | pass |
| dark | accent-ink | accent-soft | 10.03 | pass |
| dark | ok | ok-soft | 8.12 | pass |
| dark | ok | surface | 9.52 | pass |
| dark | warn | warn-soft | 7.41 | pass |
| dark | warn | surface | 8.55 | pass |
| dark | chart-4 | info-soft | 7.82 | pass |
| dark | chart-4 | surface | 8.72 | pass |
| dark | ink-2 | surface-3 | 7.32 | pass |
| dark | danger | danger-soft | 6.46 | pass |
| dark | danger | surface | 7.13 | pass |
| dark | ink-inverse | accent | 9.14 | pass |
| dark | ink-inverse | accent-hover | 11.83 | pass |
| dark | ink | ghost/surface | 10.28 | pass |
| dark | ink | ok-soft | 12.05 | pass |
| dark | ink | warn-soft | 12.25 | pass |
| dark | ink | info-soft | 12.67 | pass |

80 of 80 pairs pass 4.5:1.
