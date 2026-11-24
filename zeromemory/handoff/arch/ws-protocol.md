# Call WebSocket protocol v1 (`/api/calls/ws?ticket=`), FROZEN

Shared contract for the frontend and backend lanes. One socket = one call = one call actor in API RAM.
Nothing in this protocol is ever persisted or logged; text fields exist only in transit and in RAM.

## 1. Opening
1. `POST /api/calls/tickets {persona_id}` -> 201 `{ticket, ws_path, ttl_ms: 30000}`. All admission errors
   (404 persona, 409 call-active, 503 at-capacity / engine-unavailable) surface here as problem+json.
2. `new WebSocket(location.origin.replace(/^http/, 'ws') + ws_path)`; `binaryType = 'arraybuffer'`.
3. Upgrade checks, in order (an HTTP error before 101; browsers only see a failed socket, so step 1 is
   where the UI learns why): `Origin` in `ZEROMEMORY_APP_ORIGINS` else **403**; valid session cookie
   else **401**; ticket exists, unexpired, unused, and bound to this session's token hash else **401**;
   ticket is consumed atomically (single use) before the 101. Re-checks one-call-per-user and capacity
   (**409** / **503**) for the race between ticket and upgrade.
4. Server sends `state: connecting` at once, then waits for `start` (10 s, else close 1008).

## 2. Frames
- Text frames are JSON objects with a `type`; max 4 KiB inbound. Unknown `type`: `error bad_message`
  (non-fatal); unparsable JSON or a frame over limit: close 1008 / 1009.
- **Client -> server binary = mic audio**: raw PCM16 LE, mono, 16 kHz, no header. 20 ms = 320 samples
  = 640 bytes (send exactly that; server accepts even lengths 2..3200 B). The AudioWorklet downsamples
  from the context rate itself (do not rely on `AudioContext({sampleRate})`; Firefox refuses mixed rates).
  Capture with `echoCancellation`, `noiseSuppression`, `autoGainControl` true (barge-in depends on AEC).
- **Server -> client binary = agent audio**: 12-byte header + PCM16 LE mono 24 kHz (Chatterbox native).

| Offset | Size | Field | Meaning |
|---|---|---|---|
| 0 | u8 | `version` | `1` |
| 1 | u8 | `flags` | bit0 = last chunk of the utterance; bit1 = first chunk of a sentence |
| 2 | u16 LE | `sentence` | 0-based sentence index within the utterance (maps to `caption.sentence_ends`) |
| 4 | u32 LE | `utterance_id` | agent utterance, 1 = greeting, +1 per reply; never reused in a call |
| 8 | u32 LE | `seq` | chunk sequence within the utterance, from 0, no gaps |
| 12 | ... | samples | 960 samples (40 ms) typical; last chunk may be shorter |

Client plays chunks in `seq` order with ~100 ms initial jitter buffer; it **drops every chunk whose
`utterance_id` <= the last `interrupted.utterance_id`**, and any chunk of an utterance it already finished.

## 3. Client -> server control messages
| type | fields | effect |
|---|---|---|
| `start` | `protocol: 1`, `turn_mode: "auto"\|"ptt"` (default auto) | Begin. `auto` = VAD endpointing; `ptt` = audio counts only between ptt_begin/end |
| `mute` / `unmute` | - | Server discards (zeroes) mic frames and resets VAD while muted; client should also stop sending |
| `ptt_begin` | - | Gate open now; if agent is speaking, barge-in immediately (no 200 ms wait) |
| `ptt_end` | - | Immediate end of turn (skips the 600 ms silence wait) |
| `say` | `text` (1-500 chars) | Typed user turn (sim mode, accessibility). Bypasses STT; interrupts the agent if speaking. Max 1/s |
| `played` | `utterance_id` | Playback of that utterance finished locally; lets the server go `listening` exactly (else it estimates) |
| `hangup` | - | End the call: wipe, receipt, close 1000 |

