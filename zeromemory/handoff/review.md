# Review (fresh reviewer)

## Check results (after fixes)
- api: cargo build OK; SQLX_OFFLINE=true cargo build OK; clippy --all-targets -D warnings clean; cargo test all green (G1-G8 included).
- voice-engine: pytest 9 passed (one new test).
- web: npm run check 0 errors; lint clean; build OK; test:e2e 28/28 on the final run (one flaky test, shell "t cycles the theme", stabilised; it had failed once under load).

## Fixes made directly
- web/src/lib/call/session.svelte.ts: if `Mic.open` failed (worklet load error) or the call was cancelled while it was opening, the getUserMedia stream was never stopped (microphone left live). Tracks are now stopped on both paths.
- voice-engine/app.py + tests: invalid base64 in `conditioning_b64` gave a 500; now 422 `invalid_request` (test added).
- web/tests/e2e/shell.spec.ts: wait for hydration before pressing shortcut keys (flake).

## Verified OK (read, not trusted)
Origin check on unsafe methods and on the WS upgrade (before cookie and ticket); ticket single use, bound to session hash, consumed before 101; login limiter fails closed, socket IP unless TRUSTED_PROXY_HOPS; sliding session re-issues cookie; password policy on hash path; SQL parameterized (sqlx macros); body limit 11 MB on POST /api/voices only; nginx: headers at server level, WS location has access_log off and error_log crit, no query/body in log_format, upload not buffered to disk; no content in any tracing call, error message or localStorage (only the theme key); every buffer in the call path is `Zeroizing`/`FixedPcm`, W1-W7 order matches the protocol; stale task messages dropped by utterance id / generation; no unwrap/expect/println/TODO outside tests.

## Substantive findings (not fixed)
### High
- none.
### Medium
1. Barge-in during `thinking` drops the user's own utterance: `agent_busy()` includes Thinking, so speech while STT is in flight calls `interrupt()` -> `cancel_tasks()` aborts the STT task; the first half of a sentence with a >600 ms pause is lost, and the new utterance starts from only the ring/pre-roll. api/src/call/actor.rs:512-520 (process_frame), :801 (cancel_tasks), api/src/domain/turn.rs:67.
2. Actor panic skips the wipe bookkeeping: `on_upgrade` only calls `hub.remove(.., false)`, so wipes_since_boot is not incremented, no Ollama unload (W6) runs and no `call_wiped` event is logged (buffers are still zeroized by Drop, receipt never sent). api/src/http/calls.rs:176-182.
3. Vow `logs` panel is asserted, not measured: `request_bodies_logged: false`, `query_strings_logged: false` are constants and `verified_at` is just `booted_at`; the only verification is the CI tests. Either compute from the live filter/config or label it as policy. api/src/http/vow.rs:50-56.
### Low
4. No stall timeout after Ollama's first byte (60 s first-byte only): a stuck stream leaves the call in `thinking` until the user barges in or the 300 s idle timer (idle is reset only by speech/say). api/src/engine/local.rs:218-247.
5. `audio_bytes_zeroed` counts inbound bytes arithmetically; `zero_source` only zeroes when the `Bytes` is uniquely owned (`try_into_mut`), so the receipt can over-claim if tungstenite shares the buffer. api/src/call/actor.rs:1190-, :586.
6. 20-clone limit is check-then-insert (race under concurrent uploads), not enforced by a DB constraint. api/src/http/voices.rs:70-77.
7. voice-engine `/tts` synthesizes the whole sentence before streaming (Chatterbox `generate` is not incremental), contradicting ADR section 3 "streamed as generated"; adds first-audio latency. voice-engine/app.py:~190.
8. Starlette's ServerErrorMiddleware re-raises after the 500 handler, so uvicorn logs a traceback (exception message text) at error level; a model exception message could carry input text. Consider a custom log filter. voice-engine/app.py:131-134.
9. Latency probe in local mode loads the model with keep_alive 5m and never unloads it (no call, so no wipe). api/src/http/engines.rs:143-175.
10. Shutdown window: `end_all` runs once; a ticket redeemed after the signal can still register a call that is never ended (axum stops accepting new connections, but upgrades in flight can race). api/src/main.rs:82-90, api/src/call/hub.rs:234-238.
11. Protocol-violation closes (1008/1009) send no `wiped` receipt although the wipe ran; UI shows "receipt missing". Matches the table but ADR/UX could say so. api/src/call/actor.rs:1160-1165.

## 10x story
Single-process RAM state (tickets, registry, Vow counts) is documented and enforced (1 replica); GPU cap via MAX_CALLS; unload thrash handled by refcount. No change needed.
