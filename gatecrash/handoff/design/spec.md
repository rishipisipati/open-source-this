# Gatecrash design spec

Tokens: `web/src/tokens.css` (names unchanged from the template; product tokens appended). Mockup: `design/mockup.html`, `mockup-light.png`, `mockup-dark.png`.

## Fonts (npm, import in main.ts)
- `@fontsource-variable/inter` -> `--font-sans` (UI, question text, tables).
- `@fontsource-variable/fredoka` -> `--font-display` (HUD numerals, gate letters and option text, page titles). Utility class `.hud-num`.
- Imports: `@fontsource-variable/inter`, `@fontsource-variable/fredoka` (both ship latin wght variable woff2; CSP-safe, self-hosted).

## Brand in brief
Bright, tidy, playful. Navy chrome (`accent`), daylight scene, four lane colours as the only saturated hues in the UI. Voice: short, friendly, second person, no jargon ("Rasch" appears only in the "About the scoring" disclosure). Logo: a gate arch with a dot below (TopBar `Logo`, text "Gatecrash").
- Lanes (colour-blind-safe, letter always shown): A blue `--lane-a` (white label 5.8:1), B amber `--lane-b` (dark label 8.0:1), C magenta `--lane-c` (white 5.6:1), D green `--lane-d` (white 5.0:1). Use `--lane-x-ink` for text on a lane colour. Lane identity is never colour alone: letter badge + position.
- Accents: success `--success`, fail `--fail`, boost `--boost` (cyan, speed lines and boost arc). Pips: `--pip-full` green, `--pip-low` amber (last pip, pulses), `--pip-broken` grey dashed.
- HUD surfaces: `--u-hud` (84% white / 80% navy), `--u-hud-strong` for inner strips, `--u-hud-line`, `--u-hud-ink`, `--u-hud-ink-2`, `--u-hud-track`; `backdrop-filter: blur(10px)`, radius-lg, `--shadow-hud`. Dark mode changes only HUD and app chrome. Scene tokens `--scene-*` never change.
- Scene tokens read by three.js: `getComputedStyle(document.documentElement).getPropertyValue('--scene-sky-top').trim()` for each of: sky-top, sky-bottom, sun, hill-1..3, pine, pine-shade, trunk, road, road-edge, verge, lane-line, gate-frame, gate-post, fog, bike-body, bike-dark, rider, shard-ok, shard-fail. Lane colours for gates come from `--lane-a..d`. Read once at scene init. Flat shading (MeshLambert/flatShading, no textures), fog colour = `--scene-fog`.

## RIDE screen (signature)
Full-viewport canvas under HUD overlays (no TopBar; a small `Esc` pause button top-centre-left lives in the HUD). Reference: mockup.

### Camera and geometry
- Chase camera 4.2 m behind and 2.2 m above the bike, looking at a point 18 m ahead; FOV 62; horizon at about 33% of viewport height. Camera x follows the bike's lane position (damped, 180 ms), so the bike stays screen-centre.
- 4 lanes, each 3.2 m wide (road 12.8 m), lane index 0..3 = A..D. Edge lines solid white, inner lines dashed (3 m dash, 6 m gap), each lane has a faint tint of its lane colour (7% opacity; current lane 15%). Verge 20 m each side with instanced pines (3-tier cones, 2 shades) and 3 hill layers on skydome planes.
- Bike: low-poly (about 120 triangles), leans up to 14 deg into a lane change (160 ms ease-out-quick). Lane change tween 180 ms.
- Between questions: calm straight, no gates, 2.5 s; next question card fades in (200 ms) at 1.2 s.

### Gate (one row of four per question)
- Arch spans all four lanes: two posts at the outer edges, white top beam, light posts between lanes. Hanging option panels (one per lane): width 3.0 m, height 1.7 m, fill lane colour, facet shading (lighter upper-left triangle 14%, darker right triangle 10%), bottom 6% shadow strip.
- Panel content: letter badge (white circle, 22 px radius at 1440 wide, ink text, Fredoka 700) centred at top; option text below in `--lane-x-ink`.
- Option text sizing (canvas texture, rendered at 2x, max 3 lines): <= 12 chars: 40 px; 13-30 chars: 28 px; 31-55: 22 px; 56-80: 18 px (min). Fredoka 600, centre aligned, balanced wrap, line-height 1.15, 12 px padding. Never truncate; if 80 chars cannot fit at 18 px in 3 lines, drop to 16 px, then allow 4 lines. Full text always also in the accessible mirror list and in the pause menu "current question" disclosure.
- The player's current lane's panel gets a 4 px white outline and an arrow marker above the road at the gate's base; others dim to 92% brightness.
- Gate distance comes from the server (260-520 m); the arch becomes legible (text at readable size) at roughly 60 m ahead, so use a gentle scale-in (0.85 to 1) between 90 and 60 m.

