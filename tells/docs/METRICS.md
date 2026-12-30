# Metrics

Every number Tells shows, how it is counted, and when it is left out. Thresholds live in one
place, `crates/core/src/config.rs`; the plain-language definitions the app shows next to each
chart are generated from the same values (`config::definitions`), so the text and the maths
cannot drift apart. All maths runs in `crates/core` (Rust, in the worker). The interface only
renders the result.

## General rules

- **Integers out.** Counts are whole numbers, shares are permille (0–1000, rounded half up),
  durations are whole seconds. Medians are the *lower* median of sorted integers. No `ln`,
  `pow` or `exp` anywhere, so native tests and the browser give identical numbers.
- **Deterministic.** The same files with the same choices give byte-identical output, whatever
  order the files were added in. People, chats and exports are sorted by hashed keys; ties are
  broken by key.
- **Timezone.** Times are shown in the chosen timezone (default: the browser's). The browser
  builds the offset table with `Intl`; there is no timezone database in the app. Facebook and
  Instagram store UTC, so changing timezone only regroups them. WhatsApp stores wall-clock time
  without a zone, so a timezone change re-reads WhatsApp files. Travel shifts the hours: the
  app cannot know where you were. In a DST gap or overlap the earlier offset is used.
- **Android WhatsApp is minute-precise.** Android exports have no seconds. Reply medians for a
  person with any Android chat are rounded to the nearest minute, and the app never shows
  seconds for them. A notice in "What's in here" says so.
- **Coverage.** An export covers the time between its first and last record of any kind
  (Facebook, Instagram, the encrypted-chats download). A WhatsApp chat covers only its own first
  to last message, because WhatsApp exports carry no export date. Comparisons only use time
  that every side covers. An export that ends is not a friendship that ended.
- **Overlapping exports** are merged without double counting: for each identical message
  (same app family, chat, sender, time and text hash) the largest number of copies found in any
  one file is kept. Genuine repeats inside one file ("ok", "ok") are kept. Likes, views and
  follows use the same rule with (kind, source, target, time).
- **People across apps** are never merged automatically. Tells suggests pairs
  (`same_name`, `name_matches_username`, `similar_name` = same letters ignoring case, accents
  and punctuation) and merges only pairs you confirm. Messenger and encrypted Messenger are the
  same app and the same account, so the same name there is the same person without asking.
- **WhatsApp "which one is you".** WhatsApp files do not say which participant is you. Until
  you pick, that chat counts for coverage and message totals but not for anything about you
  (activity, starting, replies, voice). Tells suggests the participant named like your
  Facebook/Instagram profile, else the one present in every WhatsApp chat.
- **Behaviour, not diagnosis.** Sentences say what happened ("you replied later at night"),
  never why, and never use mental-health, personality or relationship-quality words.

## Thresholds (config.rs)

| Name | Value | Used by |
|---|---|---|
| `new_conversation_gap_s` | 6 h | conversation split |
| `max_reply_s` | 6 h | reply time (equal to the gap, so every reply is inside a conversation) |
| `min_replies_per_side` | 20 | reply medians |
| `min_conversations` | 30 | initiation share |
| `initiation_finding_permille` | 650 | initiation finding (>= 65 % or <= 35 %) |
| `reply_gap_ratio`, `reply_gap_min_diff_s` | 3×, 10 min | reply-gap finding |
| `double_text_gap_s` | 10 min | double texts |
| `late_night_start_hour`, `late_night_end_hour` | 23, 5 | late night = 23:00–04:59 |
| `shift_min_delta_permille`, `shift_min_month_actions` | 80 (8 points), 50 | pattern shift |
| `quiet_min_days` | 7 | quiet stretches |
| `drift_baseline_months`, `drift_min_baseline_per_month` | 12, 10 | drift baseline |
| `drift_drop_permille`, `drift_window_months` | 200 (20 %), 3 | drift |
| `drift_min_covered_after_months` | 3 | drift needs coverage after the drop |
| `return_min_quiet_months`, `return_recover_permille` | 6, 500 (50 %) | came back |
| `move_min_months`, `move_min_messages` | 3, 5 | channel move |
| `min_overlap_days` | 30 | overlap ranges |
| `short_view_window_days` | 120 | "view data is short" notice |
| `stale_after_months`, `unlisted_min_evidence` | 12, 10 | Meta's guesses |
| `min_token_sends` | 5 | words/emoji that may leave the worker |
| `max_persons`, `max_closeness_persons`, `max_groups`, `max_findings` | 200, 50, 50, 8 | view size caps |

Constants not (yet) in config.rs: the topic keyword table (`metrics/topics.rs`), findings per
kind (2), "Where you talk" people shown (8), advertisers listed (1000), topics charted (8),
"too little data" (< 30 messages), "new" (< 12 months of history), export-ended margin (31 days),
peak-hour finding (>= 500 actions, busiest hour >= 1.5× the hourly mean), voice finding
(>= 200 messages per app, longest median >= 2× shortest), watching finding (>= 200 views,
>= 5 views per action). A proposal to move them into config.rs is in `handoff/arch/changes.md`.

## Rhythm

- **Activity**: messages you sent (not unsent ones) + posts, comments, likes, reactions and
  story likes. Views are not activity.
- **Heatmap**: activity counted by local weekday (Monday first) × hour. Per-app heatmaps use
  messages only (likes have no app channel).
- **Late night by year**: share of the year's activity between 23:00 and 04:59.
- **Quiet stretches**: runs of at least 7 days with no activity between two active days,
  clipped to covered time. The five longest are shown, longest first.
- **Pattern shift**: a month counts when its late-night share is at least 8 points above the
  median of the 12 months before it (only months with >= 50 actions, at least 6 of them), and
  the month itself has >= 50 actions. Consecutive months form one shift, and a shift must last
  at least 3 months (`SHIFT_MIN_MONTHS`): monthly shares are lumpy, and the sample has 1- and
  2-month blips of +10 points that are noise, not a change of habit. The sentence compares
  the shift with the rest of that calendar year (>= 100 actions), else with the 12 months before.

## People (one-to-one chats only)

- **Conversation**: in one chat, a new conversation starts after 6 hours with no message.
  Unsent messages are ignored; calls count.
- **Who starts**: the sender of the first message of each conversation. The share is shown with
  at least 30 conversations.
- **Reply time**: inside a conversation, when the sender changes, the time from the last message
  of the other person's run to the first message of the reply. Median per direction, shown per
  side with at least 20 replies; the finding needs both sides.
- **Closeness**: messages both ways per month, from the first message to the end of coverage,
  with empty months as zero. Volume, not quality.
- **Coverage end for a person**: the latest end of any of their chats' exports, but if one of
  their chats is still active when its export stops (last message within 31 days of its end),
  coverage is cut there: we can't see what happened next in that app.
- **Went quiet (drift)**: for some month *m* with at least 12 earlier months, the 12-month mean
  before *m* is >= 10 messages/month and the mean of months *m..m+2* is below 20 % of it, and
  coverage reaches at least 3 months past *m*. Status month = *m*.
- **Came back**: after a drift, at least 6 months later, a 3-month mean back to >= 50 % of the
  old baseline. Status month = first month back.
- **Export ended**: no drift, the last message is within 31 days of the person's coverage end,
  and that end is more than 31 days before the newest data loaded. Never reported as drift.
- **WhatsApp-only relationships never drift.** WhatsApp exports are per chat and carry no export
  date, so we can't tell "stopped talking" from "exported a while ago" (lead decision). This
  is conservative on purpose: it protects against the Jo trap.
- **Unconfirmed cross-app suggestions block a drift finding.** If a person has a suggested,
  unanswered match whose other side is active after the drop, the drop may be a move to another
  app. The status still says "went quiet" in the table, but no finding is made.
- **New**: under 12 months between first message and coverage end. **Too little data**: < 30
  messages. Otherwise **steady**.
- **Groups**: shown separately (title, app, members, messages, your share when known). Groups
  never feed per-person metrics.

## Where you talk

- Messages per quarter per app, overall (all chats) and per person (merged people included).
- **Move**: per person and month, the app holding most messages (months with >= 5 messages).
  A move is a change of that app that holds for the next 3 counted months. Thin months are
  skipped, not treated as a change.
- Shown only with at least two apps. The overlap range is the time every present app's exports
  cover (>= 30 days), stated on the screen.

## You, according to Meta

- **Guesses**: interest labels from the export's ads information (prefixes such as "The user
  might be interested in" removed), per source. Advertisers are listed with a count.
- **Evidence**: likes, reactions, comments, follows and story likes whose target name matches
  the guess. A label maps to a topic through the keyword table (e.g. running: run, runner,
  marathon, 5k, trail; ceramics: ceramic, pottery, clay, kiln, glaze); labels with no topic are
  matched by their own words (4+ letters). Matching is by name and keyword, so some pairs will
  be missed. The screen says so.
- **Backed**: evidence in the 12 months before that export's end. **Stale**: evidence only
  earlier. **No match**: no evidence at all.
- **Not on Meta's list**: a topic with >= 10 pieces of evidence in the last 12 months of data
  and no guess mapping to it.

## Watching vs taking part

- Only the dates between the first and last view record (posts, videos, ads and stories
  viewed). Instagram usually keeps only recent weeks; a notice appears under 120 days.
- Per week (Monday start): viewed vs took part (likes, reactions, story likes, comments, posts
  and messages you sent). "For every k things you viewed, you took part once" = viewed / took
  part, rounded.

## Your voice (your own messages only)

- Messages you sent, excluding unsent messages and calls. Length = characters; the median skips
  media-only messages (length 0).
- Emoji share: messages with at least one emoji. Questions: messages containing "?".
- Double texts: share of your turns (runs of your messages inside one conversation) in which
  you wrote again at least 10 minutes after your previous message with no reply in between.
- Words and emoji: only tokens you sent at least 5 times ever reach the screen (lowercase
  words of 2–24 letters minus an English stopword list, and emoji). With Hide names on, any word
  that is part of a real name or chat title is dropped. Overlapping exports take the larger
  count per token; parts of one export add up.

## What's in here

Per source: each export's date range and records per month; files read, skipped (with reason
and count), not used, media not opened; overlaps between sources; notices (HTML export, no
encrypted-chats download, WhatsApp may be cut, Android minute precision, message requests and
filtered threads skipped, unrecognised WhatsApp lines, short view window).

