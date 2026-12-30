# Tells

Tells reads the data exports you can download from Facebook, Instagram, Messenger and WhatsApp, and shows you your own habits. You see when you're active, who you text first, who you drifted away from, and how Meta's guesses about you compare with what you actually liked.

It runs entirely in your browser. Nothing is uploaded, there's no account and no database, and the page isn't allowed to make network requests at all (`connect-src 'none'`). Your exports are read inside a Web Worker by Rust compiled to WebAssembly. The page itself only receives totals, display names, and single words you sent at least five times.

The name comes from poker: a tell is a small habit that gives you away.

Not affiliated with Meta. Tells works alongside Meta's apps; it isn't a replacement for any of them.

![Your tells, light theme](docs/screenshots/tells-light.png)

## Why

Meta lets you download everything it has on you, but what you get is a ZIP of hundreds of JSON files with no schema. Its own viewer is a file browser. Nothing lets you read your Messenger, Instagram and WhatsApp history together, and nothing puts Meta's list of your "interests" next to what you actually did. Tells does both, and you never have to hand your data to anyone else to get it.

## Try it in a minute

```sh
docker compose up --build
```

Open http://localhost:8080 and press **Try it with sample data**. The sample belongs to Ines Duarte, an invented person with about 25 invented contacts covering 2019 to 2026. The demo data is generated in your browser by the same Rust code the tests use, and it's parsed exactly like a real upload. It's labelled as fictional everywhere it appears.

The sample has patterns built in, so you know what to look for:

- Ines starts about 70% of conversations with Maya.
- She answers Theo in about 4 minutes. He takes about 45.
- In 2023 her chat with Alex moves from Messenger to encrypted Messenger, then to WhatsApp.
- Priya fades out by early 2024, while the data keeps going.
- She was up late from January to March 2022.
- In 2025 her likes move from running to ceramics, but Meta's interest list still says running.
- Her chat with Sam is steady. Nothing should be reported about it.
- Jo's chat stops only because that WhatsApp export ends early. It must not be reported as drifting apart.

When the sample loads, it asks "Which one is you?" for the WhatsApp chats, because WhatsApp exports don't say who the owner is. Answer it to bring WhatsApp into the numbers.

To use your own data, request a **JSON**, **All time** export from Accounts Center → Your information and permissions → Export your information. Encrypted Messenger chats come as a separate download: Messenger → Privacy & safety → End-to-end encrypted chats → Message storage → Download secure storage data. WhatsApp chats are exported one at a time from the phone. You can drop all of these files in together.

| | |
|---|---|
| ![You, according to Meta](docs/screenshots/according-to-meta-light.png) | ![Rhythm, dark theme](docs/screenshots/rhythm-dark.png) |

## What you get

- **Your tells**: up to eight findings written as plain sentences and ranked by strength. Each one opens to show its chart, how many cases it's based on, the date range and the definition. Use `j`/`k` to move between them and Enter to open one.
- **Rhythm**: an hour-by-weekday heatmap, your late-night share by year, your longest quiet stretches, and the times your pattern shifted.
- **People**: who starts conversations, median reply times in both directions, closeness over time, and who drifted apart or came back. Group chats are shown separately.
- **Where you talk**: how each relationship moved between Messenger, Instagram and WhatsApp. Tells suggests when two people on different apps might be the same person. It never merges them on its own; you confirm or reject each match.
- **According to Meta**: Meta's inferred interests and advertiser list next to what you actually liked and followed, including guesses that went stale.
- **Watching**: what you viewed compared with what you liked, commented on or posted. Only dates that have view data are counted.
- **Your voice**: your own messages only, covering length, emoji, questions and double-texting, broken down by app.
- **What's in here**: date coverage by source, plus every file that was read or skipped and the reason it was skipped. Every chart links to this screen.
- **Call it**: a small game where you guess something about yourself before seeing the answer. Scores are never saved.

**Hide names** swaps every real name for a stable fake one, for when you're sharing your screen. All definitions and thresholds are in [docs/METRICS.md](docs/METRICS.md). Findings describe what you did. They never label you or anyone else.

## How deletion works

Tells deletes by tearing everything down and rebuilding from what's left. It never searches for records to remove.

