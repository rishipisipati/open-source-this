# Design spec: Church of Zero Memory

Tokens: `web/src/tokens.css` (names unchanged; new: `--u-aura-*`, `--font-display`, `--radius-pill`, `--dur-*`, `--ease-breath`, `text-3xl/4xl`).
Mockup: `design/mockup-call.html` + `mockup-call-dark.png` / `-light.png`. Dark is primary; light is parchment. Both are first class.

## 1. Brand in brief
- **Idea**: a chapel at night with one candle. Near-black warm violet ground, parchment ink, a single ember accent. Ember is used for: the Vessel, primary action, focus-adjacent selection, never for decoration elsewhere. Success/warn/danger use ok/warn/danger tokens, not ember.
- **Type**: Fraunces (display: h1, h2, persona names, live captions of the agent, wipe receipt headline); Instrument Sans (UI); JetBrains Mono (`.num`: counts, bytes, latency, kbd). Body base stays 13px dense UI; agent captions use `text-lg` serif.
- **Voice**: calm, a little liturgical, wry, always literal about what happens. Say "forget", "wipe", "vessel", "vow". Never cute, no exclamation marks, no emoji, no "oops". Errors say what failed and what to do.
- **Motion principles**: (1) motion shows state, never decorates; (2) one slow "breath" (4 s, `--ease-breath`) is the only ambient motion, and only on the Vessel; (3) UI transitions 120-200 ms (`--dur-fast/base`), no bounce; (4) the only theatrical moment is Absolution (2.4 s). **prefers-reduced-motion**: no ambient breath, no rotation, no particles; state changes become instant cross-fades <= 120 ms or none; the Vessel keeps conveying state by shape/brightness/label (see 3.4); Absolution becomes a static receipt shown 4 s then fades. Never rely on motion alone: every state has text.
- **Shape**: radius `md` for controls, `lg` for cards, `pill` for chips and call buttons. Hairline `line` borders, shadows only on Drawer/Modal/Toast.

## 2. Components (existing APIs, variants only)
- **Button**: `primary` (ember) one per view; `secondary` default; `ghost` toolbar; `danger` for Delete and Hang up. Call buttons use `size="md"` plus class `rounded-pill h-11 px-5` and a trailing `<Kbd>`. Loading uses `loading`, label unchanged.
- **Input / Select**: label above, helper below in ink-3, error replaces helper in danger with `aria-describedby` + `aria-invalid`. Range inputs (temperature, expressiveness) show value in `.num` on the right.
- **Table**: Personas and Voices lists. Row = roving tabindex (`rowNav`), Enter opens drawer, name cell in `font-display text-base`. Badge `accent` for built-in, `neutral` for cloned.
- **Drawer** (editors): right, 480 px, Esc closes, focus trapped, returns focus to the invoking row. Footer: Save (primary), Cancel (ghost), Delete (danger, left). Unsaved changes: ConfirmDialog "Discard changes?" / "Keep editing" / "Discard".
- **Modal / ConfirmDialog**: destructive confirms name the thing: "Delete Sister Lethe?" body "This removes the persona and its settings. Calls are never stored, so nothing else is affected." Buttons "Keep" and "Delete".
- **Nav (TopBar)**: Logo (replace glyph by Vessel mark: ring + ember disc + dark slit, see mockup), five links, each shows `g x` Kbd on hover/focus only. Active = `surface-3` pill. Engine mode chip at right ("Local · Ollama" or "Sim · no models").
- **Toast**: bottom-left, 5 s, polite live region; errors persist until dismissed. Copy examples: "Vessel saved." "Voice removed." "Could not reach Ollama. Check that it is running."
- **Kbd, Badge, Skeleton, EmptyState, ErrorState**: as is. EmptyState title uses display font and a dim Vessel mark (static, 56 px).
- **Focus**: `--u-focus` 2 px outline, offset 2, on every interactive element, including the persona radio cards and the Vessel stage (which is not focusable).

## 3. The Vessel (signature avatar)
### 3.1 Concept
Abstract, non-human: a lit sphere (an ember in a vessel) inside three thin rings, with a horizontal **aperture** (a dark ellipse, the "mouth") that opens with speech. It listens with rings, speaks with the aperture. No eyes, no face.