## Findings ("Your tells")

Each candidate has a strength 0–1000; the list is sorted by strength, ties by id, at most 2 per
kind and 8 in total. There is no minimum: with little data there may be none ("never pad").
Each finding carries n, its date range, the definition key, and a chart.

| Kind | When | Strength |
|---|---|---|
| initiation | share >= 65 % or <= 35 %, >= 30 conversations | 400 + |share − 50 %| (permille), × n/100 under 100 |
| reply_gap | both medians shown, slower >= 3× faster and >= 10 min apart | 400 + min(450, (ratio×10 − 30) × 5), × n/100 under 100 |
| channel_move | a move and >= 30 messages | 550 + 100 per extra cross-app move + 50 per Messenger↔encrypted Messenger move, max 800; only Messenger→encrypted Messenger: 450 (Meta turned encryption on by default for many chats, so that move may not be yours) |
| drift | status went quiet, not WhatsApp-only, no active pending match | 500 + min(300, baseline/2) |
| return | status came back | 550 |
| late_night_shift | a shift above its comparison | 400 + min(450, 2 × points), × n/150 under 150 |
| meta_stale | a stale guess | 800 |
| meta_unlisted | a topic not on the list | 650 |
| watching | >= 200 views, >= 5 views per action | 450 |
| voice | two apps with >= 200 messages, one median length >= 2× the other | 350 |
| peak_hour | >= 500 actions, busiest hour >= 1.5× the hourly mean | 300 |

