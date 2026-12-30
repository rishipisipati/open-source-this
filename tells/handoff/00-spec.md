# Rishi's spec (verbatim, 2026-12-29) — the source of truth. Where 00-brief.md differs, the brief says why.

# Build "Tells": a private dashboard for your own Meta exports

Build a browser-only web app in `tells/` in this repo. Someone drops in their Facebook, Instagram and WhatsApp exports, and the app shows them their own habits: when they're active, who they reach for first, who drifted away, and how Meta's picture of them compares with what they do.

"Tells" is a working name, from poker: the small habits that give you away. Keep it in one constant so it can change.

This is a portfolio piece. A reviewer should be able to open it, press "Try it with sample data", and understand it within a minute. They should then be able to check the privacy claims in the code and tests.

It is a companion to Meta's products, not a competitor. Don't use Meta's logos or brand styling. Include a "not affiliated with Meta" line.

## How to work

- Work on a branch in small, reviewable commits. I review every commit before it reaches `main`. Don't merge and don't open PRs.
- Work in the phases below. At the end of each, stop, show me what runs, and list anything you couldn't verify.
- If this prompt conflicts with something you find, say so and propose a fix. Don't quietly work around it.
- Never commit a real export. Add ignore rules for `*.zip`, `_chat.txt` and `private/` before writing any code, with an exception only for generated fixtures.

## Decisions already made

1. **All processing happens in the browser.** No accounts, no uploads, no database, no analytics, no error reporting service.
2. **The dashboard is the product.** The game in Phase 5 is secondary.
3. **Deletes are real.** No soft deletes, hidden flags, undo or "recently removed".
4. **It should be fun to use.** Private doesn't have to mean clinical.

## Stack

This follows the Open Source This stack, adjusted because no user data may reach a server.

| Part | Choice | Why |
|---|---|---|
| Parsing and analysis | Rust compiled to WebAssembly, in a dedicated Web Worker | Fast on large exports, and keeps raw data off the main thread |
| Interface | Svelte 5 (runes), TypeScript strict, Tailwind 4, plain Vite | Usual stack. Skip SvelteKit; there are no server routes |
| Host | Small Axum + Tokio server, static files over GET/HEAD only | Sets the security headers. Has no endpoint that accepts data |
| Database | None | Storing this data would defeat the point |
| Run | `docker compose up` | Same as the other apps |

Use current stable versions and commit lockfiles. Bundle fonts and every other asset; load nothing from a CDN.

```
tells/
  crates/core/        parsers, normalized model, metrics (no browser dependencies)
  crates/wasm/        thin bindings and the worker's API
  crates/samplegen/   synthetic export generator: library + CLI
  crates/host/        Axum static host
  web/                Svelte app and Playwright tests
  docs/               FORMATS.md, PRIVACY.md, METRICS.md, DEPLOY.md
```

`samplegen` compiles to a CLI that writes test ZIPs, and to WASM so the demo button makes its data in the browser. The demo must go through the same parsing path as a real upload.

## Privacy requirements

These come before features. If a feature can't meet them, cut the feature and tell me.

### Data boundaries

- Raw files and message text stay in the worker. The main thread gets only aggregates, display names, and single words or emoji the user personally sent at least 5 times.
- Read message text only to compute features (length, emoji, question mark, word counts), then drop it. Don't keep it in the normalized model.
- Skip media. Read ZIP directory entries, but never decompress photos, video or audio.
- Never extract IP addresses, precise locations, phone numbers, emails, payment details or contact lists, even when a file contains them.
- Write nothing to localStorage, sessionStorage, IndexedDB, Cache Storage, OPFS or cookies. No service worker. Add a lint rule or test that fails if those APIs appear in app code.
- Keep names and values out of URLs, history state, page titles, console output and error messages. Errors may name a file type and record index, never content.
- Set `autocomplete="off"` on inputs so session restore doesn't save them.

### Network

The production build must work with `connect-src 'none'`. Embed the WASM bytes in the worker bundle so nothing is fetched at runtime. Start from this policy and send it on the worker script response too:

```
default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self';
style-src 'self'; font-src 'self'; img-src 'self' data: blob:;
connect-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'
```

Also send `Cache-Control: no-store` on the HTML, `Referrer-Policy: no-referrer` and `X-Content-Type-Options: nosniff`. Use Svelte `style:` directives instead of inline style attributes, which this policy blocks. The dev server may be looser; run end-to-end tests against the production build.

### Wiping

Wipe by destroying and rebuilding, not by hunting for records to delete.

