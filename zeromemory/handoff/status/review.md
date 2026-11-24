# Review lane status
- Done: full read of call path (actor, hub, reply, engines/local, http/calls, auth, voices, vow), nginx, compose, voice-engine, web call session/audio/protocol. Fixes: mic stream leak, b64 422, e2e flake. Findings in handoff/review.md (0 High, 3 Medium, 8 Low).
- Last green: cargo build/clippy/test, pytest, npm check/lint/build, e2e 28/28.
- Not done: no deep read of domain/{vad,chunker,clip}, personas/engines CRUD handlers, Svelte screens beyond Call (cosmetic/token review skipped).
- Next: Backend to decide on Medium 1-3.
