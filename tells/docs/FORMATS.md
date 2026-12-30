# Export formats

Meta publishes no schema. This file says what the parsers (`crates/core/src/parse/`) accept and where each fact comes from. Evidence: **spec** = the project brief's notes (compiled 2026-12-29 from Meta help pages, write-ups and parsers); **web** = confirmed in a quick search in Phase 0; **fixture** = produced by a generated variant in `fixtures/generated/` and covered by `crates/core/tests/parse_*.rs`; **unverified** = never seen in a real export, accepted defensively. No code was copied from other parsers.

## Getting the exports

| Export | How | Evidence |
|---|---|---|
| Facebook, Instagram | Accounts Center → Your information and permissions → Export your information. Choose **JSON** and **All time**. Links expire after 4 days. | spec |
| Encrypted Messenger chats | Messenger → Privacy & safety → End-to-end encrypted chats → Message storage → Download secure storage data. JSON, one file per chat. Without it, most chats after the switch to encryption are missing. | spec; web |
| WhatsApp | On the phone, per chat: Export chat. Android: `WhatsApp Chat with <name>.txt`, or a ZIP with media. iPhone: ZIP with `_chat.txt`. Restricted chats can't be exported; long chats may be cut at the start. | spec |

## Detection (`parse/mod.rs`, `parse/paths.rs`)