## 4. Server -> client events
| type | fields |
|---|---|
| `ready` | `call_id` (random, per call), `persona: {id, name}`, `mode`, `in_rate: 16000`, `out_rate: 24000`, `limits: {idle_ms: 300000, max_call_ms: 3600000, say_max_chars: 500}` |
| `state` | `state`: `connecting`\|`listening`\|`thinking`\|`speaking`\|`interrupted`\|`wiping`; `at_ms` (since `ready`); `utterance_id` on speaking/interrupted |
| `vad` | `speech: bool` (transitions only; a hint, the UI's level meter stays local) |
| `caption` | `role: "user"\|"agent"`, `utterance_id` (user utterances count separately from 1), `text` (full text so far, replace, not append), `final: bool`, agent only: `sentence_ends: [int]` (UTF-16 offsets where each chunked sentence ends), `interrupted: bool` on a final agent caption |
| `metrics` | `turn`, `eos_to_first_audio_ms`, `stt_ms`, `llm_first_sentence_ms`, `tts_first_chunk_ms` (once per reply, at first audio) |
| `resident` | `audio_bytes`, `context_bytes`, `context_tokens`, `context_cap_tokens`, `turns` (every 1 s while open; drives "This call" facts) |
| `error` | `code`, `message` (fixed copy, never content), `fatal: bool`. Codes: `bad_message`, `rate_limited`, `stt_failed`, `llm_failed`, `tts_failed`, `model_missing`, `engine_unavailable`, `internal` |
| `wiped` | the receipt (section 6); always the last message |

Spoken vs unspoken caption text: the sentence of the chunk currently playing is `k`, so spoken =
`text.slice(0, sentence_ends[k])`. User partial captions: sim mode sends one mid-utterance; local mode
only when `ZEROMEMORY_STT_PARTIALS=true` (re-runs STT on the growing buffer each 1 s). Finals always.

## 5. Turn engine (server, numbers are defaults in config)
- VAD per 20 ms frame: RMS dBFS vs adaptive noise floor (EMA over non-speech frames). Speech if
  > floor + 10 dB and > -50 dBFS. Onset after 3 speech frames (60 ms), with 200 ms pre-roll kept.
  End of speech after 600 ms silence; forced at 30 s utterance length.
- Barge-in while `speaking`: speech > floor + 16 dB for >= 200 ms (stricter: residual echo), or
  `ptt_begin`, or `say`. Server cancels the LLM stream (drops the HTTP stream, Ollama stops generating)
  and TTS, purges queued outbound chunks, sends `state interrupted` then `state listening`, and keeps
  the interrupting speech (pre-roll) as the next user utterance.
- Context keeps an interrupted reply only up to the sentences whose audio had started playing
  (estimated from wall clock since its first chunk minus 100 ms jitter buffer), marked as cut off.
- Sentence chunker: cut the token stream at `. ! ? ...` + whitespace once >= 20 chars (first sentence: >= 8
  chars, to start audio sooner), or at `, ; :` after 120 chars, hard cut at 250 chars. One TTS request per sentence.
- `speaking` -> `listening` on `played` for the last utterance, or estimated playback end + 500 ms.

## 6. Ending: what is zeroed, in what order
Wipe receipt (`wiped`): `reason` (`hangup`|`idle_timeout`|`max_duration`|`server_shutdown`|
`engine_failure`|`session_ended`), `duration_ms` (ready -> wipe start), `turns` (user utterances that got
a reply started; greeting not counted), `audio_bytes_zeroed` (cumulative PCM in + out zeroized during the
whole call, including per-turn zeroing), `context_tokens_dropped` (context size at wipe: Ollama's last
prompt_eval_count + eval_count; sim: chars / 4), `model_cache`: `unloaded` (keep_alive 0 accepted),
`deferred` (another open call uses that model; unloaded when the last one ends), `kept`
(ZEROMEMORY_WIPE_UNLOADS_MODEL=false), `not_supported` (unload request failed or timed out), `sim`.

During the call (every cause): each utterance buffer is zeroized right after STT returns; each outbound
PCM chunk after it is written to the socket; transient STT/LLM strings are `Zeroizing` and dropped at turn end.

Wipe steps, always in this order, run by the actor (W1-W7):
- **W1** stop intake: ignore further frames; send `state wiping` (if the socket is open).
- **W2** cancel in-flight STT / LLM / TTS tasks and await them (so no task still holds a buffer).
- **W3** drain + zeroize channels: inbound mic queue, TTS sentence queue, outbound audio queue.
- **W4** zeroize audio buffers: capture ring, current utterance, pre-roll, partial TTS chunk (full capacity).
- **W5** count tokens, then zeroize every context message (system prompt copy included) and the persona copy; clear.
- **W6** model cache: local + setting on + no other call on the model -> POST Ollama `/api/generate`
  `{model, keep_alive: 0}` (2 s timeout).
- **W7** send `wiped` (if open), close the socket, drop the actor; registry removes the entry and adds 1
  to wipes_since_boot. Logs get one event: `call_wiped` with the counts and reason, no ids of user or persona.

| End cause | Trigger | Steps | Receipt | Close |
|---|---|---|---|---|
| hangup | `hangup` message | W1-W7 | sent | 1000 |
| socket drop | read error / close frame / no pong 15 s (ping every 5 s) | W1-W6, W7 without send | not delivered (UI shows "receipt missing") | - |
| idle timeout | no speech onset or `say` for 300 s (muted time counts) | W1-W7 | sent, `idle_timeout` | 4000 |
| max length | 3,600 s since `ready` | W1-W7 | sent, `max_duration` | 4001 |
| engine failure | fatal STT/LLM/TTS error (after one retry for the sentence) | W1-W7 | sent, `engine_failure` | 4002 |
| session ended | logout, session expiry or user deleted | W1-W7 | sent, `session_ended` | 4003 |
| server shutdown | SIGTERM / Ctrl-C | W1-W7 (W6 timeout 1 s; all actors in parallel, 5 s budget) | sent, `server_shutdown` | 1001 |
Other closes: 1008 protocol violation (no `start` in 10 s, unparsable JSON), 1009 frame too large, 1011
internal error (still runs W1-W7 first). Mic frames outside the PTT gate are discarded, not a violation.

Client duties on any end: clear captions at wipe start, stop mic tracks, close the AudioContext (drops
worklet and playback buffers), drop the receipt from state after the hold. Wait 3 s for `wiped` after `hangup`.

## 7. One turn with barge-in
```
Browser                         API call actor                     Ollama / voice-engine
  |-- PCM 640 B x N ------------->| VAD onset ... 600 ms silence      |
  |<-- state thinking ------------| utterance -> POST /stt ---------->| (sim: fixed phrase)
  |                               | zeroize utterance buffer  <-------| {text}
  |<-- caption user final --------| context += user text              |
  |                               |-- /api/chat stream -------------->|
  |<-- caption agent (partial) ---|<-- tokens ------------------------|
  |                               | sentence 0 complete -> POST /tts ->|
  |<-- state speaking u=7 --------|<-- PCM 24k stream ----------------|
  |<-- [bin u=7 s=0 seq=0..] -----| metrics (eos_to_first_audio_ms)   |
  |<-- caption agent ends=[41] ---| sentence 1 -> POST /tts --------->|
  |-- PCM (user talks over) ----->| barge-in: >= 200 ms at floor+16dB |
  |                               | cancel chat stream + TTS -------->| (connections dropped)
  |                               | purge outbound u=7, zeroize      |
  |<-- state interrupted u=7 -----|                                   |
  |   drop chunks u<=7, stop audio|                                   |
  |<-- caption agent final, interrupted |  context keeps sentence 0 only |
  |<-- state listening -----------| user speech continues (pre-roll)  |
```