- **Remove one export**: the worker is terminated, all page state is cleared, and a new worker re-reads the remaining files. The result is byte-for-byte what you'd get if you had never loaded the removed export, and a test checks exactly that.
- **Wipe everything** (the button on every screen; no confirmation, because your original files are untouched): WASM buffers are zeroed, the worker is terminated, file handles are dropped and the page reloads clean.
- **File deleted from disk**: whenever the tab regains focus, the worker tries to read one byte from each file. If that fails, everything derived from the file is removed. This is tested in Chromium. Firefox and Safari aren't tested yet.
- **Closing or reloading the tab** removes everything. Nothing is ever written to localStorage, IndexedDB, caches or cookies, and a lint rule plus a build check enforce that.

[docs/PRIVACY.md](docs/PRIVACY.md) explains what this can't promise. JavaScript strings can't be overwritten before garbage collection. Tells has no control over OS swap or crash dumps, and it can't stop browser extensions from reading the page. It also doesn't delete your ZIP.

## Architecture

```
crates/core/       parsers, normalized model (no message text), sessions, metrics, findings, view model
crates/wasm/       wasm-bindgen bindings; the worker's API
crates/samplegen/  fixed-seed synthetic exports: CLI (writes ZIPs) and inside the wasm for the demo
crates/host/       Axum static host: GET/HEAD only, security headers from security-headers.json
web/               Svelte 5 + TypeScript + Tailwind 4 (plain Vite), worker JS, Playwright suites
docs/              PRIVACY, FORMATS, METRICS, DEPLOY
handoff/           design history: spec, brief, contract, design spec, review
```

All the domain logic is in Rust. The worker reads ZIPs with random access (`FileReaderSync`), decompresses only the JSON or text entries it needs, and never touches photos, video or audio. Message text is reduced to a few features (length, emoji, whether it's a question, your own words) and then dropped. The WASM bytes are inlined into the worker bundle, so nothing is fetched at runtime.

## Run it without Docker

You'll need Rust (stable, with the `wasm32-unknown-unknown` target), `wasm-bindgen-cli` 0.2.131 and Node 22.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131 --locked
scripts/build-wasm.sh                       # bash; on Windows use Git Bash or WSL
cd web && npm ci && npm run build && cd ..
cargo run --release -p tells-host -- --dir web/dist --addr 127.0.0.1:8080
```

To develop the UI, run `cd web && npm run dev`. The dev server's rules are looser than production's.

## Tests

```sh
cargo test --workspace                      # parsers, fuzz harness, metrics, planted patterns, determinism, host headers
cargo clippy --workspace --all-targets -- -D warnings
cd web
npm run check && npm run lint && npm run build
npm run test:e2e                            # against the production build served by tells-host
npm run test:perf                           # 1M-message export, not in the default suite
cargo run -p tells-samplegen -- --help      # write the fixture ZIPs yourself
```

The end-to-end suite plants marker strings in names and message text, then checks four things:

- Loading two exports and removing one gives the same state as loading only the first.
- After a wipe, no marker survives anywhere: not in the DOM, the URL, history, storage or a Chromium heap snapshot, and no worker is still running.
- Deleting a file from disk removes it from the app.
- Message text never reaches the page.

A separate test counts network requests after page load through import, browsing every screen, Hide names, removal and wipe. The count is zero.

**Performance**, measured in the 2 vCPU cloud sandbox where this was built (not on a laptop): a 1,000,000-message export (500k Facebook + 500k WhatsApp) reaches the first view in 3.9 s in headless Chromium. The longest main-thread frame gap during the load was 17 ms. Native Rust parses the same export in 1.5 s with 238 MB peak memory. Memory is the limit, not time: about 220 bytes per message. Details are in [docs/METRICS.md](docs/METRICS.md).

## What's rough

- The format notes come from public write-ups and the sample generator, not from a pile of real exports. A few shapes are accepted defensively but have never been checked against a real file: Facebook's advertiser and interest files, the friends path, and how Meta names split ZIPs. They're marked in [docs/FORMATS.md](docs/FORMATS.md). If something in your export isn't recognised, it's listed under "What's in here" as skipped, with the reason.
- WhatsApp chats count only after you answer "Which one is you?". A relationship that exists only on WhatsApp is never reported as drifting, because a WhatsApp export doesn't say when it was made.
- Line charts don't mark gaps in an export yet, and the progress overlay shows "File i of n" rather than a message count.
- Open review findings are in [handoff/review.md](handoff/review.md).
- The Docker image was written carefully but couldn't be built in the sandbox where this was made.

## Deploying

You only need one of the two options in [docs/DEPLOY.md](docs/DEPLOY.md): the static build on S3 + CloudFront with a response headers policy, or the Axum container on ECS Fargate. Both can write access logs that include visitor IP addresses, and the doc explains how to turn those off.

MIT licensed.