### HUD (all cards are `.hud` surfaces)
- Question card (top centre, width min(820px, viewport - 520px)): meta row (QUESTION n, topic chip, difficulty chip Easy/Medium/Hard), question text Inter 600 25/32 px balanced wrap (up to 240 chars; at > 140 chars use 20/28 px; at most 4 lines, then scroll-free shrink to 18 px), then the distance bar strip.
- Distance bar ("countdown cue"): strip along the card's bottom edge: label "Gate in", metres (Fredoka tabular), a track whose fill goes from lane-a to boost cyan as it grows toward 100% (fill = 1 - remaining/total), a ring thumb, right label "Cruise {limit}". When remaining < 25%, the track pulses amber (800 ms loop, none in reduced motion) and the metres turn amber; < 10%: a thin gate-colour flicker is not used (no flashing). At 0 the timeout applies.
- Health (top-left): label HEALTH, pips in one row up to 5; for 6-10 pips two rows (ceil(n/2) per row, top row filled first). Pip = hexagon shield 26x32 px, 6 px gap. Full = green with white check; broken = dashed grey outline with a crack; last full pip pulses amber. `aria-label="Health 4 of 5"`.
- Score and streak (top-right): label SCORE, Fredoka 40 px tabular, streak chip in amber `Streak 6 · x1.5` (multiplier text shown from streak 5; below that "Streak 3"). Score counts up over 400 ms.
- Speedometer (bottom-left): 180 degree arc gauge + numerals (Fredoka 48 px) + "km/h · limit 70". Arc fills to speed/130; blue to the limit, cyan boost zone beyond. Numeral eases to target in 300 ms.
- Speed-limit sign: 3D roadside sign on the left verge, round white, red ring, black Fredoka numerals ("70"), appears with each question card (pop scale 0.6 to 1, 220 ms ease-pop, then passes by).
- Key hints (bottom-right): `Kbd` chips for steer, 1-4 lane, Space commit, Esc pause; auto-hide after the first 3 questions of a ride's first ever session (localStorage), always on in the pause menu. Touch devices: banner "Gatecrash plays best on a keyboard."
- Commit/boost: Space/Up/W commit: speed ramps to 1.6x over 400 ms, FOV +6 deg (reduced: none), cyan speed lines on screen edges, bike tucks (forward lean); the chosen panel is lightly pulsed. Early commit bonus pops near the score: "+37 early".

### Outcomes (gate crossed at t = 0)
- Correct (total 900 ms): 0-120 shatter into 24 shards in `--scene-shard-ok` (outward + upward, gravity), the panel flashes white 80 ms; 0-300 boost kick (speed 1.6x decaying over 600 ms to cruise); score card pulses scale 1.0-1.08-1.0 (260 ms) with "+130" floating up 600 ms; streak chip bounces (ease-pop 300 ms); a green check ring on the bike for 500 ms. Reveal toast under the question card (success tint, 1.6 s): "Correct. 404 means Not Found." (first line of explanation if present).
- Wrong (total 1100 ms): 0-100 panels flash; shards in `--scene-shard-fail`; 0-500 bike wobble (+-8 deg roll, 3 oscillations, damped), camera shake 6 px amplitude 350 ms; the broken pip cracks (pip shakes 240 ms, turns dashed, small red shard burst); streak chip drops to 0 (fade 200 ms); the correct lane's panel is highlighted with a green outline for 1.2 s so the player learns; toast (danger tint, 2.2 s): "Not quite. The answer was A: 404." plus explanation first line.
- Timeout counts as the current lane's answer, with the label "Time's up: lane B counted." in the toast.
- Reduced motion (OS `prefers-reduced-motion` or in-app toggle in the pause menu): no shake, no FOV kick, no wobble, no speed lines, no pulsing; shards become a 200 ms fade of the panel, boost is a speed change only (instant), pip changes by 150 ms cross-fade, numbers change without count-up. All feedback remains via toast text, colour and the accessible live region.

