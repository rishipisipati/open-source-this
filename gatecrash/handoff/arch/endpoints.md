FROZEN v2

FROZEN v2 2026-11-29 (ARCH; v1 frozen 2026-11-27). Every change vs v1 is listed in `changes-v2.md`; rules in ADR.md "v2".

# Gatecrash API endpoints

Contract: `handoff/arch/openapi.yaml` (source of truth). All under `/api`, JSON, cookie `gatecrash_session` required except login.
Errors: `application/problem+json` {type,title,status,detail,errors?}. Non-GET requires a matching `Origin` (else 403).
Problem `type` slugs the UI branches on (suffix of `https://example.com/problems/<slug>`): `bank-too-small` (409), `name-taken` (409),
`not-open` (409), `import-rejected` (422), `validation` (422), `payload-too-large` (413), `unsupported-media-type` (415), `not-found` (404).
Ride state: `Ride` is one shape everywhere {id,bank_id,bank_name,status active|ended,end_reason null|health|quit|abandoned|finished(v2),pips,health (both null in Speedrun, v2),score,streak,best_streak,gates,correct_count,accuracy,theta,se,rating,rating_pm,started_at,ended_at, (v2) mode classic|speedrun, course {seed,size,par_ms,is_default}|null, target_count, cleared_count, cleared_at, official_ms, penalty_ms, split_ms[], titles[]}.
New problem slugs: none (v2 422s use `validation` with `errors.tz` / `errors.seed`).

| # | Method | Path | Purpose | Key fields |
|---|---|---|---|---|
| 1 | POST | /api/auth/login | Sign in, set cookie | req {email,password}; 200 User; 401 bad creds; 422 invalid; 429 rate limit (Retry-After) |
| 2 | POST | /api/auth/logout | Delete session, clear cookie | 204; 401 |
| 3 | GET | /api/auth/me | Current user (app boot) | 200 {id,email,name}; 401 -> sign-in |
| 4 | GET | /api/banks | Garage summary + Banks list + Progress select | 200 {items: Bank[] by name, last_ride: Ride\|null}; Bank {id,name,item_count,topics[{topic,count}],calibrated_count,calibrated_pct,response_count,ride_count,rating,rating_pm,best_rating,best_score,last_ride_at,last_calibrated_at,created_at} (rating fields null until ridden); (v2) Bank + `fluency {new,learned,fluent,locked}` |
| 5 | POST | /api/banks/validate | Import step 1: dry-run validate a file | body `text/csv` or `application/json` {items:[{stem,options[4],correct A-D,topic?,difficulty? (-3..3 or easy/medium/hard),explanation?}]}; max 1 MB / 2,000 rows; 200 {format,ok,total_rows,valid_rows,error_rows,topics,preview[<=8 ImportRow],errors[<=50 {row,field,message}],errors_more}; 413; 415; 422 file-level (unparseable, no header, 0 or > 2,000 rows) |
| 6 | POST | /api/banks?name= | Import step 2: commit (all-or-nothing) | same body as #5, `name` 1-80 query; 201 Bank; 409 name-taken; 422 import-rejected with errors `rows.<n>.<field>`; 413; 415 |
| 7 | GET | /api/banks/sample.csv | Download sample CSV | 200 text/csv attachment (header: stem,option_a..option_d,correct,topic,difficulty,explanation) |
| 8 | GET | /api/banks/{bank_id} | Bank detail header | 200 Bank; 404 |
| 9 | DELETE | /api/banks/{bank_id} | Delete bank + items + rides (cascade) | 204; 404 |
| 10 | GET | /api/banks/{bank_id}/items | Items table | query topic?, sort seq\|topic\|difficulty\|responses\|p_correct, order asc\|desc, limit 1-200 (50), offset; 200 {items[{id,seq,topic,stem,difficulty,difficulty_label,prior_difficulty,calibrated,responses,p_correct, fluency new\|learned\|fluent\|locked (v2)}],total,limit,offset}; (v2) sort also `fluency`; never options/correct |
| 11 | POST | /api/banks/{bank_id}/recalibrate | Recalibrate difficulties (sync) | 200 {items_moved,largest_shift,mean_abs_shift,calibrated_count,responses_used,iterations,calibrated_at}; 404 |
| 12 | GET | /api/banks/{bank_id}/progress | Progress screen for a bank | 200 {bank_id,bank_name,current_rating,current_rating_pm,best_score,ride_count,rides: Ride[] oldest first, ended with >= 1 gate, last 500}; 404 |
| 13 | POST | /api/rides | Start a ride (v2: Classic or Speedrun; R-restart = same call) | req {bank_id, pips 1-10 (5, Classic only), (v2) mode classic\|speedrun (classic), seed 1-999999 (1 = default course), new_course bool, tz IANA}; 201 {ride: Ride, presentation: Presentation}; other active ride -> abandoned; 404 bank; 409 bank-too-small (< 4 items); 422 (bad tz, seed + new_course) |
| 14 | POST | /api/rides/{ride_id}/answers | Answer the open gate (idempotent) (v2 changed) | req {presentation_id, lane 0-3, commit boost\|timeout, response_ms 0-600000, (v2) paused_ms 0-600000 (0)}; 200 {replayed, outcome {presentation_id,seq,lane,commit,correct,correct_lane,points,early_bonus,explanation, (v2) gate_ms,penalty_ms 0\|5000,rematch,rematch_in 3-5\|null}, (v2) events {pip_restored,finish_line,split: Split\|null,fluency: level\|null,freeze_earned} (empty on replay), ride: Ride (health/streak/theta/se/rating after), next: Presentation\|null (null = ended)}; replay of an answered presentation -> stored result, `replayed: true`; 404 not in ride; 409 not-open; 422 |
| 15 | POST | /api/rides/{ride_id}/quit | End ride (Esc -> End ride; v2: Classic "Finish" after the finish line) | 200 Ride (end_reason quit, or (v2) finished when cleared_at is set; open presentation discarded); idempotent on ended rides; 404 |
| 16 | GET | /api/rides/{ride_id} | Ride results | 200 {ride: Ride, trace[{n,rating,lo,hi,correct}], topics[{topic\|null,n,correct,accuracy}], gates[{presentation_id,seq,stem,options[4],topic,lane,correct_lane,correct,commit,response_ms,points,early_bonus,explanation, (v2) gate_ms,penalty_ms,rematch,rematch_in}], (v2) run {medal,attempt,is_pb,pb_before_ms,pb_delta_ms,splits[Split],sum_of_best_ms,next_medal,newly_fluent,fluency,titles}}; works on active rides too (answered gates only); 404. Run card + Classic end |

