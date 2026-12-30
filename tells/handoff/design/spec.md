# Tells design spec (direction A). Tokens: web/src/tokens.css. Mockups: docs/design/

## Brief
A personal field notebook. Findings are sentences in Literata; charts support them. Character comes from specific facts and the mulberry underline on names. No icons except menu/close, no badges, no cards in grids, no gradients, weights 400/500/600, spacing 4/8, sentence case. Name from `APP_NAME`.
`{…}` = value from the view model; TS formats nothing it would have to compute. Sentences are built in Rust: no gendered pronouns (repeat the name), no judgement words (healthy, toxic, anxious, distant), use `&nbsp;` between a number and its unit. Numerals use `font-variant-numeric: tabular-nums` in tables.

## Shell
>=1024 (lg): rail 256px (brand; nav; bottom: Hide names switch, "Wipe everything", "Not affiliated with Meta"), main max 960px, padding 32/64.
<1024, incl. 380: sticky top bar (brand, "Wipe everything", menu button "Sections"); menu sheet holds nav and Hide names; "Not affiliated with Meta" ends every page. Main padding 16. No horizontal page scroll at 320-380; wide tables and the heatmap scroll inside their own focusable region (`tabindex=0 role=region aria-label`).
Skip link "Skip to content". `nav aria-label="Sections"`, current item `aria-current="page"`. On section change focus the h1. Titles stay "Tells" (never names). Start screen has no nav or Hide names.
Header line under h1 rule, Tells only: "{first month} to {last month}." Sample run prefixes "Sample data about a fictional person, Ines Duarte." Elsewhere that prefix is one muted line above the footer.

