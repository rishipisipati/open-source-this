# Cairn UI spec

Tokens: `web/src/tokens.css` (Tailwind 4 `@theme`; classes like `bg-surface text-muted border-border text-tier-watch-fg`). Dark = `.dark` on `<html>` or OS preference; `.light` forces light. Mockup: `mockup.html` (+ `mockup-light.png`, `mockup-dark.png`).

## 1. Brand
Cairn = stacked stones marking a trail. Calm, paper-green neutrals, deep teal accent, one rounded warm face (Nunito) for children and headings, Inter for teacher UI, JetBrains Mono for trace numbers. Logo: three stacked rounded stones (wide bottom, small top) in accent, wordmark "Cairn" in Nunito 800. Motion is slow and small (180-280 ms, `--ease-calm`); respect reduced motion. No confetti, no scores shown to children. Child feedback never uses red; "incorrect" is `--color-incorrect` (soft clay) and is not even shown on the test screen (no right/wrong feedback during a test).
Terms: Cairn Scale (CS), tiers On Track / Watch / Support / Intensive, θ shown in logits to 2 dp, SE 2 dp.

Tier glyphs (always glyph + label, never color alone): On Track ● circle, Watch ▲ triangle, Support ◆ diamond, Intensive ■ square. Colors `tier-{ontrack,watch,support,intensive}` (solid mark), `-bg` (tint), `-fg` (text on tint), `on-tier-*` (text on solid).

## 2. Layout and global behavior
- App shell: left rail (15rem; collapses to 4rem under 1100px) + main (max 1280px, 24px padding). Test session is full-bleed, no rail.
- Type: body 15px Inter; page title `text-2xl` Nunito 800; table cells `text-sm`; numeric columns right-aligned, tabular.
- Global shortcuts: `g c` class, `g b` item bank, `g s` settings, `/` focus search/filter, `?` shortcut sheet, `Esc` closes drawer/modal/trace. Shortcuts ignored inside inputs.
- Every page has one `<h1>`, a skip link ("Skip to content"), landmarks (`nav`, `main`). Focus ring: 3px `--color-focus`, 2px offset. Min target 36px (44px on test screen choices: 72px).

## 3. Components
**Button** h-9 px-4 radius-md, text-sm 600. Primary (bg accent, on-accent text), Secondary (surface, border-strong), Ghost, Danger (danger text on danger-soft; solid only in confirm modal). Disabled 45% opacity + `aria-disabled`. Loading: spinner replaces nothing; label stays, `aria-busy`.
**Input** h-9, radius-md, border `border-strong`, focus ring. Label above (text-sm 600), help below (muted), error below in danger with `role="alert"` and `aria-invalid`, `aria-describedby`.
**Select** native `<select>` styled like Input with chevron; windows/grades use segmented control (role `radiogroup`, arrow keys move).
**Table** sticky header, row h-11, hairline row borders, zebra none. Row = `tabindex=0` inside `role="grid"`; roving tabindex: `j`/`↓` next, `k`/`↑` prev, `Home/End`, `Enter` open student, Active row: accent-soft bg + 3px accent inset left. Sortable headers are buttons with `aria-sort`. Overflow scrolls inside container.
**Drawer/modal** Drawer: right, 28rem, scrim 40%; modal: 32rem centered, radius-lg, shadow-lg. `role="dialog" aria-modal aria-labelledby`, focus trap, return focus on close, `Esc` closes. Footer: primary right, cancel left of it.
**Left rail** logo, nav items (Class overview, Item bank, Settings) with icon+label, active = accent-soft bg + `aria-current="page"`; bottom: user chip (name, role), theme toggle (light/dark/system), sign out. Collapsed shows icons with tooltips.
**Toast** bottom-center, max 1 visible + queue, 5 s (errors persist until dismissed), `role="status"` (errors `role="alert"`), has Undo where reversible. Copy is a past-tense sentence: "Goal saved."
**Tier chip** h-6 px-2.5 pill, `-bg` fill, `-fg` text, glyph at left (aria-hidden), text label; label is visible text, so no extra aria-label. Size sm (h-5, text-xs).
**Sparkline** 96x28 SVG, last ≤ 8 CS points, line 1.5px `chart-screen`, endpoint dot r3, faint baseline; no axes. `role="img"` `aria-label="CS 512 to 548 over 3 windows, rising"`. Empty: dashed line + "–".
**Growth chart** (Student) SVG responsive, x = date (window bands labelled Fall/Winter/Spring), y = CS (auto domain, 50-pt padding). Marks: screenings = filled circle r5 `chart-screen` with ±SE whisker; probes = ring r3.5 `chart-probe`; aim line = dashed 2px `chart-aim` from baseline to goal with end label "Goal 560 by Mar 14"; trend = solid 2px `chart-trend` (dashed until ≥6 probes, legend says "Trend (needs 6 probes)"); intervention phase = `chart-phase` band with top label "Intervention: Number Talks"; tier cut lines optional faint dotted with tier glyph labels at right edge. Hover/focus point: tooltip with date, CS, SE, percentile. Keyboard: chart is one tab stop; ←/→ steps points, tooltip follows, `aria-live=polite` announces. Data table alternative toggle ("Show as table"). Legend row below uses same glyph shapes as marks.

