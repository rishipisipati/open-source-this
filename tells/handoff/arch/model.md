# Normalized model, metrics, planted patterns

Code: `crates/core/src/model.rs` (types), `config.rs` (all thresholds), `time.rs`, `ids.rs`. No message text in the model.

## Model
- `ExportInfo{key, source, layout, file_ids, sample, owner_name, first, last}`. Coverage: account-wide sources (Facebook, Instagram, e2ee download) cover `[first, last]` of *any* record in the export; WhatsApp covers each chat's `[first, last]` message only (no export date exists).
- `Person{key, app, name, username, is_owner}`; identity is per **app** (Messenger incl. e2ee, Instagram, WhatsApp). Within an app: exact repaired name (IG: username). Across apps: only user-confirmed matches (union-find over `Choices.matches` confirm pairs).
- `Thread{key, channel, kind 1:1|group, title, participants, export, covered_until, precision, me}`; 1:1 = exactly two participants incl. owner. Groups never feed per-person metrics.
- `Msg` (24 B): `ts` UTC ms, `thread`, `sender`, `len` chars, `words`, `flags` (QUESTION, MEDIA, LINK, UNSENT, CALL, EDITED, HAS_EMOJI, FROM_OWNER, STICKER, REPLY_TO), `emoji` count, `reactions` count. System lines, unsent, calls: kept as flags, excluded from length/voice.
- `Action{ts, kind, source, export, target}` for posts, comments, likes/reactions, story likes/views, post/video/ad views, follows/followers/friends. `target` → `targets[]` (account/page names, topic matching only).
- `Inference{source, export, kind Interest|Advertiser, label}` (prefix "The user might be interested in" stripped).
- `Vocabulary`: owner-only token → per-channel counts. Tokens: lowercase words (letters/digits/apostrophe, 2..24 chars, English stopword list in config) and emoji grapheme clusters.
- `Skip`, `Notice`, `AmbiguousDates`, `FileStats` → "What's in here".

## Metrics (draft for docs/METRICS.md; thresholds named as in config.rs)
- **Activity**: owner's messages + posts + comments + likes/reactions, local tz. Heatmap = activity by weekday×hour.
- **Conversation**: per thread, a new one starts after `new_conversation_gap_s` (6 h) silence. **Initiation** = sender of first message; share shown if ≥ `min_conversations` (30).
- **Reply time**: inside a conversation, when the sender changes, time from the last message of the previous run to the first message of the new run. Median per direction; shown if ≥ `min_replies_per_side` (20) each.
- **Late night**: activity in [23:00, 05:00). Share by year. **Shift**: month share ≥ trailing-12-month median + `shift_min_delta_permille` (80) with ≥ 50 actions; consecutive months merged.
- **Quiet stretch**: ≥ `quiet_min_days` (7) days without activity, inside the union of covered ranges.
- **Closeness**: 1:1 messages both ways per month. **Drift**: 3-month trailing mean < 20% of the prior 12-month mean (≥ 10/month), with the person's sources covering ≥ 3 months after the drop; status month = first month of the low window. **Export ended**: activity stops within 31 days of `covered_until` → never drift. **Return**: ≥ 6 quiet months, then ≥ 50% of old baseline for 3 months.
- **Channel move**: per merged person and month, majority channel (≥ 5 msgs); a move is a change held ≥ 3 months.
- **Meta interests**: label → topic via `config` keyword table (e.g. running: run, running, runner, marathon, 5k, trail; ceramics: ceramic, pottery, clay, kiln, glaze, wheel). Evidence = likes/follows/comments whose target matches. `backed` if evidence in last `stale_after_months` (12) before export end, `stale` if only earlier, `unbacked` if none. **Unlisted**: topic with ≥ 10 evidence in the last 12 months and no matching interest.
- **Watching**: only dates inside view-data range; weekly viewed vs engaged (likes+comments+posts+messages sent).
- **Voice**: owner messages only: median length, emoji share, question share, double-text share (owner message ≥ 10 min after own previous with no reply in between, same conversation), by channel and year; top tokens ≥ 5 sends.
- **Coverage overlap**: comparisons across sources/periods restricted to intersecting covered days (≥ 30).
- **Findings**: candidate per metric with strength (permille); rank desc, tie by id; keep 5..8; none mention a person unless its own threshold passes.

## Sample cast (samplegen must produce; Lisbon tz; 2019-01 .. 2026-11; export date 2026-12-01)
| Person | Where | Planted |
|---|---|---|
| Maya Okafor | Messenger (+ IG `maya.okafor`, unmerged) | Ines starts ~70% of conversations (≥ 200 conv.) |
| Theo Lindqvist | Instagram DM | Ines replies ~4 min, Theo ~45 min (≥ 250 replies each) |
| Alex Rivera | Messenger → e2ee (Jan–Jun 2023) → WhatsApp (Jul 2023→) | channel move during 2023 |
| Priya Raman | Messenger | fades 2023-06 → 0 by 2024-03; FB covers to 2026-12 |
| Sam Kowalski | Messenger | **control**: ~50% initiation, ~13–14 min replies both ways, steady 30/month, lower volume than Maya/Alex |
| Jo Nakamura | WhatsApp iPhone | **trap**: steady until the export ends 2022-09-14 |
| Rafa Moreno | Messenger | optional: quiet 2022–2025-03, returns 2025-04 |
| ~18 others | mixed | background; include Zoë, Søren, Joaquín, Δήμητρα (non-Latin), group "Saturday Long Run" (WA), "Flat 3B" (Messenger) |
Late night: Jan–Mar 2022 owner activity late-night share ~30% vs ~12% baseline. Likes: running pages dominate to 2024, ceramics from 2025-02; Meta interests (FB + IG) list Running, not Ceramics. IG `posts_viewed`/`videos_watched` cover the last 90 days only.

## Tolerances asserted by analysis tests (native, tz Europe/Lisbon via `eu_rule`)
| Pattern | Assertion |
|---|---|
| Maya initiation | finding `initiation` for Maya; share 650..750‰, n ≥ 150 |
| Theo replies | `reply_gap` for Theo; you 180..300 s, them 2 100..3 300 s |
| Alex move | after confirming the FB↔WA match: moves messenger→messenger_e2ee in 2023-01..2023-06 and →whatsapp in 2023-04..2023-12; finding `channel_move`. Unconfirmed: suggestion `same_name`, no merge |
| Priya drift | status `drifted`, statusMonth 2023-10..2024-03; finding `drift` |
| Late night | one shift with from 2021-12..2022-02, to 2022-02..2022-04; finding `late_night_shift` |
| Running→ceramics | Running `stale` with lastEvidence 2024-12..2025-06; ceramics in `unlisted`; findings `meta_stale` + `meta_unlisted` |
| Sam control | no finding has Sam's key; status `steady`; share 430..570‰ |
| Jo trap | status `export_ended`, never `drifted`; no finding with Jo's key |
| Determinism | view JSON identical across 3 runs, across file orders, and for (A+B, remove B) vs (A) |
