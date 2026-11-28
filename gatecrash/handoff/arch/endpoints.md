FROZEN 2026-11-27 (ARCH) - contract changes now need an ADR note + lane heads-up.

# Gatecrash API endpoints

Contract: `handoff/arch/openapi.yaml` (source of truth). All under `/api`, JSON, cookie `gatecrash_session` required except login.
Errors: `application/problem+json` {type,title,status,detail,errors?}. Non-GET requires a matching `Origin` (else 403).
Problem `type` slugs the UI branches on (suffix of `https://example.com/problems/<slug>`): `bank-too-small` (409), `name-taken` (409),
`not-open` (409), `import-rejected` (422), `validation` (422), `payload-too-large` (413), `unsupported-media-type` (415), `not-found` (404).
Ride state: `Ride` is one shape everywhere {id,bank_id,bank_name,status active|ended,end_reason null|health|quit|abandoned,pips,health,score,streak,best_streak,gates,correct_count,accuracy,theta,se,rating,rating_pm,started_at,ended_at}.

| # | Method | Path | Purpose | Key fields |
|---|---|---|---|---|
| 1 | POST | /api/auth/login | Sign in, set cookie | req {email,password}; 200 User; 401 bad creds; 422 invalid; 429 rate limit (Retry-After) |
| 2 | POST | /api/auth/logout | Delete session, clear cookie | 204; 401 |
| 3 | GET | /api/auth/me | Current user (app boot) | 200 {id,email,name}; 401 -> sign-in |
| 4 | GET | /api/banks | Garage summary + Banks list + Progress select | 200 {items: Bank[] by name, last_ride: Ride\|null}; Bank {id,name,item_count,topics[{topic,count}],calibrated_count,calibrated_pct,response_count,ride_count,rating,rating_pm,best_rating,best_score,last_ride_at,last_calibrated_at,created_at} (rating fields null until ridden) |
| 5 | POST | /api/banks/validate | Import step 1: dry-run validate a file | body `text/csv` or `application/json` {items:[{stem,options[4],correct A-D,topic?,difficulty? (-3..3 or easy/medium/hard),explanation?}]}; max 1 MB / 2,000 rows; 200 {format,ok,total_rows,valid_rows,error_rows,topics,preview[<=8 ImportRow],errors[<=50 {row,field,message}],errors_more}; 413; 415; 422 file-level (unparseable, no header, 0 or > 2,000 rows) |
| 6 | POST | /api/banks?name= | Import step 2: commit (all-or-nothing) | same body as #5, `name` 1-80 query; 201 Bank; 409 name-taken; 422 import-rejected with errors `rows.<n>.<field>`; 413; 415 |
| 7 | GET | /api/banks/sample.csv | Download sample CSV | 200 text/csv attachment (header: stem,option_a..option_d,correct,topic,difficulty,explanation) |
| 8 | GET | /api/banks/{bank_id} | Bank detail header | 200 Bank; 404 |
| 9 | DELETE | /api/banks/{bank_id} | Delete bank + items + rides (cascade) | 204; 404 |
| 10 | GET | /api/banks/{bank_id}/items | Items table | query topic?, sort seq\|topic\|difficulty\|responses\|p_correct, order asc\|desc, limit 1-200 (50), offset; 200 {items[{id,seq,topic,stem,difficulty,difficulty_label,prior_difficulty,calibrated,responses,p_correct}],total,limit,offset}; never options/correct |
| 11 | POST | /api/banks/{bank_id}/recalibrate | Recalibrate difficulties (sync) | 200 {items_moved,largest_shift,mean_abs_shift,calibrated_count,responses_used,iterations,calibrated_at}; 404 |
| 12 | GET | /api/banks/{bank_id}/progress | Progress screen for a bank | 200 {bank_id,bank_name,current_rating,current_rating_pm,best_score,ride_count,rides: Ride[] oldest first, ended with >= 1 gate, last 500}; 404 |
| 13 | POST | /api/rides | Start a ride | req {bank_id, pips 1-10 (5)}; 201 {ride: Ride, presentation: Presentation}; other active ride -> abandoned; 404 bank; 409 bank-too-small (< 4 items); 422 |
| 14 | POST | /api/rides/{ride_id}/answers | Answer the open gate (idempotent) | req {presentation_id, lane 0-3, commit boost\|timeout, response_ms 0-600000}; 200 {replayed, outcome {presentation_id,seq,lane,commit,correct,correct_lane,points,early_bonus,explanation}, ride: Ride (health/streak/theta/se/rating after), next: Presentation\|null (null = ended)}; replay of an answered presentation -> stored result, `replayed: true`; 404 not in ride; 409 not-open; 422 |
| 15 | POST | /api/rides/{ride_id}/quit | End ride (Esc -> End ride) | 200 Ride (end_reason quit; open presentation discarded); idempotent on ended rides; 404 |
| 16 | GET | /api/rides/{ride_id} | Ride results | 200 {ride: Ride, trace[{n,rating,lo,hi,correct}], topics[{topic\|null,n,correct,accuracy}], gates[{presentation_id,seq,stem,options[4],topic,lane,correct_lane,correct,commit,response_ms,points,early_bonus,explanation}]}; works on active rides too (answered gates only); 404 |

Presentation (never contains correct lane, b or explanation): {id, seq, stem, options[4] in lane order A-D, topic, difficulty_label easy|medium|hard, speed_limit_kmh 50-130 step 10, gate_distance_m 260-520}.
Client timer: cruise m/s = speed_limit_kmh / 3.6; gate reached when travelled >= gate_distance_m; boost = 1.6x after commit. Send game-time `response_ms` (pauses excluded).