- **Remove one export:** terminate the worker, clear all main-thread state, start a new worker, and re-parse the remaining files from their in-memory `File` handles. The result must be identical to never having loaded the removed export. Links between people, saved choices and cross-app findings that relied on it go too.
- **Wipe everything:** zero the WASM buffers we control where possible, terminate the worker, revoke object URLs, drop all `File` handles, then `location.replace()` to a clean start page.
- **Export deleted from disk:** while the tab is visible, and whenever it regains focus, try to read one byte from each `File`. If the browser reports the file missing or unreadable, treat it as removed and wipe everything derived from it. Browsers differ here, so test and document what each one does.
- **Tab closed, reloaded or navigated away:** everything is gone. If the page returns from the back/forward cache, reload it empty.

One "Wipe everything" button stays visible on every screen. It needs no confirmation, since the original file is untouched.

`PRIVACY.md` must be honest about limits. We can't overwrite JavaScript strings before garbage collection, control OS swap or crash dumps, or stop browser extensions from reading the page. We also don't delete the user's own ZIP. Never claim "military-grade", "forensic" or "guaranteed" deletion.

### Other people

Exports contain people who never agreed to this. Analyze the user's behavior and how a conversation flows, not the other person's character. Provide a "Hide names" toggle that swaps in stable fake names everywhere, for screen sharing.

## Export formats

Meta publishes no schema for these files. The notes below were compiled on 2026-12-29 from Meta's help pages, format write-ups and open-source parsers. Treat them as a strong starting point and record evidence in `FORMATS.md`. Don't copy code from other parsers; some have no license and at least one is AGPL.

**Applies to Facebook and Instagram**

- Users request it at Accounts Center → Your information and permissions → Export your information (formerly "Download your information"). They must choose **JSON** and should choose **All time**. Downloads expire after 4 days.
- Detect HTML exports and explain how to re-export as JSON.
- An export may arrive as several ZIPs. Accept them together and treat them as one export.
- Paths move between versions. Detect files by path suffix **and** structure, and accept a root folder in front.
- Text is often double-encoded: UTF-8 bytes stored as `\u00XX`, so `é` reads as `Ã©`. For each string, including object keys, if every character is ≤ U+00FF, convert to bytes and strictly decode as UTF-8. Keep the original if that fails.
- Message times are in milliseconds (`timestamp_ms`). Most others are in seconds. A `0` means missing.
- Records come in several shapes, sometimes within one export. Support all of them:

```jsonc
// A: string_list_data
{ "title": "", "media_list_data": [], "string_list_data": [{ "href": "...", "value": "user", "timestamp": 1735815600 }] }
// B: string_map_data (keys are translated into the account's language)
{ "string_map_data": { "Comment": { "value": "Nice!" }, "Media Owner": { "value": "user" }, "Time": { "timestamp": 1735819500 } } }
// C: label_values (newer; labels are translated too)
{ "timestamp": 1735718400, "media": [], "label_values": [
  { "label": "URL", "value": "https://www.instagram.com/p/X/" },
  { "title": "Owner", "dict": [{ "dict": [{ "label": "Name", "value": "..." }, { "label": "Username", "value": "..." }] }] } ] }
// C also uses { "label": "...", "vec": [{ "value": "..." }] } and { "label": "...", "timestamp_value": 1736337600 }
```

Because labels are translated, try the English label first, then fall back to structure: a timestamp field, a URL-shaped value, a nested owner.

**Facebook** (`your_facebook_activity/`; older exports put these folders at the root)

| Path | Shape |
|---|---|
| `messages/{inbox,archived_threads,e2ee_cutover,...}/<thread>/message_N.json` | `{participants:[{name}], messages:[{sender_name, timestamp_ms, content?, photos?, share?, reactions?:[{reaction, actor}], call_duration?, is_unsent?}], title, thread_path}` |
| `posts/your_posts*.json` | List of `{timestamp, title?, data:[{post}], attachments?}` |
| `comments_and_reactions/comments.json` | `{comments_v2:[{timestamp, title, data:[{comment:{timestamp, comment, author}}]}]}` |
| `comments_and_reactions/likes_and_reactions*.json` | Bare list or wrapped; `data:[{reaction:{reaction, actor}}]` |
| `connections/friends/your_friends.json` | `{friends_v2:[{name, timestamp}]}`; path needs verifying |
| `ads_information/advertisers_using_your_activity_or_information.json` | Verify the shape |
| `logged_information/other_logged_information/ads_interests.json` | Verify the shape |
| A file with `profile_v2.name.full_name` | Identifies the owner |

Skip `message_requests/` and `filtered_threads/`, and tell the user how many threads were skipped.

**Messenger encrypted chats are a separate download.** The main Facebook export leaves out most recent personal chats. Users get them from Messenger → Privacy & safety → End-to-end encrypted chats → Message storage → Download secure storage data. The upload screen must explain this, or people will think their friendships ended in 2023. It has one JSON file per chat, in a different shape, and is already valid UTF-8:

```json
{ "participants": ["Ines Duarte", "Alex Rivera"], "threadName": "Alex Rivera_6",
  "messages": [{ "isUnsent": false, "media": [], "senderName": "Ines Duarte", "text": "hi",
    "reactions": [{ "actor": "Alex Rivera", "reaction": "😆" }], "timestamp": 1746193477720, "type": "text" }] }
```

**Instagram**

| Path | Shape |
|---|---|
| `your_instagram_activity/messages/inbox/<thread>/message_N.json` | Same as Facebook messages |
| `your_instagram_activity/likes/liked_posts.json` | A in `{likes_media_likes:[]}`, A as a bare list, or C |
| `your_instagram_activity/likes/liked_comments.json` | A in `{likes_comment_likes:[]}` |
| `your_instagram_activity/comments/post_comments_N.json` | B |
| `your_instagram_activity/media/posts_N.json` (older: `content/`) | List; verify the shape |
| `your_instagram_activity/story_interactions/{stories_viewed,story_likes}.json` | C |
| `ads_information/ads_and_topics/{posts_viewed,videos_watched,ads_viewed}.json` | C; may cover only a short recent window |
| `ads_information/instagram_ads_and_businesses/advertisers_using_your_activity_or_information.json` | One object, C with `vec` |
| `your_instagram_activity/ai/interest_categories.json` | C; values like "The user might be interested in Cooking" |
| `connections/followers_and_following/followers_N.json` | A, bare list; username in `value` |
| `connections/followers_and_following/following.json` | A in `{relationships_following:[]}`; since January 2026 the username is in `title` and `value` may be absent |
| `personal_information/personal_information/personal_information.json` | `profile_user[].string_map_data`; identifies the owner |

**WhatsApp** (one export per chat, made on the phone, not in Accounts Center)

- Android gives `WhatsApp Chat with <name>.txt`, or a ZIP if media is included. iPhone gives a ZIP containing `_chat.txt`.
- Android lines look like `1/3/25, 7:22 PM - Alice: hi`. iPhone lines look like `[03/01/2025, 19:22:10] Alice: hi`.
- Date order, separators and 12/24-hour format follow the phone's locale. Work out day/month order from the whole file. If it stays ambiguous, ask the user.
- Handle U+202F or U+00A0 before AM/PM, U+200E and U+200F marks, a BOM, multi-line messages, system lines with no sender, `<Media omitted>`, `image omitted`, `<attached: ...>`, deleted messages and edited markers. Start with English system text, keep the patterns in one table, and count unrecognized lines.
- There is no owner or timezone. Ask "Which one is you?" and assume the user's chosen timezone.
- Long chats can be cut at the start. WhatsApp no longer publishes the limit. Chats with Restricted chat (formerly Advanced chat privacy) on can't be exported.

**Robustness:** read ZIPs with random access (`FileReaderSync` in the worker), support ZIP64, parse one file at a time, and cap decompressed size per entry. One bad file must not stop the import. Remove duplicates from overlapping exports without collapsing genuinely repeated messages.

## Features

Show a feature only when the data supports it. Otherwise say what's missing and which export would add it.

1. **Your tells (home).** Five to eight findings in plain language, ranked by strength. For example: "You usually text Maya first: 71% of 212 conversations since 2022." Each opens to its chart, sample size, date range and definition.
2. **Rhythm.** Hour-by-weekday heatmap across apps, late-night share by year, longest quiet stretches, and periods where the overall pattern shifted.
3. **People.** Closeness over time, who starts conversations, median reply time in both directions, who drifted apart and who came back. One-to-one chats only; show groups separately.
4. **Where you talk.** How each relationship moved between Messenger, Instagram and WhatsApp.
5. **You, according to Meta.** Meta's inferred interests and advertiser list beside what the user actually liked and followed: matches, misses and stale guesses. Make this one memorable.
6. **Watching vs. taking part.** Views compared with likes, comments, posts and messages, only for dates where view data exists.
7. **Your voice.** The user's own messages only: length, emoji, questions, double-texting, and how these vary by app.
8. **What's in here.** Date coverage by source, files read, files skipped and why. Every chart links here.

### Rules for honest numbers