### SIGNATURE: Test screen
Full-bleed, bg `bg`, no rail. Top strip (56px, quiet): left "Cairn" stones mark + student first name; center progress as stones: a row of small rounded dots filling in (count = items answered; no total shown for CAT, label "Question 9"); right: teacher controls `Ability trace` toggle button (`t`) and `Pause` (`p`, needs teacher PIN is out of scope; just pauses). Child sees no SE, no score.
Stage: centered column max 44rem. Stem in Nunito 700 `text-stem`, then optional visual (SVG: ten-frames, number line, fraction bars; 20rem max). Four choice cards in 2x2 grid (stack under 640px): 72px min height, radius-xl, Nunito 700 `text-choice`, key badge "1".."4" at left in a 32px rounded square. States: default surface+border-strong; hover/focus border accent; selected accent-soft bg + 3px accent border + check glyph (aria-checked); no correct/incorrect color. Footer: `Next` primary large (h-14, px-10), enabled only with a selection, `Enter` activates. Pressing 1-4 selects; Enter submits. Selection can be changed before Enter. After submit, 250 ms cross-fade to next item.
ARIA: stem `<h1 id=stem>`, choices `role="radiogroup" aria-labelledby=stem`, each `role="radio" aria-checked`; roving tabindex, arrows move; visible numbers announced via `aria-keyshortcuts`. Live region announces "Question 10".

**Ability trace panel** (teacher, toggle `t`): docks right, `--trace-width` 24rem (on <1100px overlays as drawer), surface with left border; `aria-label="Ability trace"`, `role="complementary"`. Stage column shrinks, never reflows content. Contents top to bottom:
1. Header: "Ability trace", subtitle "Rasch 1PL, EAP, prior N(grade mean, 1)" with the real grade mean, close button.
2. Readout row (mono, large): θ̂ 0.31 | CS 531 | SE 0.42 with "stop at < 0.30" progress bar (SE target); animate numbers 250 ms.
3. Trace chart 24rem x 220: x = item number (1..30, axis ticks at 5), y = θ (logits, auto -3..3, grid at integers). θ̂ line 2px `chart-screen`; SE band = `chart-se` fill between θ̂±SE per step, visibly narrowing; each step a dot colored by response: correct = filled `correct`, incorrect = filled `incorrect` (teacher only), item difficulty b = small hollow tick `muted`. Current step ring-pulsed (not under reduced motion). Hover/focus step highlights the matching annotation row. Final point flagged with stop flag.
4. Step annotations (list, newest first, `aria-live=polite`, max 9 rows visible, scroll): per row: "#9  Fractions" domain chip; "b = 0.40, info = 0.24"; reason text in muted: "Max information near θ̂ 0.28 (top 5 pool, picked #2); balances Fractions after Number sense." then result "Correct → θ̂ 0.31, SE 0.42". Values in mono.
5. Stop banner (only when stopped): full-width inside panel, accent-soft, glyph ■: "Stopped at item 14: SE 0.29 is below 0.30." Alternate reasons: "Stopped at item 30: maximum length reached (SE 0.34)." Primary "See result".
6. Simulate controls (sticky bottom, labelled group "Simulate student"): True ability slider θ -3..+3 step 0.1 (shows θ and equivalent CS; `aria-valuetext="θ 0.5, CS 550"`), buttons `Step` (`s`), `Run` (`r`, toggles to `Pause`), Speed segmented 1x / 2x / 5x / Instant, `Reset` ghost. While simulating, choices are not clickable, the chosen answer is highlighted for 400/speed ms before advancing. Disabled when a real student has answered ("Simulation is available at the start of a new test").

## 4. Screens
Each state: Empty / Loading / Error / Success.

### Sign-in
Purpose: authenticate. Layout: centered 24rem card on `bg`, stones logo, "Cairn", fields Email, Password, primary "Sign in"; below muted "Demo: teacher@demo.cairn / admin@demo.cairn" with a "Use demo teacher" ghost button that fills fields.
- Empty: fields blank, Sign in enabled (validates on submit).
- Loading: button "Signing in…", fields disabled.
- Error: "Email or password is not right. Check them and try again." (`role=alert`); network: "Cannot reach the Cairn server. Check that it is running, then try again."
- Success: redirect to Class overview. Keys: Enter submits. ARIA: form with labels, `autocomplete=username/current-password`.