1. **Top-level file, by content, never by extension.** `PK\x03\x04`/`PK\x05\x06` → ZIP. JSON (`{`/`[` after an optional BOM) → encrypted-Messenger chat if the shape matches, else `unrecognized_shape`. `<!doctype html`/`<html` → `html_export`. Valid UTF-8 text → WhatsApp chat. Empty → `empty`. Image/PDF/other magic → `unknown_type`.
2. **Inside a ZIP: central directory only.** Paths are normalised (`\`→`/`, `./` dropped) and everything before the first known folder (`your_facebook_activity`, `your_instagram_activity`, `connections`, `ads_information`, `logged_information`, `personal_information`, `messages`, `posts`, …) is stripped, so a root folder added by the user or the archive name doesn't matter.
3. **Which archive:** any `_chat.txt` or `WhatsApp Chat*.txt` → WhatsApp. Otherwise Facebook vs Instagram is scored on folders (`your_facebook_activity/`, `profile_information.json`, `comments_and_reactions/`, `posts/your_posts*` vs `your_instagram_activity/`, `personal_information.json`, `followers_and_following/`, `likes/liked_*`, `story_interactions/`) plus a small hint from the archive name; ties go to Facebook. No Meta path but JSON chats → zipped encrypted-Messenger download. Only `.html` → `html_export`.
4. **Layout:** `current` if `your_*_activity/` exists, else `legacy` (folders at the root).
5. **Each file: path suffix, then structure.** The suffix picks a parser (table below); the parser confirms the JSON shape or the file is skipped as `unrecognized_shape`. Unknown JSON is counted as "not used".
6. **Never opened** (listed, counted, not decompressed): media by extension (`jpg jpeg png gif webp heic heif bmp tif mp4 mov m4v 3gp webm avi mkv m4a aac opus ogg mp3 wav amr pdf vcf doc(x) xls(x) ppt(x) srt zip`), any JSON whose first bytes are image/audio/PDF magic, and folders holding IPs, locations, contacts, devices or payments (`security_and_login_information/`, `*location*`, `contacts/`, `*address_book*`, `*payment*`, `*device*`, `*ip_address*`).
7. **Skipped and counted:** `messages/message_requests/` and `messages/filtered_threads/` (distinct thread folders → notices `message_requests_skipped`, `filtered_threads_skipped`).
8. **Split exports:** `ScanInfo.stem` = archive name without extension and `-partN`/`_partN`/` (N)`. Parts with the same source and stem form one export; only one part may hold the profile. Meta's real part naming is **unverified**.
9. **Owner:** profile file (`profile_v2.name.full_name`, legacy `profile`, IG `profile_user[].string_map_data.Name`) → else the hint from another part → else the one name present in every thread with 2+ participants (needs 2+ threads). Encrypted chats: `threadName` is `<other person>_<n>` in 1:1 chats, so the owner is the other participant (majority over all chats).

## Text and time

- **Mojibake** (Facebook/Instagram JSON only, strings *and object keys*): if every char ≤ U+00FF, map chars to bytes and decode UTF-8 strictly; keep the original if that fails. ASCII is skipped. Encrypted chats are already UTF-8 and are not touched. (spec; fixture: every FB/IG variant is written double-encoded with `\u00XX` escapes.)
- **Timestamps:** `timestamp_ms` (messages) and e2ee `timestamp` are ms; everything else is seconds. `0`, missing or negative = missing (record skipped and counted). Guard: a "seconds" value > 10¹¹ is taken as ms, a "ms" value < 10¹¹ as seconds.
- **WhatsApp** has no timezone: wall-clock times are converted in the user's chosen zone (`TzTable::local_to_utc`; gaps/overlaps take the earlier offset).
- **Text is read once and dropped.** `parse/text.rs` turns it into length, word count, emoji count, `?`, link flags and, for the owner only, lowercase word/emoji tokens (2–24 chars, no stopwords, no all-digit tokens; whitespace chunks containing `@`, `://` or `www.` are dropped whole). Location, contact-card and other placeholder messages are flagged and never analysed.

## Record shapes (Facebook and Instagram, `parse/json.rs`)

| Shape | Form | Read as |
|---|---|---|
| A | `{title, string_list_data:[{href, value, timestamp}]}` | target = `title`, else `value` (if it has letters; likes put "👍" there), else last `href` segment |
| B | `{string_map_data:{<label>:{value?, href?, timestamp?}}}` | English labels (`Media Owner`, `Owner`, `Author`, `Username`, …; `Time`); fallback: first `timestamp`, and the target only if exactly one value is username-shaped |
| C | `{timestamp, label_values:[{label,value} \| {label,vec:[{value}]} \| {label,timestamp_value} \| {title,dict:[{dict:[{label,value}]}]}]}` | English labels first; fallback: `timestamp`/`timestamp_value`, owner = nested `dict` (Username, else a username-shaped value, else a short name); `vec` values for advertisers/interests |

Translated-label fixture: `ig-translated` (Portuguese labels, mojibaked keys) must give exactly the same records as `ig-2026`.

## Facebook

| Path suffix (after `your_facebook_activity/` or at the root) | Shape | Use | Evidence |
|---|---|---|---|
| `messages/<folder>/<thread>/message_N.json` (inbox, archived_threads, e2ee_cutover, any other folder) | `{participants:[{name}], messages:[{sender_name, timestamp_ms, content?, photos?, videos?, gifs?, audio_files?, files?, sticker?, share?, reactions?, call_duration?, is_unsent?}], title, thread_path}` | messages; thread identity = last segment of `thread_path` (else the folder) | spec, fixture |
| `posts/your_posts*.json` | list of `{timestamp, data, title?}` | posts (dates only) | spec, fixture |
| `comments_and_reactions/comments.json` | `{comments_v2:[{timestamp, title, data:[{comment:{timestamp,…}}]}]}` | comments; target = account in `title` ("… commented on X's post.") | spec, fixture |
| `comments_and_reactions/likes_and_reactions*.json` | bare list or wrapped; `data:[{reaction:{reaction}}]`, `title` | `LIKE` → like, else reaction; target from `title` | spec, fixture |
| `connections/friends/your_friends.json`, legacy `friends_and_followers/friends.json` | `{friends_v2:[{name, timestamp}]}` | dates only; names never kept (a contact list) | spec; path **unverified** |
| `ads_information/advertisers_using_your_activity_or_information.json` | list of strings, `{…:[{advertiser_name}]}`, A or C | advertisers | **unverified** (fixture uses `custom_audiences_all_types_v2`) |
| `logged_information/other_logged_information/ads_interests.json` (legacy `other_logged_information/`) | `{topics_v2:[string]}`, `{topics:[…]}` or C | interests | web (path); shape **unverified** |
| `…/profile_information.json` | `profile_v2.name.full_name` | owner name only (emails/phones ignored) | spec, fixture |

## Encrypted Messenger download

`{participants:[string], threadName, messages:[{senderName, text, timestamp(ms), isUnsent, media, reactions, type}]}`, one file per chat, loose or zipped. Detected by `participants` being strings plus `senderName` in messages. Channel `messenger_e2ee`; people share the Messenger identity (same app), so they match Facebook names without a prompt. `type` containing `call`/`sticker` sets those flags. (spec; fixture `fb-e2ee`; anything beyond the spec's example is **unverified**.)

## Instagram

| Path suffix | Shape | Use | Evidence |
|---|---|---|---|
| `messages/inbox/<thread>/message_N.json` | as Facebook | messages (sender = display name) | spec, fixture |
| `likes/liked_posts.json`, `likes/liked_comments.json` | A in `{likes_media_likes}`/`{likes_comment_likes}`, bare A list, or C | likes, target = account | spec, fixture (older A, 2026 C) |
| `comments/post_comments_N.json` | B list (or wrapped) | comments, target = media owner; comment text never kept | spec, fixture |
| `media/posts_N.json` (older `content/posts_N.json`) | list of `{media:[{creation_timestamp}]}`, `{creation_timestamp}` or C | posts | **unverified** shape; fixture |
| `story_interactions/{story_likes,stories_viewed}.json` | C (or A) | story likes / views | spec, fixture (likes) |
| `ads_information/ads_and_topics/{posts_viewed,videos_watched,ads_viewed}.json` | C (or B with `Author`) | views; may cover only ~90 days | spec, fixture (last 90 days) |
| `ads_information/instagram_ads_and_businesses/advertisers_using_your_activity_or_information.json` | one object, C with `vec` (older `ig_custom_audiences_all_types`) | advertisers | spec, fixture |
| `ai/interest_categories.json` | C with `vec`/`value`, "The user might be interested in X" → "X" | interests | spec, fixture |
| `connections/followers_and_following/followers_N.json` | bare A list | follower dates only (names never kept) | spec, web, fixture |
| `…/following.json` | A in `{relationships_following}`; 2026: username in `title`, no `value` | follows, target = username | spec, web, fixture; missing `value` **unverified** |
| `personal_information/personal_information/personal_information.json` (older `personal_information/personal_information.json`) | `profile_user[].string_map_data` `Name`, `Username` | owner only; email/phone/birthday never read | spec, fixture |

## WhatsApp (`parse/whatsapp.rs`)

Two streaming passes over the decompressed text (never all in memory): pass 1 reads headers only (format, day/month order, participants, group signals); pass 2 emits messages. Lines that match no header are continuations of the previous message; lines before the first header are counted as unrecognised.

| Variant | Header | Example | Evidence |
|---|---|---|---|
| Android 12 h | `<date>, <h:mm><sp>AM/PM - <sender>: <text>` | `1/3/25, 7:22 PM - Alice: hi` | spec, fixture |
| Android 24 h | `<date>, <HH:mm> - <sender>: <text>` | `14/07/2023, 21:05 - Alice: hi` | spec, fixture |
| iPhone | `[<date>, <HH:mm:ss>] <sender>: <text>` | `[03/01/2025, 19:22:10] Alice: hi` | spec, fixture |

- `<date>`: 1–2 digit day/month, 2- or 4-digit year, separator `/ . -` (a 4-digit first field means Y-M-D). `<sp>`: space, U+202F or U+00A0; also `am/pm`, `a.m./p.m.`. A BOM and U+200E/U+200F/U+202A–U+202E/U+2066–U+2069 are ignored around headers and names; CRLF and invalid UTF-8 are tolerated.
- **Day/month order** from the whole file: a first field > 12 → DMY, a second field > 12 → MDY; if neither (or both), the order in which dates never go backwards wins; otherwise **ambiguous**: the thread is created with no messages and `AmbiguousDates` (≤ 3 date tokens, never text) asks the user; `choices.dateOrder` resolves it.
- **Precision:** Android without seconds → minutes (notice `android_minute_precision`); iPhone → seconds.
- **Owner:** none in the file. `choices.me` ("Which one is you?") sets `Thread.me`, the `FROM_OWNER` flag and vocabulary for that chat.
- **Group** if more than two senders or any group system line. Title = name from the file/archive (`WhatsApp Chat with X`, `WhatsApp Chat - X`). Thread identity = file stem + sorted participant names.
- **Phone numbers as senders** (unsaved contacts) become "Unsaved number N", scoped to the chat; the number is never stored.
- Notices per chat: `whatsapp_may_be_cut`, `timezone_assumed`, `unrecognized_whatsapp_lines` (count).

The one pattern table (`PATTERNS`, English only; other languages are **unverified** and fall through as text or unrecognised lines):

| Match | Text | Effect |
|---|---|---|
| exact | `<Media omitted>`, `sticker omitted`, `<Sticker omitted>` | media (sticker) |
| suffix | `omitted`, `omitted>`, `(file attached)`; prefix `<attached: ` | media |
| exact | `Contact card omitted`, `null`, `Waiting for this message…`; prefix `location: `, `live location shared` | media, never analysed |
| exact | `This message was deleted`, `You deleted this message` (with or without `.`) | unsent |
| suffix | `<This message was edited>` | edited (marker stripped) |
| prefix/exact | `Missed voice/video call`, `Missed group … call`, `Voice call`, `Video call` | call |
| system line | `created group`, `created this group`, ` added `, ` removed `, ends ` left`, `joined using this group's invite link`, `changed the subject`, `changed the group name/description`, `… group's icon/settings`, `now an admin` | group signal, dropped |
| system line | `Messages and calls are end-to-end encrypted`, `security code`, `changed their phone number`, `changed to +`, `is a contact`, `disappearing messages`, `message timer`, `pinned a message`, `business account`, `blocked this contact`, `Tap to learn more`, `Missed voice/video call` | dropped |

A system line is one without `sender: `, or (iPhone) one whose text starts with U+200E and matches a system pattern. Unmatched system lines count as unrecognised.

## Robustness

- **ZIP** (`zipread.rs`): end-of-central-directory search in the last 64 KiB, ZIP64 locator and extra fields, stored + deflate only (`unsupported_compression` otherwise), encrypted entries → `encrypted_zip`. Reads go through `read_at` in ≤ 1 MiB chunks.
- **Caps** (`config.rs`): `max_json_entry_bytes` 256 MiB, `max_text_entry_bytes` 2 GiB, `max_zip_entries` 200k. An honest header over the cap is refused without inflating; a lying header is caught while inflating (`too_large`). Fixture: `bad-oversize` (257 MiB entry, 263 KB on disk).
- **One bad file never stops the import.** Whole-file problems become a `Skip` (category + reason + redacted path such as `…/messages/inbox/<thread>/message_1.json`); bad records inside a file are counted with the first record index. Never content. Fixtures: `bad-html`, `bad-truncated-json`, `bad-empty`, `bad-wrong-type`, `bad-oversize`.
- **Dedupe** (`parse/dedupe.rs`, ADR §7): per-message hash of (family + sorted participants, sender, ts — WhatsApp at minute precision —, kind, text); multiset union by max. Tests: legacy ⊂ current, split = current, three identical "ok"s exported twice stay three.
- **Fuzzing:** `crates/core/tests/fuzz_entry.rs` runs 2 000 seeded mutations each of a ZIP, JSON documents (zipped and loose) and WhatsApp text in `cargo test`, with a counting allocator (peak < 48 MiB per parse) and index checks. `fuzz/` holds cargo-fuzz targets `zip`, `json`, `whatsapp` for a machine with nightly: `cargo install cargo-fuzz && cd fuzz && cargo +nightly fuzz run zip`. Not run in the sandbox.

## Generated variants (`cargo run -p tells-samplegen`, writes `fixtures/generated/`)

`fb-current`, `fb-legacy` (mid-2022, root folder), `fb-split` (two parts), `fb-e2ee`, `ig-older`, `ig-2026`, `ig-translated`, `wa-android-12h-mdy` (Alex), `wa-android-24h-dmy` (Joaquín), `wa-iphone` (Jo, ends 2022-09-14), `wa-group` (iPhone, with an unsaved number), `wa-ambiguous` (Ana), and the five `bad-*` files. `--only <variant>` writes one; `--messages N` writes perf inputs to `target/perf/` (never to fixtures).