A finding names a person only when that person's own metric passed its threshold; the sample's
control (Sam: balanced, steady) and trap (Jo: WhatsApp export ends) must produce none.

## Tolerances checked by tests

`crates/samplegen/tests/patterns.rs` (generated sample through the real parsers, Lisbon time)
and `crates/core/tests/analysis_metrics.rs` (hand-built model) assert:

| Pattern | Assertion |
|---|---|
| Maya | initiation finding; share 650–750 ‰, n >= 150 |
| Theo | reply_gap finding; you 180–300 s, Theo 2,100–3,300 s |
| Alex | suggested `same_name`, not merged until confirmed; then moves Messenger→encrypted Messenger in 2023-01..06 and →WhatsApp in 2023-04..12; channel_move finding |
| Priya | status went quiet, month 2023-07..2024-03 (inside the fade), coverage continues; drift finding |
| Late night | a shift starting 2021-12..2022-02 and ending 2022-02..2022-04; finding |
| Running→ceramics | running guesses stale, last evidence 2024-12..2025-06; ceramics not on the list; both findings |
| Sam (control) | steady, share 430–570 ‰, no finding mentions Sam |
| Jo (trap) | export ended, never went quiet, no finding mentions Jo |
| Determinism | identical JSON across runs, file orders, and "A+B then remove B" vs "A" |