Presentation (never contains correct lane, b or explanation): {id, seq, stem, options[4] in lane order A-D, topic, difficulty_label easy|medium|hard, speed_limit_kmh 50-130 step 10, gate_distance_m 260-520}.
Client timer: cruise m/s = speed_limit_kmh / 3.6; gate reached when travelled >= gate_distance_m; boost = 1.6x after commit. Send game-time `response_ms` (pauses excluded).
| 17 | GET | /api/garage?tz= | (v2) Garage streak + nudge | 200 {streak {current_days,best_days,freezes 0-3,today_done,at_risk,local_date,tz}, nudge {text,bank_id,mode,seed}\|null}; 422 bad tz |
| 18 | GET | /api/banks/{bank_id}/courses | (v2) Course picker + records | 200 {bank_id, items: Course[] default (seed 1) first}; Course {seed,size,par_ms,is_default,medal_ms{diamond,gold,silver,bronze},record {attempts,pb_ms,pb_ride_id,pb_at,medal,sum_of_best_ms,best_split_ms[]}\|null,next_medal {medal,target_ms,gap_ms}\|null,runs[<=50 {ride_id,attempt,official_ms,medal,ended_at}]}; 404 |
| 19 | GET | /api/banks/{bank_id}/courses/{seed}/ghost | (v2) PB ghost timeline | 200 {bank_id,seed,pb {ride_id,official_ms,split_ms[],gates[{seq,t_ms cumulative,correct}]}\|null}; derived from the PB ride's presentations; 404 bank |
| 20 | GET | /api/trophies | (v2) Trophy room | 200 {medals{diamond,gold,silver,bronze} (courses by best medal), titles[{title,count}], banks[{bank_id,bank_name,item_count,fluency,courses: Course[]}]} |

(v2) Presentation also has `timeout_ms` (gate cap), `curve` (-1..1, 0 = straight), `rematch` (bool). Still never the correct lane, b or explanation.
(v2) Split {index 1-5, cleared, elapsed_ms, split_ms, pb_delta_ms\|null (negative = ahead), best}. Split k ends when cleared_count reaches k*ceil(n/5).
(v2) Timing: gate_ms = clamp(answered_at - (served_at + 1 s) - paused_ms, 300, timeout_ms); official_ms = sum(gate_ms + penalty_ms). Client clock is display only; send `paused_ms` for pauses/overlays inside a gate; show the next card no earlier than the answer response (the 1 s lead covers the boost to the previous gate).
