# Hashmark API endpoints

Contract: `handoff/arch/openapi.yaml` (source of truth). All under `/api`, JSON, cookie `hashmark_session` required except login.
Errors: `application/problem+json` {type,title,status,detail,errors?}. Non-GET requires a matching `Origin` (else 403).

| # | Method | Path | Purpose | Key fields |
|---|---|---|---|---|
| 1 | POST | /api/auth/login | Sign in, set cookie | req {email,password}; 200 User; 401 bad creds; 422 invalid; 429 rate limit (Retry-After) |
| 2 | POST | /api/auth/logout | Delete session, clear cookie | 204; 401 |
| 3 | GET | /api/auth/me | Current user (app boot) | 200 {id,email,name}; 401 -> sign-in |

## Domain (Hashmark). UI "session" = API `match`. All times integer ms (`*_ms`). Contract details/examples: openapi.yaml.
Every domain endpoint: 401 if not signed in, 404 unknown id, 422 invalid body/query (field `errors`).

| # | Method | Path | Purpose | Key fields |
|---|---|---|---|---|
| 4 | GET | /api/matches | Sessions library | ?q, ?kind=video\|sim; 200 {items: Match[], limits{max_upload_bytes}} |
| 5 | POST | /api/matches | New session | {name, opponent?, played_on?, kind, sim_variant (match\|drill), seed (u32, sim), code_window_id?}; 201 Match (sim: duration+periods derived) |
| 6 | GET | /api/matches/{matchId} | Session header / player setup | Match {kind, seed, duration_ms\|null, has_video, periods[{period,start_ms,end_ms}], instance_count} |
| 7 | PATCH | /api/matches/{matchId} | Rename, switch window, report video duration | {name?, opponent?, played_on?, code_window_id?, duration_ms? (video only; clamps instances)} |
| 8 | DELETE | /api/matches/{matchId} | Delete session + footage + instances (+ its clips) | 204 |
| 9 | PUT | /api/matches/{matchId}/video | Upload footage (multipart `file`) | 200 Match; 409 sim match; 413 over cap; 415 not mp4/webm/mov |
| 10 | GET | /api/matches/{matchId}/video | Stream footage with Range | 200 whole / 206 partial (Content-Range) / 416; binary (tests check status only) |
| 11 | GET | /api/matches/{matchId}/sim/frames | Sim positions for a window | ?from_ms, ?span_ms<=60000; {t0_ms, hz=10, frame_count, entity_count=23, positions_cm flat [x,y]*, possession[]}; 409 video |
| 12 | GET | /api/matches/{matchId}/practice-score | "Check my coding" | ?tolerance_ms=1500; {precision, recall, mean_offset_ms, matched_count, missed: TrueEvent[], extra[]}; 409 video |
| 13 | GET | /api/code-windows | Window list / selects | [{id, name, button_count, match_count, updated_at}] |
| 14 | POST | /api/code-windows | New window | CodeWindowWrite {name, buttons[], label_groups[{name, labels[]}]} or {name, from_template: football}; 201 CodeWindow |
| 15 | GET | /api/code-windows/{codeWindowId} | Full window document | {id, name, version, buttons[{id, name, kind, hotkey, color_token, lead_ms, lag_ms, exclusive_group, sim_event}], label_groups[{id, name, labels[{id, name, hotkey, color_token}]}]} |
| 16 | PUT | /api/code-windows/{codeWindowId} | Save whole document | same + version; array order = position; id = update, no id = create, missing = archived; 409 stale version; 422 hotkey clash/J,K,L |
| 17 | DELETE | /api/code-windows/{codeWindowId} | Archive window | 204; instances keep their codes |
| 18 | GET | /api/matches/{matchId}/instances | Timeline lanes / instance list | ?button_id (repeat), ?from_ms, ?to_ms; Instance[] by start_ms {id, button_id, code_name, color_token, kind, t_ms, start_ms, end_ms\|null, labels[], notes} |
| 19 | POST | /api/matches/{matchId}/instances | Button press (server windows/toggles/labels) | {button_id, t_ms} or {button_id, start_ms, end_ms, label_ids?, notes?} (manual/undo); label: target_instance_id?; 200 InstanceChange {action created\|started\|stopped\|labelled\|unlabelled, adjusted, primary_id, instances[]} |
| 20 | PATCH | /api/instances/{instanceId} | Trim / labels / notes | {start_ms?, end_ms?, label_ids? (one per group), notes?}; 200 InstanceChange (adjusted=true -> "saved with the server's timing") |
| 21 | DELETE | /api/instances/{instanceId} | Delete instance | 204 (undo = #19 with start/end/labels) |
| 22 | GET | /api/matches/{matchId}/matrix | Codes x labels matrix | {label_groups[], rows[{button_id, code_name, color_token, total, no_label, cells[{label_id, count, duration_ms}]}], column_totals[], grand_total} |
| 23 | POST | /api/matches/{matchId}/sorter | Evaluate sorter query (read-only) | {conditions[{join and\|or, negate, ref code\|label\|any_label, id}], from_ms?, to_ms?, period? 1\|2\|3}; 200 {description "Shot AND Right AND NOT Blocked, 2nd half", count, total_duration_ms, instances[]} |
| 24 | GET | /api/playlists | Playlists list | [{id, name, clip_count, total_duration_ms, updated_at}] |
| 25 | POST | /api/playlists | New playlist ("Save as playlist") | {name, instance_ids?[]}; 201 Playlist |
| 26 | GET | /api/playlists/{playlistId} | Editor / Present | Playlist {id, name, updated_at, items[PlaylistItem]} |
| 27 | PATCH | /api/playlists/{playlistId} | Rename | {name}; 200 Playlist |
| 28 | DELETE | /api/playlists/{playlistId} | Delete playlist | 204 |
| 29 | POST | /api/playlists/{playlistId}/items | Add clips / undo remove | {position?, items[{instance_id, start_ms?, end_ms?, title?, telestration?}]}; 200 Playlist |
| 30 | PUT | /api/playlists/{playlistId}/order | Reorder clips | {item_ids[] permutation}; 200 Playlist; 409 not a permutation |
| 31 | PATCH | /api/playlist-items/{itemId} | Trim / retitle / telestrate clip | {start_ms?, end_ms?, title?, telestration: {at_ms, show_ms, shapes[{type arrow\|line\|circle\|text\|pen, color, width 2\|4\|6, points[] in 1000x562, text?}]}\|null}; 200 Playlist |
| 32 | DELETE | /api/playlist-items/{itemId} | Remove clip | 204 (positions close the gap) |

Total: 32 operations (3 auth + 29 domain), cap 40.
