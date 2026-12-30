# Contract changes and lead decisions

## 2026-12-29 — lead decisions on disagreements.md (frozen)
- Design: direction A "Field notebook" chosen. B kept in docs/design/ for Rishi.
- Marker test: plant message-text markers only in messages sent < 5 times by the owner, and in other people's messages; name markers are allowed on the main thread while loaded and checked only after wipe. Document in PRIVACY.md.
- File.name on the main thread: allowed (required to hold File handles). The UI never renders File.name; "What's in here" uses worker-provided labels. Handles dropped on wipe. Document as a limit in PRIVACY.md.
- Findings: show 0–8, never pad. Empty state explains which export would add more.
- Encrypted Messenger ↔ Messenger link by exact name: accepted (same app, same account). Cross-APP links remain suggestion + confirm only.
- WhatsApp-only relationships never reported as drifting: accepted (conservative; protects the Jo trap). Say so in METRICS.md.
- Perf: report sandbox figures (2 vCPU) honestly; don't extrapolate.
- Everything else in disagreements.md: take Arch's proposed fix.

## PROPOSED (analysis)
- config.rs: add `topics: &'static [(&str, &[&str])]` (now `metrics/topics.rs::TOPICS`) and the small constants listed in docs/METRICS.md "Constants not (yet) in config.rs" (findings per kind 2, where-people 8, too-little-data 30 msgs, new < 12 months, export-ended margin 31 days, peak/voice/watching finding floors). Local consts meanwhile.
- Hide names vs design spec: design says the "Which one is you?" modal is not affected by Hide names; ADR §1 says no real names cross when hidden. Implemented per ADR (prompt participant names are fake while hidden). Suggest the UI tells the user to turn Hide names off to answer.
- view.rs `Advertisers` has no "followed by you" flag, so the design's "{k} are pages you follow" column can't be filled. Proposal: `Advertisers { count, followed: u32, names, followed_names: Vec<String> }`. Not implemented.
- `Engine` gained `set_hide_names(on)` (convenience over `set_choices`); protocol unchanged.
- model.md tolerance: Priya statusMonth 2023-10..2024-03 -> 2023-07..2024-03. The sample's fade (2023-06 -> 0) drops below 20 % of baseline in 2023-09; any month inside the fade is a correct "went quiet" month.
- Pattern shift must last >= 3 consecutive months (`SHIFT_MIN_MONTHS`, local const): the sample has 1-month (2021-06) and 2-month (2023-02..03) blips that are noise.

## PROPOSED (ingest)
- config.rs: add `STOPWORDS` (model.md says "stopword list in config"); now `parse::text::STOPWORDS`, local const meanwhile.
- Session grouping (analysis): split ZIPs carry the profile in one part only, so the other part's `scan.owner_name` is None. Group by (source, stem) and treat a None owner as matching. Sample: `fb-split` (stem `facebook-inesduarte-2026-12-01-split`).
- WhatsApp owner: the parser never sets `Person.is_owner` for WhatsApp; the answer to "Which one is you?" sets `Thread.me` and `FROM_OWNER` on that chat's messages (and feeds vocabulary). WA fragments depend on `choices.me`, `choices.dateOrder` and tz: re-parse WA files when any of them change. Suggested "me" for the prompt (view_build): the participant equal to a FB/IG owner name, else in 1:1 the participant whose name != thread title.
- Ambiguous WhatsApp dates: the thread is created (for the prompt label) with no messages until `dateOrder` is answered; `AmbiguousDates.answer` echoes the choice.
- Priya: keep the current fade (analysis already widened the tolerance). If the lead prefers model.md's 2023-10..2024-03, ingest can slow the fade (35→2 msgs/month over 2023-06..2024-02) — one edit in samplegen `world.rs`.

## 2026-12-30 — lead decisions on the proposals above
- APPROVED: topics/constants and STOPWORDS move to config.rs (review lane or a later pass may do the move; local consts acceptable for this run).
- APPROVED: Priya tolerance 2023-07..2024-03; SHIFT_MIN_MONTHS = 3; session groups split exports by (source, stem) with None owner matching (already tested).
- APPROVED: Hide names applies to the "Which one is you?" prompt too (fake names, stable). UI adds one line in that overlay: "Names are hidden. Turn off Hide names to see real names."
- DECLINED for this run: Advertisers "followed" flag. The UI omits the "{k} are pages you follow" column; listed as a follow-up for Rishi.
- Engine.set_hide_names: accepted (convenience; protocol unchanged).

## PROPOSED (frontend)
- protocol.md lifecycle step 4 says the worker coalesces queued settings into one view; messages.md/protocol.md also say every state-changing request yields exactly one view. Implemented the latter (no coalescing) so main can match views to requests; proposal: delete the coalescing sentence.
- Sample variants that expand to several files (fb-split) use FileIds `s-<variant>`, `s-<variant>-<n>` (same as scripts/wasm-demo.mjs). Proposal: document in protocol.md "Ids".
- `progress` has no file category or message count, so the overlay shows "File i of n" instead of the design's "{file type}, {i} of {n}" and "{count} messages so far". Proposal: add `fileType: FileCategory | null` and `messages: number` to the progress event.
- `Stat` has no sources, so a finding's "Sources" line lists every loaded source. Proposal: `Stat.sources: SourceKind[]`.
- Heatmap bins (h0..h5) are computed in the UI from `cells`/`max` (display bucketing only); design spec says "bins from worker". Proposal: accept, or add `Heatmap.bins`.
- Copy from data: the late-night sentence says "between 23:00 and 05:00" while the UI writes "11 pm" (Rhythm). Proposal: one hour style in findings/text.rs.
- Wipe navigates to `/?wiped` (not `/`) so the start page can say "Everything was wiped…"; the page immediately replaceState(null)s back to `/`. No data in the URL.
- The worker starts lazily (none on Start, none after a wipe or when the last export is removed); its script is `<link rel="modulepreload">`-ed during page load, so later spawns come from the HTTP cache (network test: 0 requests reach the server after load).
- security-headers.json: Chromium in this sandbox logs "Unrecognized feature: 'browsing-topics'" for Permissions-Policy. Harmless; drop it if a clean console matters.