`scripts/check-wasm-native.sh` also checks that the demo view is byte-identical when computed
natively and by the wasm build (no float or libm drift).

## Performance

Measured 2026-12-30 with `scripts/perf.sh` in the build sandbox: **2 vCPU Intel Xeon @ 2.10 GHz
(cloud VM), 7.8 GiB RAM, Linux 6.18**. Not a laptop; these figures are not extrapolated. Input from
`tells-samplegen --messages N`: one Facebook export (N messages in `message_N.json` files) and
one WhatsApp chat (N lines). Timings are wall clock, single-threaded.

| Run | Messages | Parse (scan + parse) | First view (merge, metrics, findings, JSON) | After "which one is you" (re-parse WhatsApp + view) | Hide names (view only) | Peak memory |
|---|---|---|---|---|---|---|
| Native release, N = 500k | 1,000,000 | 1.53 s | 0.48 s | 1.36 s | 0.53 s | 238 MB RSS (VmHWM) |
| Wasm in Node 22, N = 500k | 1,000,000 | 2.83 s | 0.76 s | 1.77 s | — | 220 MiB wasm memory |
| Native release, N = 1M | 2,000,000 | 3.01 s | 1.15 s | 2.85 s | 1.15 s | not recorded |
| Wasm in Node 22, N = 1M | 2,000,000 | 6.58 s | 2.00 s | 3.68 s | — | 438 MiB wasm memory |

So a 1-million-message import takes about 3.6 s of engine time in wasm on this machine, well
under the 30 s target. The browser adds `FileReaderSync` copies (one per ≤ 1 MiB chunk) and the
structured clone of the ~220 KB view; those are not in these numbers. The page stays responsive
because all of this runs in the worker; the main thread only receives throttled progress and
one view per change (checked by the frontend's Playwright tests, not here).

What limits it:
- **One thread.** Parsing and metrics are single-threaded in one worker; wasm has no threads
  without SharedArrayBuffer (which would need COOP/COEP and gains little here).
- **Memory, not time.** Each file's parsed fragment is cached so a choice change only re-parses
  WhatsApp, and the merged model sits next to it: about 220 bytes per message at peak in wasm.
  At ~2M messages that is ~440 MiB, inside wasm's 4 GiB limit but heavy for low-memory devices.
  Dropping the fragment cache would halve it at the cost of full re-parses on "which one is you".
- **WhatsApp re-parse on choices.** Answering "which one is you", a day/month order or changing
  timezone re-reads WhatsApp chats (wall-clock times, owner-only word counts); about 1 s per
  500k lines in wasm.
- **Recompute on toggles** (Hide names, match confirm) is a full metrics pass: ~0.5–1 s at 1M.
