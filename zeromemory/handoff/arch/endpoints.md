# Church of Zero Memory API endpoints (FROZEN, 18 REST + 1 WebSocket)

Contract: `handoff/arch/openapi.yaml` (source of truth). All under `/api`, JSON, cookie `zeromemory_session` required except login and health.
Errors: `application/problem+json` {type,title,status,detail,errors?}. Non-GET requires a matching `Origin` (else 403).
Durations `*_ms` and sizes `*_bytes` are integers. No endpoint accepts or returns conversation content.

| # | Method | Path | Purpose | Key fields |
|---|---|---|---|---|
| 1 | POST | /api/auth/login | Sign in, set cookie | req {email,password}; 200 User; 401 bad creds; 422 invalid; 429 rate limit (Retry-After) |
| 2 | POST | /api/auth/logout | Delete session, clear cookie (also closes the user's open call with 4003) | 204; 401 |
| 3 | GET | /api/auth/me | Current user (app boot) | 200 {id,email,name}; 401 -> sign-in |
| 4 | GET | /api/health | Liveness + top-bar mode chip (public, no engine probing) | 200/503 {status ok\|degraded, db, mode local\|sim, version, uptime_ms} |
| 5 | GET | /api/personas | User's personas by name (Call picker, Personas table) | 200 {items:[Persona]} max 100; Persona {id,name,tagline,greeting,system_prompt,model,temperature,expressiveness,voice_id,voice_name,created_at,updated_at} |
| 6 | POST | /api/personas | Create persona | req {name,system_prompt,model,voice_id, tagline?,greeting?,temperature? 0.8,expressiveness? 0.5}; 201 Persona; 409 duplicate name / limit-reached; 422 |
| 7 | PATCH | /api/personas/{id} | Edit any subset (last write wins) | req PersonaPatch (>= 1 field); 200 Persona; 404; 409 name; 422 (voice not visible to user) |
| 8 | DELETE | /api/personas/{id} | Delete persona (an open call keeps its RAM copy) | 204; 404 |
| 9 | GET | /api/voices | Presets then user's clones; never the blob | 200 {items:[Voice]}; Voice {id,name,kind builtin\|cloned,params{exaggeration,cfg_weight},conditioned_by chatterbox\|sim\|null,clip_duration_ms,is_fallback,persona_count,created_at} |
| 10 | POST | /api/voices | Clone from upload (multipart `file`, `name?`); clip RAM-only, zeroized | 201 Voice; 413 > 10 MB; 415 not wav/mp3/m4a/ogg/webm (sniffed); 422 duration outside 5-60 s; 409 20-clone limit; 503 voice engine down (local) |
| 11 | PATCH | /api/voices/{id} | Rename a clone | req {name}; 200 Voice; 404; 409 builtin-voice / duplicate; 422 |
| 12 | DELETE | /api/voices/{id} | Hard-delete clone + blob; its personas move to fallback (Warm) in one tx | 204; 404; 409 builtin-voice |
| 13 | GET | /api/voices/{id}/preview | "I will not remember this." in that voice | query expressiveness? 0-1 (0.5); 200 audio/wav PCM16 24 kHz; 404; 503 |
| 14 | GET | /api/engines | Mode, Ollama (reachable, version, models from tags), voice engine (stt/tts ready, device, watermark) | 200 EngineStatus {mode, ollama{url,reachable,version,models[{name,size_bytes,modified_at}],error}, voice_engine{...}, selectable_models[], wipe_unloads_model, checked_at} |
| 15 | PUT | /api/engines/mode | Switch local/sim for new calls (RAM only, resets on restart) | req {mode}; 200 {mode,changed_at}; 422 |
| 16 | POST | /api/engines/probe | Latency probe: one synthetic turn | req {model?}; 200 {mode,model,listen_ms,think_ms,speak_ms,first_audio_ms,measured_at}; 409 probe running; 503 engine down |
| 17 | POST | /api/calls/tickets | Single-use 30 s ticket bound to session + persona; all admission checks | req {persona_id}; 201 {ticket,ws_path,expires_at,ttl_ms,persona_id,mode}; 404; 409 call-active; 503 at-capacity / engine-unavailable |
| 18 | GET | /api/vow | Privacy evidence, polled 2 s | 200 {booted_at,mode,active_calls,calls[{ref,mine,elapsed_ms,audio_bytes,context_bytes,total_bytes}],wipes_since_boot,wipe_unloads_model,tables{allowlist,found,unexpected,missing,columns_match,matches,checked_at},logs{policy,level,request_bodies_logged,query_strings_logged,verified_at}} |
| WS | GET | /api/calls/ws?ticket= | The call: PCM16 16 kHz up, PCM16 24 kHz + JSON events down, wipe receipt last | See `handoff/arch/ws-protocol.md` (upgrade: Origin + session cookie + ticket; close codes 1000/1001/1008/1009/1011/4000-4003) |

Outside the contract (ops only): `GET /healthz` (template; container healthcheck, not proxied by nginx).