## Components
- Button: 40px min height (44 on touch), radius md, semibold. Primary = ink fill, paper text. Secondary = 1px ink border. Text link = accent, underlined. Disabled: avoid; explain instead. "Wipe everything" is secondary, never red, no confirm.
- Switch: `button role="switch" aria-checked`, 40x24, label "Hide names" left. On = ink track, knob right.
- Input/select: visible label above, 1px control border, sheet fill, 16px text, `autocomplete="off"`. Native select.
- Drop zone: 1px dashed control border, radius lg, 48px padding, contains a real "Choose files" button. Drag over: solid accent border. `input type=file multiple accept=".zip,.json,.txt"`.
- Table: real `table` with `caption` (sr-only if the heading says it), `th scope`, rows divided by rule, numbers right aligned. Sortable header = button, `aria-sort`.
- Drawer (person): right, 480px; full screen <640. `dialog` element, `showModal()`, close button "Close", Esc, focus returns to the row. Sheet fill, 1px rule, shadow-overlay.
- Modal: native `dialog`, max 480px, h2, actions bottom right (stacked <640), scrim.
- Toast: `role="status"`, bottom centre, one sentence, 6s, pauses on hover/focus. Only for removals and wipe results; never for errors.
- Progress: native `progress` with label and "Cancel" button. Announce via `aria-live="polite"` at file changes only.
- Chart frame: heading, chart, one line "n = {n}. {dates}. What's in here" (link), then `details` "Show as table" holding a `table`. SVG `role="img"` with an `aria-label` that states the finding. No frames, at most one reference line, direct labels, no legend for <=3 series (label line ends).
- Line/bar chart: bars radius sm, fill mark; lines 2px. Missing coverage is a gap with text "no export", never zero. Phones: max 6 x labels.
- Heatmap: CSS grid 7 rows (Mon-Sun) x 24 columns, 2px gap, cells heat-0..5 by class `h0`..`h5` (bins from worker). `role="grid"`, one tab stop, arrows move, readout below (`aria-live`): "{Tuesday}, {9 pm} to {10 pm}: {n} messages". Cell `aria-label` same. Key below: "Fewer" five swatches "More". At 380: transpose to 24 rows x 7 columns. Table alternative: hours x days.
- Finding card (signature): `ol` of `li` > `h2` > `button aria-expanded aria-controls`, sentence as button text, Literata xl (lg narrow). Collapsed: rule between items. Open: sheet fill, 1px rule, radius lg; chart left, `dl` right (Sample, Dates, Counted as, Sources -> link to What's in here); stacked <1024. One open at a time; the strongest is open on arrival. Height via `grid-template-rows 0fr->1fr`, duration-base. Keys (only while the list has focus): j/Down next, k/Up previous, Enter/Space toggle, Esc close.

## Screens
State words: L = loading, E = not enough data, X = error, OK = success. Global X (worker crashed): "Reading stopped unexpectedly. Your files were not changed." button "Start again". Global L after import: skeleton-free text "Working it out".

### Start
Centered column 640px; 380 full width.
h1 "See your own habits in your Meta exports"
p "Drop in your Facebook, Instagram or WhatsApp export. It is read in this browser tab and never uploaded."
Drop zone: "Drop ZIP, JSON or WhatsApp text files here", button "Choose files". Below: button "Try it with sample data".
h2 "Get your files" with three `details`:
- "Facebook and Instagram": "Accounts Center, Your information and permissions, Export your information. Choose JSON and All time. The download link expires after 4 days."
- "Encrypted Messenger chats are a separate download": "The main Facebook export leaves out most recent personal chats. In Messenger, open Privacy & safety, End-to-end encrypted chats, Message storage, Download secure storage data. Without it, chats can look like they stopped in 2023." Open by default.
- "WhatsApp": "On your phone, open a chat and export it. Do this once for each chat you want."
L: progress overlay. X: "{file} could not be read. {reason}" reasons: "It is an HTML export. Request it again and choose JSON." / "It is not a ZIP, JSON or WhatsApp text file." / "The file is damaged or incomplete." / "Nothing in it is data this app reads." Other files continue. OK: go to Tells. After wipe: toast "Everything was wiped. Your original files are untouched."

### Your tells
h1 "Your tells". Finding list (5-8, ranked). 1440: as mockup. 380: chart full width, dl below.
Sentence templates: "You usually text {name} first: {p}% of {n} conversations since {year}." | "You answer {name} in about {t}. {name} takes about {t2}." | "Meta still lists {topic} among your interests. Since {year} you've been liking {topic2}." | "In {year} your chat with {name} moved from {app} to {app2}, then to {app3}." | "You and {name} last spoke in {month year}. Your data runs to {month year}." | "From {month} to {month year}, {p}% of your messages went out between midnight and 5 am. The rest of that year, {p2}%."
E (0): "Nothing stands out yet. Findings need at least a few months of messages. A Facebook, Instagram or WhatsApp export adds them." button "Add files". With 1-4 show them and "More appear with more data."
X: per global. OK: list.

### Rhythm
h1 "Rhythm". Order: heatmap; "Late nights by year" bars ({p}% midnight to 5 am); "Longest quiet stretches" table (From, To, Days); "When the pattern shifted" list of sentences ("In {month year} your busiest hour moved from {h} to {h2}."). Toolbar: "Timezone: {tz}" button opening picker; note "Times use {tz}. Travel shifts the hours." App filter: radio group All apps / Messenger / Instagram / WhatsApp (only those present).
380: transposed heatmap, sections stacked.
E: "No message times yet. Add a Facebook, Instagram or WhatsApp export." Shifts empty: "No lasting shift found in this range." L: "Recounting for {tz}". X: global.

### People
h1 "People". Tabs-as-radio "One-to-one" / "Groups". Table: Name, Messages, You start, Your reply, Their reply, Last message; sort by Messages. Below, "Changes over time": "Quieter lately" and "Came back", each a list of sentences, only where coverage continues. Row name is a button opening the drawer. Reply cells under 20 replies: "too few" with `title`-free sr text "fewer than 20 replies".
380: table becomes list rows (name, messages, last message); other figures in drawer.
Drawer: h2 {name}; app(s); "Messages per month" line by app; "Who starts" bars by year; "Median reply time" two bars (You, {name}); dates and definition; "Match with another name" link when the worker has a suggestion.
E: "No one-to-one chats found. Add a Messenger or Instagram export, the encrypted chats download, or a WhatsApp chat." Groups E: "No group chats in these files." Coverage note: "Your {app} export ends in {month year}, so later months are unknown, not quiet."
Keys: arrows/j/k move rows when the table has focus, Enter opens, Esc closes.

### Where you talk
h1 "Where you talk". One row per person (top 8): a horizontal band per year split by app share (CSS widths via style: variables), app name written inside segments >=56px, otherwise in the table. Sentence above each when it moved: "{name}: {app} until {month year}, then {app2}." 380: person heading, years stacked.
Hatched/empty segment text "no export" where coverage differs; shares compare only overlapping dates, stated: "Compared over {dates}, when all these exports have data."
E (one app): "Only {app} is loaded, so there is nothing to compare. Add Instagram, Messenger's encrypted chats or a WhatsApp chat." L/X global. Table: Person, Year, Messenger, Instagram, WhatsApp.

### According to Meta (make this memorable)
h1 "You, according to Meta". Lead sentence, large serif: "Meta lists {n} interests for you. {m} match something you liked or followed."
Ledger, two columns with a centre rule: left head "Meta's guess", right head "What you did". Each row: guess in Literata xl; right side a specific sentence.
- Match: "You liked {k} {topic} posts, the last in {month year}."
- Stale: "Your last {topic} like was {month year}. Since then: {k} {topic2} likes." The guess gets a line-through? No. Instead the date prints beside it in accent: "last seen {month year}". Stale rows first.
- Miss: "Nothing you liked or followed mentions this."
Then h2 "Things you like that Meta's list leaves out": sentence list. h2 "Advertisers with your information": count sentence "{n} advertisers. {k} are pages you follow.", search field "Search advertisers", paged table (Advertiser, Followed by you). Note once: "Matching is by name and keyword, so some pairs will be missed."
Filter radios: All, Stale, Matches, Misses. 380: each row stacks, guess then "What you did" line (column heads become sr-only text per row).
E no guesses: "These files do not include Meta's guesses. A Facebook or Instagram export adds them (ads information)." E no activity: "Meta's list is here, but no likes or follows to compare it with. An Instagram or Facebook export with your likes adds them." L/X global. The ledger is itself a table (`th`: guess).

### Watching
h1 "Watching and taking part". Lead: "For each {k} things you watched or viewed, you liked, commented, posted or sent {j}." Only over view coverage: "View data covers {dates} only." Horizontal bars: Viewed, Liked, Commented, Posted, Messages sent, with counts. Table alternative. 380 same.
E: "No view data. An Instagram export includes posts, videos and ads you viewed, often only for recent weeks."

### Your voice
h1 "Your voice". Lead: "Your typical message is {n} characters." Sections: "Length by app" bars; "Emoji you use most" (list of emoji with count and name in sr text); "Words you use most" (only words sent >=5 times; plain list with counts, no cloud); "Questions" ("{p}% of your messages end with a question mark."); "Several in a row" ("You send two or more messages before a reply in {p}% of turns.") by app. "Counted from your messages only."
380 stacked. E: "None of your own messages are here. Add an export with chats, and check you picked the right name for WhatsApp." Words E: "No word has been sent 5 times or more."

### What's in here
h1 "What's in here". "Coverage": one row per source on a shared year axis (bars with start and end months written). Table: Export, Files read, Messages, From, To, button "Remove {export name}". "Skipped": table File type, Why ("Photo or video, not opened", "Message request thread, not read", "Damaged", "Too large when unpacked", "Unrecognized"), Count; "{n} unrecognized WhatsApp lines." Button "Add files". Remove: no confirm, progress "Removing {name} and reading the rest again", toast "{name} was removed."
File missing on disk: toast "{name} is no longer on disk, so it was removed here too."
E cannot occur after import; if all removed, go to Start. 380: each export is a block with its button.

### Call it
h1 "Call it". One question at a time, serif: "Who do you text first most often?" Choices: radio buttons (4). Button "Call it". Reveal: "{You called it. | Not this time.} {finding sentence}" + the finding's chart; button "Next question". After last: "{k} of {n} called." button "Play again". Other questions: "When are you busiest?", "Who do you answer fastest?", "Which app did you use most in {year}?". Nothing saved.
E: "Not enough data for a round. Add a Facebook, Instagram or WhatsApp export." Keys: 1-4 select (only while the group has focus), Enter submit. Reveal in `aria-live="polite"`.

## Overlays
- Progress: h2 "Reading your files"; "{file type}, {i} of {n}"; progress; "{count} messages so far"; button "Cancel". Cancel wipes and returns to Start: "Import cancelled. Nothing was kept."
- Which one is you (modal, WhatsApp): h2 "Which one is you?"; radios of participant names across chats; primary "That's me"; secondary "Skip this chat". Not affected by Hide names (needs real names). X: none selected -> "Pick a name or skip this chat."
- Date order (modal): h2 "Is the day or the month first?"; "{raw date} in this chat could be either."; radios "{3 January 2025} (day first)", "{1 March 2025} (month first)"; button "Use this order".
- Timezone picker (modal): h2 "Timezone"; labelled search input + `select size=8` of IANA zones; default browser zone; note "Travel shifts the hours."; "Use timezone" / "Cancel".
- People match (modal, from People): h2 "Same person?"; "{name A} on {app} and {name B} on {app2}"; each with message count and date range; buttons "Same person" / "Keep separate". Never automatic. A confirmed pair shows "Undo match" in the drawer.

## Accessibility checklist
AA contrast verified for tokens (instagram color is for marks, not text). Color never alone: app names written. Targets >=24px. Focus visible. Reduced motion zeroes durations. Zoom 200% uses the narrow layout. `lang="en"`; message words may be any script: wrap in `bdi`.