### Start countdown, pause, game over
- Start: on entering Ride, scene fades in 300 ms, centre HUD "3", "2", "1", "Go!" (Fredoka 120 px, 700 ms each, scale-in 0.8 to 1 ease-pop; reduced motion: plain fade). Bike idles at the line; first question card appears with "Go!". Input is accepted from Go.
- Pause (Esc or window blur): game time freezes; `Modal`-style panel over a 40% navy scrim: "Paused"; Items: Resume (Esc), Reduced motion toggle (`Segmented`: Auto/On/Off), Current question disclosure, "End ride" (opens `ConfirmDialog`: "End this ride? You keep your results so far." Confirm "End ride", cancel "Keep riding"). Focus trapped, first focus Resume.
- Game over (health 0 or End ride): 600 ms slow-down (bike coasts to stop), scene desaturates to 70%, centre card (hud-strong, 480 px): title "Ride over" (or "Ride ended"), score, gates passed, best streak, rating "Rating 1240 (± 90)", buttons "See results" (primary, Enter) and "Ride again" (R). Auto-navigates to results only on button press.

## Product components
- **PipPicker**: a labelled `radiogroup` "Health pips", ten pip buttons 1-10 in one row (wrap to 2x5 at < 480 px); selecting n fills pips 1..n with `--pip-full`, rest dashed outline; shows "5 pips" and hint line ("Fewer pips, tougher ride"). Arrow keys move, Home/End = 1/10, digits 1-9 and 0 = 10. Default 5; remembered per user (localStorage, try/catch).
- **ThetaTraceChart** (SVG, props: points {n, rating, lo, hi, correct}[], height 220): x = gate number, y = rating (200-1800, axis ticks every 200 within data range, padded); band `lo..hi` as `--color-ghost` area; line `--color-chart-1` 2 px; dots 5 px: correct filled `ok`, wrong `danger` ring with x glyph (shape + colour); final point emphasized with label "1240". Gridlines `--color-grid`; reduced motion: no draw-in (otherwise 600 ms path draw). `role="img"` with aria-label summary and a visually-hidden table. Same component, thinner, reused for Progress (x = ride date, no band per point but SE band).
- **BankDropzone**: dashed 2 px `line-strong` box, 160 px tall, centred icon + "Drop a CSV or JSON file here" + secondary "or choose a file" button + link "Download sample CSV". States: drag-over (accent-soft fill, accent border), uploading (Spinner, "Checking 120 rows..."), done (preview).
- **ImportPreview**: summary strip (Badge ok "112 valid", Badge danger "8 with errors", topic count); `Table` of first 8 valid rows (Stem, Correct, Topic, Difficulty); error `Table` below: Row, Field, Problem ("Row 14, options: need exactly 4, found 3"), at most 50 shown plus "and 12 more". Footer: "Import 112 questions" (primary; disabled when any error: copy "Fix the 8 errors and upload again. Imports are all or nothing."), "Choose a different file". Name input for the bank (required, <= 80 chars).
- **GateResultRow** (Ride results list): row height 56 px, columns: gate number, question stem (1 line, ellipsis, expands to reveal explanation), your answer chip (lane colour + letter + text), correct answer chip, outcome Badge (Correct / Missed), mode Badge (Committed / Timed out), time taken (Fredoka-free tabular, "4.2 s"). Wrong rows have a 3 px left `danger` marker plus the "Missed" text. Rows are a `Table` with `rowNav`.

## Screens
Global: TopBar (Logo, nav Garage / Banks / Progress, ThemeToggle, user menu). Routes: `/` Garage, `/ride/:bank`, `/rides/:id` results, `/banks`, `/banks/:id`, `/progress`. Copy shown is exact.

### Garage (/)
Purpose: pick a bank and pips, go. Layout: left 2/3 bank cards grid (name, topic chips, item count, "Your rating 1240" or "Not rated yet", button "Ride"), right 1/3 sticky panel "Ready to ride": selected bank, PipPicker, "Start ride" primary (Enter), note "Best on a keyboard." plus "About the scoring" disclosure (plain-language rating explanation, mentions the Rasch model once).
- Empty: EmptyState "No question banks yet" / "Upload a CSV or JSON file to build your first track." action "Go to Banks".
- Loading: Skeleton cards x3.
- Error: ErrorState "Couldn't load your garage" / "Check your connection and try again." Retry.
- Success: cards as above; selected card has accent border + check.
- Keys: `1-9` select nth bank, `[` `]` pips -/+ , `Enter` start. ARIA: cards are a `radiogroup`; Start button `aria-describedby` the bank name.