### 3.2 Implementation
- **Inline SVG, one component** `Vessel.svelte`; props: `state: 'idle'|'connecting'|'listening'|'thinking'|'speaking'|'interrupted'|'wiping'`, `level: number (0..1)`, `size?: number (default 380)`, `label: string` (persona name), `hue?: 'ember'|'listen'` (internal). Geometry (viewBox 400): halo r198, ring A r186 dotted, ring B r164 dashed, ring C r140 solid, body r112, aperture ellipse rx 52, ry 22 at (200,214), see mockup SVG for exact markup. Colors only from `--u-aura-*`.
- **Why SVG not canvas**: crisp at any DPR, theme tokens resolve live, trivial a11y, and only 3 properties animate. Do not re-render the SVG per frame: one `requestAnimationFrame` loop smooths `level` (attack 40 ms, release 160 ms) and writes CSS vars `--v-level`, `--v-t` on the root `<svg>`; all motion is CSS `transform`/`opacity` using them. Loop runs only while state is not `idle` and the tab is visible.
- `level` source: `listening` = mic RMS (AnalyserNode on the capture stream, normalized with a soft knee, noise floor 0.02); `speaking` = RMS of the playback AnalyserNode (output amplitude); other states ignore it.

### 3.3 States
| State | Looks | Motion (normal) | Text (aria-live, polite) |
|---|---|---|---|
| idle | Dim: body 55% brightness, rings 35% opacity, aperture a thin slit (ry 2) | Breath: body scale 1.00-1.015 over 4 s | "Brother Null is waiting." |
| connecting | Rings drawn in: ring C then B then A fade up in sequence; body 70% | Ring B rotates slowly (40 s/turn); a single ember spark circles ring C | "Calling Brother Null..." |
| listening | Cool tint (`--u-aura-listen`) bleeds into ring C and halo; body full; aperture slit with small ry | Ring C radius scales 1 + 0.05*level; halo opacity 0.3 + 0.5*level; breath continues | "Listening." |
| thinking | Amber-gold (`--u-aura-think`) ring B; aperture closed (ry 1) | Ring B dash offset travels 1.6 s loop; body brightness pulses 0.85-1 at 1.2 s | "Thinking." |
| speaking | Full ember; halo warm; aperture lip glows | Aperture ry = 4 + 26*level (clamped, eased), rx 50 + 8*level; rings A/C scale 1 + 0.04*level; body scale 1 + 0.015*level | "Brother Null is speaking. You can interrupt." |
| interrupted | Instant: aperture snaps shut, halo flash 120 ms then falls to listening look | One 160 ms inward ring ripple, then listening | "Interrupted. Listening." (500 ms, then state moves on) |
| wiping | Colors desaturate toward `--u-aura-wipe`; detail removed ring by ring (A, B, C), body shrinks to a point | See Absolution (4) | "Wiping this call." |

### 3.4 Reduced motion and no-JS-motion fallback
No breath, rotation, ripple, or ring scaling. Level still maps to **aperture height and halo opacity** with a 120 ms ease, because that is information, not decoration; if the user also disables it in app settings (not v1), aperture is static open. States remain distinguishable by tint, ring set (idle 1, listening 2 tinted, thinking dashed ring B, speaking all three) and the text line. Connecting shows rings appearing statically one at a time (3 steps at 300 ms).

### 3.5 ARIA
Root `<svg role="img" aria-label="Brother Null, speaking">` (label updates on state change). A separate visually shown status line under the name is `role="status"` (the "Text" column). Level is never announced. Captions region: `role="log" aria-live="off"` plus a polite status "New reply" once per agent turn, so screen reader users can read captions on demand (key `C` focuses captions). Decorative sparks `aria-hidden`.

## 4. Absolution (wipe receipt moment)
Triggered by the final WS message (wipe receipt, counts only) after hang-up, tab-close-return, or server idle timeout (copy differs). Total 2.4 s, then 4 s hold, then dissolve. Full stage overlay inside the Call screen (not a modal; Esc or any key skips to the hold; focus moves to the receipt heading).
1. 0-0.8 s: Vessel enters `wiping` (rings vanish A, B, C; body contracts to a point). Captions fade out and are cleared from state at 0.0 s (not at the end).
2. 0.8-1.6 s: Headline appears (Fraunces `text-4xl`): **"Forgotten."** Subline: "Brother Null has let go of this call."
3. 1.6-2.4 s: Receipt rows type in, `.num`, one per 100 ms, as a `<dl>`:
   - Call lasted `04 m 38 s` / Turns `6` / Audio zeroed `3.2 MB` / Context dropped `812 tokens` / Model cache unloaded `yes` (or `no (kept by setting)`).
   Footer: "Counts only. The server kept no words, no audio, no log."