- Put every definition in `METRICS.md` and keep thresholds in one config file. Starting values: a new conversation begins after 6 hours of silence; reply time runs from the last message in the other person's run to the first reply within that conversation; reply medians need at least 20 replies per side.
- Compare periods or apps only where their date coverage overlaps. An export that ends is not a friendship that ended.
- Android WhatsApp times are precise only to the minute, so never show seconds for them.
- Default to the browser's timezone, allow changing it, and note that travel shifts the hours.
- Never merge people across apps automatically. Suggest matches and let the user confirm.
- Describe behavior, never diagnose. No mental health, personality, attachment-style or relationship-quality labels, and no "toxic" or "healthy" scores. Say "you replied later at night in spring 2022", not "you were anxious".

## Sample data

Generate one fictional person, Ines Duarte, and about 25 contacts over 2019–2026, from a fixed seed. Use invented names, `example.com` addresses and no real brands. Label the demo clearly as fictional.

Build known patterns into the data so tests can check that the analysis finds them:

- Ines starts about 70% of conversations with Maya.
- She replies to Theo in about 4 minutes; he takes about 45.
- Her chat with Alex moves from Messenger to encrypted Messenger to WhatsApp during 2023.
- Contact with Priya fades to nothing by March 2024, while the data still covers later dates.
- Late-night activity rises in January–March 2022, then settles.
- Her likes move from running to ceramics in 2025, while Meta's interests still say running.
- **Control:** her chat with Sam is balanced and steady. No finding may appear about it.
- **Trap:** her chat with Jo stops only because that WhatsApp export ends early. It must not be reported as drifting apart.

The CLI writes these variants as ZIPs:

- Facebook: current layout, legacy layout, split across two ZIPs, and the encrypted-chat download
- Instagram: older shapes, 2026 shapes, and one with labels in another language
- WhatsApp: Android 12-hour month-first, Android 24-hour day-first, iPhone, a group, and one with ambiguous dates
- Damaged: HTML instead of JSON, truncated JSON, empty export, wrong file type, and an entry that expands past the size cap

Apply Meta's double-encoding to generated Facebook and Instagram JSON, and include accents, emoji and a non-Latin script.

## Design

Make it feel like a well-made personal object, not an admin panel or a copy of year-in-review slides. Before building the UI, show me two distinct directions, each with a palette, type choices and a rough home screen. I'll pick one.

- Lead with sentences and let charts support them. Humor should come from specific facts, never at the user's expense.
- Show parsing progress and allow cancel.
- Work at 380 px wide, by keyboard, in light and dark, with reduced motion, and with a text or table alternative for every chart. Target WCAG 2.2 AA.

## Tests that must pass

**Wiping** (Playwright, production build). Plant unique marker strings in names and messages, then check that:

- Loading A and B, then removing B, gives the same serialized state as loading only A.
- After a full wipe, no marker appears in the DOM, URL, history state, any browser storage or a Chromium heap snapshot taken after garbage collection, and no worker is running.
- Deleting the file from disk triggers the same removal in Chromium.
- Message-text markers never reach the main thread at any point, checked by recording every worker message.

**Network.** After page load, zero requests are made through import, exploration and wipe. The header policy matches this document.

**Analysis.** Every built-in pattern is found within a stated tolerance. The control and the trap produce no finding. The same input always gives the same output.

**Parsing.** Every format variant loads. Damaged files give a clear message and don't stop the rest. Fuzz the ZIP, JSON and WhatsApp entry points.

**Performance.** Generate a 1-million-message export and measure it. Aim for under 30 seconds on a recent laptop with the page still responsive. Report the real figures and machine; if you miss, tell me what limits it.

## Phases

0. **Plan.** Read this and the repo's conventions. Check the format notes, list disagreements, and write short drafts of `FORMATS.md` and `PRIVACY.md`. No app code yet.
1. **Thin slice.** Generate one WhatsApp chat, parse it in the worker, show the rhythm heatmap and wipe it. Include the header policy plus the wipe and network tests from the start.
2. **All formats.** Every parser, the full sample generator, and "What's in here".
3. **Analysis.** Metrics and findings, tested against the built-in patterns. Then show me the two design directions.
4. **Dashboard.** All eight features in the chosen direction, with Hide names and accessibility.
5. **Ship.** A small game, "Call it": the user guesses an answer about themselves before seeing it, such as "Who do you text first most often?". Scores are never saved. Then `docker compose`, README, deploy docs and screenshots made from sample data.

`DEPLOY.md` should cover AWS for each piece: the static build on S3 and CloudFront with a response headers policy, and the Axum container on ECS Fargate. Explain that only one is needed. Also say that host access logs can record visitor IP addresses, and how to turn them off.

The README should sound like a person wrote it: what this is, why it exists, how to try it in a minute, how deletion works, and what it can't do. No filler, badge walls or feature-list hype.

## Out of scope

Accounts, sync, saved sessions, AI or LLM calls, scraping, Meta API access, HTML export parsing, Threads, mobile apps and comparing users with each other.
