# Privacy

Draft (Phase 0). Each claim below names the test that checks it. If a test is missing, the claim is not made.

## What happens to your files

Everything runs in your browser tab. There are no accounts, no uploads, no database, no analytics and no error-reporting service. The server that hosts Tells only hands out the app's own static files; it has no endpoint that accepts data, and it accepts only GET and HEAD.

When you drop an export:

1. The page keeps a reference to the file (a browser `File` handle). It never reads the bytes itself.
2. A dedicated Web Worker reads the file in pieces, using WebAssembly compiled from the Rust code in `crates/`.
3. The worker reads ZIP directories but never decompresses photos, video or audio.
4. Message text is read only to measure it: length, emoji, question marks, words. The text is then dropped. It is not kept in the worker's data model.
5. The page receives only a summary: counts, dates, percentages, people's display names, and single words or emoji **you** sent at least 5 times.

Never extracted, even when a file contains them: IP addresses, precise locations, phone numbers, email addresses, payment details and contact lists. Files that hold mostly those (login records, location history, synced contacts) are counted as "not used" and never opened.

| Claim | Checked by |
|---|---|
| Message text never reaches the page | `web/tests/e2e/markers.spec.ts`: plants unique words in messages, records every worker message, asserts none contains them |
| No network after page load (import, browsing, wipe) | `web/tests/e2e/network.spec.ts`: counts requests from page load to after wipe; expects 0 |
| Headers match the policy below | `web/tests/e2e/headers.spec.ts` against the production host; compares to `crates/host/security-headers.json` |
| No browser storage APIs in app code | ESLint rule + `web/tests/unit/no-storage.test.ts` (source scan) |
| Media never decompressed | `crates/core` zipread tests: media entries are listed, not inflated |
| Analysis is deterministic | `crates/core` tests + `web/tests/e2e/rebuild.spec.ts` |

## Network policy

The production build works with `connect-src 'none'`. The WebAssembly bytes are embedded in the worker script, so nothing is fetched at runtime. Every response, including the worker script, carries:

```
Content-Security-Policy: default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self';
  style-src 'self'; font-src 'self'; img-src 'self' data: blob:; connect-src 'none';
  form-action 'none'; base-uri 'none'; frame-ancestors 'none'
Referrer-Policy: no-referrer
X-Content-Type-Options: nosniff
Cache-Control: no-store            (HTML; hashed /assets/ files are cached)
```

plus `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Resource-Policy: same-origin` and a restrictive `Permissions-Policy`. Fonts and all other assets are bundled; nothing loads from a CDN. The canonical list lives in `crates/host/security-headers.json`.

The page also writes nothing to localStorage, sessionStorage, IndexedDB, Cache Storage, OPFS or cookies, registers no service worker, and keeps names out of the URL, history state, page title, console and error messages. Errors name a file type and a record number, never content. Inputs use `autocomplete="off"`.

## Wiping

Tells wipes by throwing things away and rebuilding, not by hunting for records.

- **Remove one export.** The worker is terminated, the page's derived state is cleared, a new worker starts and re-reads the remaining files from their in-memory handles. The result is identical to never having loaded the removed export. Person links, choices and findings that depended on it go too. *Test:* `rebuild.spec.ts` loads A and B, removes B, and compares the serialized state with loading only A.
- **Wipe everything** (one button on every screen, no confirmation, since your original file is untouched). The worker overwrites the data structures it controls and zeroes its WebAssembly memory, then is terminated. The page revokes object URLs, drops every file handle and choice, and replaces itself with a clean start page. *Test:* `wipe.spec.ts` plants marker strings in names and messages, wipes, then checks the DOM, URL, history state, all storage APIs and a Chromium heap snapshot taken after garbage collection, and that no worker is running.
- **Export deleted from disk.** While the tab is visible, and whenever it regains focus, the worker tries to read one byte of each file. If the browser reports a file missing or unreadable, everything derived from it is removed as above. *Test:* `deleted-file.spec.ts` (Chromium).
- **Tab closed, reloaded or navigated away.** Nothing is stored, so nothing survives. If the browser restores the page from its back/forward cache, it reloads empty.

How browsers behave when a file is deleted after you chose it (to be filled in from testing):

| Browser | Read after delete | Tested |
|---|---|---|
| Chromium | expected `NotReadableError` | Phase 1 |
| Firefox | unknown | manual |
| Safari | unknown | manual |

## What Tells cannot do

Be clear-eyed about these:

- **JavaScript strings can't be overwritten.** Names that reached the page live in JavaScript memory until the garbage collector frees it. We drop every reference and navigate away, but we can't force or verify immediate erasure.
- **WebAssembly zeroing is best effort.** We zero the memory we control; copies the browser made internally (for example while reading a file) are outside our reach.
- **The operating system** may write memory to swap or a crash dump. A browser can't prevent that.
- **Browser extensions** with access to the page can read whatever the page shows. Use a profile without extensions if that matters to you.
- **Your own files stay where they are.** Tells never deletes or changes the ZIPs or chat files you chose. Delete them yourself when you're done.
- **The host can see that you visited.** Like any website, the server sees your IP address when it sends you the app. Our host logs nothing per request; DEPLOY.md explains how to turn off access logs on S3/CloudFront.
- **Screen sharing.** "Hide names" swaps people's names for stable fake ones, but dates and numbers still show.

We don't describe deletion as guaranteed, forensic or military-grade. It is a careful, tested best effort inside a browser tab.

## Other people in your export

Your export contains people who never agreed to this. Tells describes your behaviour and how conversations flow (who starts, how fast replies come, when chats moved or went quiet). It does not label anyone's character, mood or relationship quality. People are never matched across apps automatically; Tells suggests and you confirm.
