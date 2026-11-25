# 00 — Brief: Hashmark (slug `hashmark`)

An open-source alternative inspired by **sports performance video-analysis software** (the "code window +
timeline" tools pro analysts use). Never use any vendor's name, logo, branding, copy or assets.

## The core experience
A team analyst (football/soccer by default; the model is sport-agnostic) works one **session** (a match or a
practice) like this:
1. **Load footage.** Upload a video file — or pick the built-in **match simulator**: a deterministic 2D
   top-down match (22 players + ball) rendered on a canvas from positions the API computes. The simulator is
   how the demo works without any licensed footage, and doubles as a training ground for new analysts.
2. **Code live.** While the footage plays, the analyst hits buttons in a **code window** (or their hotkeys):
   each button creates an **instance** on the timeline — a time window `[t - lead, t + lag]` for "instance"
   buttons, or start/stop for "toggle" buttons (e.g. Possession Home). **Label** buttons (Left/Centre/Right,
   Player #9, Outcome: On target) attach to the most recent instance.
3. **Trim on the timeline.** Every code is a lane; instances are bars. Drag a bar edge to trim, click to
   play it, Delete to remove. Toggle codes in the same exclusive group never overlap (server enforces).
4. **Analyze.** A **matrix** of codes × labels (counts and total duration); every cell clicks through to its
   instances. A **sorter** query (code AND/OR/NOT label, time range, period) narrows instances.
5. **Present.** Build **playlists** of clips from instances, reorder by drag, add **telestration** (arrows,
   circles, lines, text) on a paused frame of a clip, then play the playlist back full-screen for the team.

## What people pay for
Fast live coding under time pressure, a trustworthy timeline, the stats matrix, and playlists for coaches —
priced per seat on a desktop app, with footage locked into a vendor cloud.

## Why Hashmark is better (put these in the README)
1. **Yours, in the browser.** Self-hosted, footage stays on your disk, no per-seat desktop licence; any
   laptop on the team network can code or review.
2. **Explainable numbers.** Every matrix cell and sorter result links to the exact instances behind it, and
   the sorter shows its query in plain words ("Shot AND Right AND NOT Blocked, 2nd half").
3. **Practice mode with ground truth.** The simulator knows what really happened. "Check my coding" scores the
   analyst's instances against the true events (matched within a tolerance → precision, recall, mean offset)
   — a way to train new analysts nobody else offers.

## SCOPE BOX (hard caps)
- ≤ 40 API endpoints in total including the template's auth endpoints — only what the screens need.
- 5 screens + sign-in:
  1. **Sessions** — library list (sim or video, date, opponent, instance count), New session (upload or sim).
  2. **Code** (SIGNATURE) — player (video or sim canvas) + code-window button grid with hotkeys + live
     multi-lane timeline with drag-to-trim, playhead scrubbing, J/K/L transport, keyboard-first throughout.
  3. **Analyze** — matrix (codes × label groups), sorter builder, instance list, click-to-play, practice
     score panel for sim sessions.
  4. **Playlists** — list + editor: ordered clips (drag reorder), telestration editor on a frame, playback.
  5. **Code windows** — template editor: buttons (name, kind instance/toggle/label, hotkey, colour token,
     lead/lag seconds, exclusive group), label groups.
- ONE signature interaction: the live coding timeline (hotkeys create bars while footage plays; drag edges
  to trim; server normalises and returns the authoritative instance; debounce trims ~150 ms).
- Realistic seed: a demo admin; 1 football code window (~12 instance/toggle buttons, 3 label groups);
  3 sessions (2 simulated matches with ~250 coded instances each — deliberately imperfect, so the practice
  score is interesting — and 1 simulated practice drill with none); 2 playlists with telestration.
- Domain logic lives in ONE place: the Rust API (`api/src/domain/`): instance windowing (lead/lag, clamp to
  footage duration), toggle exclusivity, label attachment, matrix aggregation, sorter query evaluation,
  match simulator (deterministic from a seed: positions at 10 Hz for any time window + true event list),
  practice scoring. The frontend renders and calls the API; it never re-implements these in TypeScript.
- Video: multipart upload streamed to a configured media dir (size cap from env), served with HTTP Range
  support (tower-http ServeFile/ServeDir) so seeking works; duration is provided by the client after
  metadata loads (no ffmpeg dependency).
- Numbers: times as integer milliseconds everywhere.

## OUT of scope
Imports/exports (XML/CSV/video rendering of playlists), transcoding, multi-angle sync, live capture from
cameras, sharing links/external viewers, comments, user/admin management, multi-tenancy, teams/rosters as
entities (player labels are just labels), mobile layout beyond "usable", AI auto-tagging.

## Name & tone
**Hashmark** — the marks on a field, and the marks an analyst makes on the timeline. Dark-first "analysis
suite" look (footage reads best on dark), crisp and dense, but with a full light theme. Distinctive,
keyboard-first, good empty states ("No instances yet — press a hotkey while the footage plays").