### Class overview
Purpose: see who needs help this window. Layout: page head (class select, window switcher Fall/Winter/Spring segmented, "Screening open: Spring, 12 of 24 done"), tier distribution bar (single 100% stacked bar, 4 segments with glyph + count + %, each is a filter toggle button `aria-pressed`), roster table: Student | Latest CS | Percentile | Tier | Growth (sparkline) | Last tested. Filter chips by tier; search `/`.
- Empty (no students match filter): "No students in Support or Intensive this window." + "Clear filter". Empty class: "This class has no students yet. Ask your administrator to add a roster."
- Loading: skeleton rows (8), bar skeleton; `aria-busy`.
- Error: banner "Could not load Room 204. Try again." + Retry.
- Success: table. Not tested yet: CS "–", tier chip "Not tested" (neutral, no glyph) and row action "Start test".
Keys: `j/k`/arrows move, `Enter` open student, `1-4` toggle tier filter, `w` cycles window. ARIA: table `role=grid aria-rowcount`, bar `role=group aria-label="Tier distribution"`.

### Student
Purpose: understand growth, decide on intervention. Layout: header (name, grade, class, current tier chip, CS ± SE, percentile; buttons "Start screening" (`n`), "Start probe" (`p`)); main 2 columns: left growth chart (8/12) + test history list; right (4/12) decision-rule card, goal editor, intervention card.
Decision-rule card: verdict as large label ("Keep going", "Intensify", "Raise goal or consider exit") + one sentence naming the rule: "Rule fired: last 4 points all below the aim line." + small table of last 4 points vs aim + trend slope vs aim slope. Not enough data: "Needs 6 probes for a trend. 3 so far." with progress dots.
Goal editor: Target CS, End date, Save; shows implied weekly growth "+2.1 CS per week". Intervention: "Start intervention" opens modal (name, start date); active shows "Number Talks, since Jan 12" and "Stop intervention" (confirm modal).
Test history row: date, type (Screening/Probe), CS ± SE, items, stop reason chip, link "Replay trace".
- Empty: "No tests yet. Start a screening to place this student on the Cairn Scale."; chart shows axes with dashed ghost line.
- Loading: chart skeleton + card skeletons. Error: "Could not load Maya's data. Try again."
- Success as above. Toasts: "Goal saved.", "Intervention started.", "Intervention stopped."
ARIA: chart per component spec; cards are `section aria-labelledby`; verdict `role=status`.

### Test session and result
Test: see Signature. Pre-start screen: "Ready, Maya?" big button "Start" (`Enter`); teacher sees "Start simulated test" secondary.
- Empty: n/a (pre-start). Loading next item: stones pulse, no spinner text; after 3 s "Getting your next question…". Error: "We lost the connection. Your answers are saved. Ask your teacher for help." + teacher-only "Retry" (`r`). Success: finishing shows "All done. Great work." (child) with button "Finish" then the Result page.
Result page (in app shell): head "Screening, Winter" date; big CS number with ±SE and percentile, tier chip; replayable trace: same chart full-width (8 cols) with a scrubber (slider `aria-label="Replay item"`, ←/→, Space plays at 2x) plus the annotation list; stop-reason banner; "Back to student". Loading "Loading trace…"; Error "Could not load this result."; Empty n/a.

### Item bank
Purpose: inspect the open bank. Layout: left filters (Domain checkboxes, Grade 2-5 chips, Difficulty range slider -3..3), center table (ID | Stem preview | Domain | Grade | b | Administered | p-value), right preview drawer (stem, choices, answer marked, template id, b). Top: difficulty histogram (24 bins, domain-stacked in neutral-to-accent ramp, brush selects range) and button "Generate more" (modal: template select, count 1-50, "Generate").
- Empty: "No items match these filters." + "Reset filters". Loading: skeleton rows. Error: "Could not load the item bank. Try again."
- Success toast: "Added 20 items from Fraction of a set. They have not been administered yet."
Keys: `j/k` rows, `Enter` open preview, `Esc` close, `f` focus filters. ARIA: grid as Class overview; histogram `role=img` with text summary and bins in a "Show as table" toggle.

### Settings
Purpose: edit windows, cuts, rules transparently. Layout: tabs (Windows | Tier cuts | Decision rule), save bar sticky bottom ("Unsaved changes" + Discard + Save).
Windows: three rows (name, start, end), validation no overlap.
Tier cuts: grade x window table of percentile inputs (On Track ≥, Watch ≥, Support ≥; Intensive is below); live preview card "If saved: 9 students move tier (4 up, 5 down)" with tiny from→to matrix, debounced 150 ms, `aria-live=polite`, loading shows "Calculating…".
Decision rule: inputs Consecutive points (4), Minimum probes for trend (6), Slope comparison tolerance; read-only sentence preview of the rule text.
- Empty: n/a (defaults seeded; "Restore defaults" ghost). Loading: skeleton fields. Error: inline "Cut scores must be in order: On Track ≥ Watch ≥ Support." and banner "Could not save settings. Nothing was changed."
- Success toast: "Settings saved. Tiers update for new tests."
Keys: `Ctrl/Cmd+S` save, `Esc` discard prompt. Admin only; teachers see read-only inputs with note "Only admins can change these."