4. Hold 4 s (pause on hover/focus), then the whole receipt dissolves (opacity to 0 over 600 ms, 4 px blur), the receipt is removed from state, and the Call screen returns to idle. Button "Call again" (primary) appears with the receipt and stays.
Variants: idle timeout headline "Hung up for you." sub "No one spoke for 5 minutes."; network drop "The line went quiet." sub "The connection ended. The server wiped the call anyway."; receipt missing (socket died before it arrived): "Forgotten, we expect." sub "The receipt did not arrive. The server wipes on disconnect either way; check The Vow." with link.
Reduced motion: no animation; receipt appears at once, stays 6 s, fades 120 ms. Screen readers: whole receipt is `role="status"` read once: "Forgotten. Call lasted 4 minutes 38 seconds, 6 turns, 3.2 megabytes of audio zeroed, 812 context tokens dropped, model cache unloaded."

## 5. Screens
Global: `g c` Call, `g p` Personas, `g v` Voices, `g w` The Vow, `g e` Engines (route keys). `?` opens a shortcuts Modal. 1440 px layouts use 3-column Call and max-width 1100 px content elsewhere; all views work at 390 px.

### 5.1 Sign-in
Purpose: enter. Layout: centered 380 px card on bg, Logo above, display line "Enter, and be forgotten." sub "Calls here leave nothing behind." Fields Email, Password, primary "Sign in".
- Empty: submit disabled until both filled. Loading: button `loading`, fields readonly. Error (401): "That email and password do not match. Try again." (field-level none; `role="alert"` above button). Rate limited (429): "Too many attempts. Wait a minute and try again." Success: redirect to `?next=` or Call, no toast.
- Keys: Enter submits. Autofocus Email. ARIA: form `aria-labelledby` the h1.

### 5.2 Call (signature)
Purpose: pick a vessel, talk, hang up, be forgotten. Desktop (see mockup): left 288 px persona radiogroup (cards with mini orb, name, tagline); center stage: chips (timer, "Reply 0.84 s" latency), h1 persona name, status line, Vessel 380 px, captions (you: ink-3 14 px; agent: serif 21 px, spoken part ink, not-yet-spoken ink-3), controls; right 296 px "This call" facts (voice, model, turns, "Held in server RAM", context bar) and the amnesia reminder. **Phone 390**: single column; persona picker becomes a Select above the Vessel (disabled in-call); Vessel 260 px; facts column collapses into a `<details>` "This call"; controls become a sticky bottom bar of three 56 px round buttons (mic, hang up, talk) with labels beneath; captions max 4 lines, scrollable, 18 px.
- **Idle/empty (no personas)**: EmptyState "No vessels yet" / "Create a persona to have someone to talk to." / button "Create a vessel" (goes to Personas drawer).
- **Idle (ready)**: Vessel idle, primary "Call Brother Null" `Enter`. Hint: "Your browser will ask for the microphone."
- **Loading (connecting)**: Vessel connecting; button replaced by "Calling..." (disabled) + "Cancel `Esc`". Status "Calling Brother Null...".
- **Mic denied error**: ErrorState inline "Microphone blocked." / "Allow the microphone for this site in your browser settings, then call again." / "Try again". Server unreachable: "Could not reach the server." / "Check that the Church is running, then call again." Engine down (WS error from API): "The voice engine is not answering." / "Open Engines to see what is down." with link. Another call active: "A call is already open in another tab." / "Close it, or hang up there, then call again."
- **Active (success)**: states per 3.3. Latency chip shows last turn's time from end of speech to first audio; > 2 s turns it warn-colored. Controls: Mute (toggle, `aria-pressed`), "Hang up and forget" (danger), "Hold to talk" (push-to-talk). Muted: mic icon slashed, chip "Muted", Vessel stays listening-dim.
- **Ended**: Absolution (section 4).
- Keys: Enter call (when idle, focus not in a field), Esc hang up (or cancel connecting; with Absolution skip), M mute, hold Space push-to-talk (release sends end of turn; ignored when focus is on a button/field; announce "Talking" while held), C focus captions, 1-4 pick vessel while idle. Barge-in needs no key: speaking over the agent interrupts it.
- ARIA: persona list `role="radiogroup"`; stage `aria-label="Call in progress"`; the timer is not live. Tab order: personas, Call/Mute/Hang up/Talk, captions. On call start focus moves to Hang up; after receipt, to "Call again".