### Ride (/ride/:bank)
Purpose: play. See Ride section above.
- Loading: dark-free daylight sky gradient with "Warming up the engine..." and Spinner (scene chunk lazy loads, 3D init).
- Error: ErrorState "Couldn't start the ride" / "The server didn't return a question. Try again." Retry, "Back to Garage".
- WebGL unavailable: ErrorState "3D isn't available on this device" / "Gatecrash needs WebGL to draw the road. Enable hardware acceleration or try another browser." (button "Back to Garage"). The accessible list is NOT a fallback game.
- Empty (bank has < 4 items): ErrorState "This bank is too small to ride" / "Banks need at least 4 questions." link "Open bank".
- Keys: `←/→` or `A/D` lane, `1-4` lane jump, `↑`/`W`/`Space` commit, `Esc` pause, `R` ride again (game over). ARIA: a polite live region (`aria-live="polite"`, `aria-atomic`) announces, in order, "Question 12: Which HTTP status code means the resource was not found? Lane A: 404. Lane B: 401. Lane C: 500. Lane D: 302. Speed limit 70. You are in lane B." then "Lane C." on lane change, then results ("Correct. Streak 6." / "Not quite. Answer was lane A, 404. 3 of 5 health left."). Assertive region only for "Game over". Visually hidden ordered list `<ol aria-label="Gates">` mirrors the current question's options with letters and the current lane marked `aria-current="true"`. Canvas `aria-hidden`; HUD numbers use text, not canvas.

### Ride results (/rides/:id)
Purpose: understand the ride. Layout: header (bank name, date, "Ride again"), 4 stat tiles (Rating with ± , Score, Gates passed, Best streak), ThetaTraceChart, per-topic accuracy bars (label, % , n), GateResultRow list, "About the scoring" disclosure.
- Empty (ended before the first gate): EmptyState "No gates this time" / "End a ride after at least one gate to see results." action "Ride again".
- Loading: Skeleton tiles + chart block + SkeletonRows. Error: ErrorState "Couldn't load this ride". Success as above.
- Keys: `R` ride again, `J/K` or arrows row navigation, `Enter` expand explanation. ARIA: chart has text summary; list is a table with headers.

### Banks (/banks) and detail (/banks/:id)
Purpose: manage question banks. List: `Table` (Name, Items, Topics, Calibrated %, Last ride) + "Upload bank" opens BankDropzone in a `Drawer`. Detail: header (name, counts), actions "Recalibrate", "Download sample CSV", "Delete bank" (`ConfirmDialog`: "Delete this bank? Its rides and results are deleted too."), items `Table` (Topic, Question, Difficulty label+logit, Calibrated Badge, Responses, % correct), sortable, filter by topic via `Tabs`/Segmented.
- Empty: EmptyState "No banks yet" / "Drop in a CSV or JSON file and it becomes a track." action "Upload bank". Detail empty responses: cells "-" and Calibrated Badge "Not yet".
- Loading: SkeletonRows. Error: ErrorState "Couldn't load banks" / retry. Success: Toast "Imported 112 questions." and "Recalibrated: 14 items moved, largest shift 0.4." 
- Keys: `U` upload, `/` focus filter, arrows rowNav. ARIA: dropzone is a button with `aria-describedby` format help; import errors announced via live region ("8 rows need fixes").

### Progress (/progress)
Purpose: see growth per bank. Layout: bank `Select` (top), 3 tiles (Current rating, Best score, Rides), ThetaTraceChart (rating by ride), rides `Table` (Date, Score, Gates, Accuracy, Rating) linking to results.
- Empty: EmptyState "No rides yet" / "Ride a bank to start your rating line." action "Go to Garage".
- Loading: Skeleton; Error: ErrorState "Couldn't load your progress"; Success: as above.
- Keys: `[`/`]` previous/next bank, rowNav. ARIA: chart summary text, table headers.

## Responsive
Ride and chrome target >= 1280 px. Below 900 px: HUD cards shrink (question text 20 px, speedometer drops its arc), the key hints hide, a banner shows "Gatecrash plays best on a keyboard." Other screens stack to one column below 800 px.