### 5.3 Personas
Purpose: edit who you talk to. Layout: header (h1 "Personas", "New vessel" primary), Table columns Name (+tagline), Model, Voice, Expressiveness (`.num`), actions (Test call ghost, Edit). Drawer editor fields: Name, Greeting (what it says first), System prompt (textarea 10 rows, mono 13 px, counter), Model (Select from Ollama tags), Temperature (0-2, step 0.1), Voice (Select, plus "Preview"), Expressiveness (0-1 range).
- Empty: "No vessels yet" / "A vessel is a name, a voice and a way of speaking. Make the first one." / "New vessel".
- Loading: SkeletonRows (5). Error: "Could not load vessels." / "The list did not arrive. Try again." / "Try again".
- Success: toast "Vessel saved." / "Vessel deleted." Validation: "Give this vessel a name." "Choose a model. Is Ollama running?" (when tags list empty, Select shows "No models found. Pull one with ollama pull, then reload.")
- Keys: `n` new, Enter open row, `t` test call on row, Esc closes drawer, Ctrl/Cmd+S saves. ARIA: Table has caption "Personas"; drawer `aria-labelledby`; range inputs have visible value and `aria-valuetext`.

### 5.4 Voices
Purpose: presets and cloned voices. Layout: h1, upload zone (full width, 140 px) above Table (Name, Kind badge Built-in/Cloned, Settings summary, actions Preview, Rename, Delete). Preview plays "I will not remember this." in that voice (one sentence, fixed).
- **Upload zone states**: *idle* dashed `line-strong` border, "Drop a clip here, or choose a file" / "wav, mp3, m4a, ogg or webm, 5 to 60 seconds, up to 10 MB." / button "Choose file". *dragover* solid ember border, `accent-soft` fill, "Release to add this voice". *uploading* progress bar + "Reading the clip..." (Cancel). *rejected* danger border, one of: "That file is not audio we can read. Use wav, mp3, m4a, ogg or webm." / "That clip is 3 s. Use 5 to 60 seconds." / "That file is 14 MB. The limit is 10 MB." *success* ok border 2 s, toast "Voice added. Name it below." and the new row enters rename mode. Keyboard: zone is a button (Enter/Space opens file picker); drag is an enhancement only.
- **Watermark note** (always visible under the zone, ink-2): "Cloned speech carries an inaudible watermark. It stays on and cannot be turned off." Info icon with `aria-describedby`.
- Also under zone: "The clip is not kept. Only a conditioning blob is stored, and it cannot be played back."
- Empty (no clones): the zone plus Table shows only presets (never fully empty). Loading: SkeletonRows. Error: "Could not load voices." / "Try again." Delete confirm: "Delete Warm clone?" "Personas using it fall back to Warm."
- Keys: `u` opens file picker, F2 rename row, Delete asks to delete, Enter preview. Preview button is a toggle (`aria-pressed`), label "Stop" while playing. Status line announces "Playing preview".

### 5.5 The Vow
Purpose: prove it. Layout: h1 "The Vow", display sub "This server keeps no memory of your calls. Here is the evidence." Four panels in 2x2 (1 column on phone): (a) **Right now**: active calls `0`, bytes resident per call (list, `.num`, polls every 2 s, "no content, bytes only"); (b) **Where it could live**: table allowlist: users, sessions, personas, voices with a check "Matches the allowlist. No table can hold a conversation." (c) **Logs**: policy text "Event counts only. No utterances, no audio, no names of what was said." and a state "Last verified at startup"; (d) **Forgotten since boot**: count `N calls wiped` (count only, never receipts).
- Empty (no calls): "No call is open. The server holds nothing." Loading: Skeleton panels. Error: "Could not read the server's state." / "Try again." Success: live; a call opening adds a row with bytes counting up; nothing else.
- Keys: `r` refresh. ARIA: panels are `section` with headings; the live list `aria-live="off"` (updates are not announced), "Refresh" button announces "Updated".

### 5.6 Engines
Purpose: say what is running. Layout: Segmented mode control (Local | Sim) with consequence text; three status cards: Ollama (reachable, model list with sizes), Voice engine (STT and TTS health), Latency probe (button "Run a test", result `.num` per stage: listen, think, speak).
- Sim mode banner: "Sim mode. Replies are scripted and no models are used." Local, all good: ok Badge "Ready".
- Empty (no models): "No models found" / "Pull one with ollama pull llama3.1, then refresh." Loading: Spinner + "Checking engines...". Error per card: "Ollama is not answering at http://localhost:11434. Start it, then refresh." / "The voice engine is not answering. Start it, then refresh." Probe success: "First audio in 0.84 s" with the stage bars.
- Keys: `r` refresh, `p` run probe. ARIA: status Badges have text, not color alone; probe result `role="status"`.

## 6. Accessibility checklist
Contrast: all text pairs >= 4.5:1 (script results in status). Focus visible everywhere; all actions reachable without a pointer; shortcuts ignored while typing in fields, and never single-letter in fields. 44 px min touch target on phone. Headings: one h1 per screen. Light and dark checked with axe in e2e SCREENS. Color is never the only signal (Vessel states have text; Badges have text).
