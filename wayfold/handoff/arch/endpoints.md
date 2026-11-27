# Wayfold API endpoints

Contract: `handoff/arch/openapi.yaml` (source of truth). All under `/api`, JSON, cookie `wayfold_session` required except login.
Errors: `application/problem+json` {type,title,status,detail,errors?}. Non-GET requires a matching `Origin` (else 403).

| # | Method | Path | Purpose | Key fields |
|---|---|---|---|---|
| 1 | POST | /api/auth/login | Sign in, set cookie | req {email,password}; 200 User; 401 bad creds; 422 invalid; 429 rate limit (Retry-After) |
| 2 | POST | /api/auth/logout | Delete session, clear cookie | 204; 401 |
| 3 | GET | /api/auth/me | Current user (app boot) | 200 {id,email,name}; 401 -> sign-in |
| 4 | GET | /api/map | SVG map geometry (Planner map; district list for Places/Discover Selects) | {city,width_m,height_m,projection,coast Ring,districts[{id,name,polygon,label}],roads[{id,name,class main/minor,line}],parks[],water_label}; points are [x,y] metres, y south; Cache-Control 1 h |
| 5 | GET | /api/places | Catalog table, stay picker (`kind=stay`) | q, kind*, district_id, tag* (any), max_price, sort (name/-name/kind/district/price/rating/duration/updated), limit<=500 (200), offset -> {items Place[], total (before paging)} |
| 6 | POST | /api/places | Create place (drawer) | PlaceInput (all fields) -> 201 Place; 409 duplicate name; 422 |
| 7 | PATCH | /api/places/{placeId} | Edit place (drawer) | any PlaceFields; `hours` replaces the week -> 200 Place; 404; 409 name; 422 |
| 8 | DELETE | /api/places/{placeId} | Delete place | 204; cascades out of saved plans (their plan_version bumps), trips using it as stay get stay null |
| 9 | GET | /api/trips | Trip cards (own trips, updated desc) | {items[{id,title,start_date,end_date,days,members[{id,name,color_index}],stop_count,conflict_count (null = not checked),stay_name,updated_at}]} |
| 10 | POST | /api/trips | Create trip (modal) | {title,start_date,days 1-7,daily_budget_cents,pace,mode,stay_place_id?} -> 201 Trip (plan_version 1, no members) |
| 11 | GET | /api/trips/{tripId} | Trip + party + shared intent (Planner panel, Discover, Party) | Trip {...settings, stay_name, plan_version, stop_count, conflict_count, intent[{tag,weight}], members Member[]} ; 404 also for other users' trips |
| 12 | PATCH | /api/trips/{tripId} | Trip settings (Party) | any TripFields -> Trip; lowering `days` drops stops on removed days and bumps plan_version; stay must be kind stay (422) |
| 13 | DELETE | /api/trips/{tripId} | Delete trip (card menu) | 204 |
| 14 | POST | /api/trips/{tripId}/members | Add traveler | {name, color_index?, earliest_start_min? (540), max_walk_m? (8000), interests?} -> 201 Member; 409 when 6 already |
| 15 | PATCH | /api/trips/{tripId}/members/{memberId} | Edit traveler / InterestGrid cell (debounced 400 ms) | any MemberFields; `interests` {tag: 0-3} MERGES (0 removes) -> Member (interests lists non-zero tags only) |
| 16 | DELETE | /api/trips/{tripId}/members/{memberId} | Remove traveler | 204 |
| 17 | GET | /api/trips/{tripId}/plan | Saved plan for Planner load / Reload after 409 | {version, saved_at (null before first save), layout, evaluation} |
| 18 | PUT | /api/trips/{tripId}/plan | Save plan (Save plan / Ctrl+S) | {version (the one the draft was based on), layout} -> Plan with version+1; 409 StalePlan; 422 bad layout |
| 19 | GET | /api/trips/{tripId}/rank | Discover ranking with breakdown | q, kind*, district_id, tag*, max_price, sort match/distance/rating, limit -> {items[{place,score 0-100,distance_m (straight line from stay, null w/o stay),breakdown{terms[{key interest/budget/distance/rating,value 0-100,weight,points}],members[{member_id,weight 0-3,value}]}}],total,party_has_interests}; stays excluded; points sum to score |
| 20 | POST | /api/trips/{tripId}/evaluate | Live check of the UNSAVED draft (debounced 150 ms) | {layout} -> Evaluation {days[{day_index,date,depart_min,return_min,spend_cents,walk_m,travel_min,stops[{place brief,arrive/start/leave_min,wait_min,pinned_start_min}],legs[{from/to_place_id (null = stay),mode,minutes,distance_m,walk_m}]}],conflicts[{code,severity,day_index,place_id,member_id,title,message}],satisfaction[{member_id,score}],least_happy_member_id,stay,totals} |
| 21 | POST | /api/trips/{tripId}/solve | Fold: propose a draft (not saved) | {seed? 0} -> {layout, evaluation, relaxed[{code daily_budget/walking_limit/earliest_start/pace,title}], stats{candidates,iterations}}; 422 Unsolvable |

## Shared shapes and units
- Layout = `{days: [{stops: [{place_id, pinned_start_min|null}]}]}`; `days.length` must equal trip.days; a place at most once; no stays; <= 12 stops/day (422 otherwise; pace is a warning, not a 422).
- Money `*_cents` integer (per traveler). Ratings `rating_tenths` 0-50. Distances `*_m` integer metres. Durations `*_min`.
- Times are integer **minutes from local midnight**: `ClockMin` 0-1439 for inputs (510 = 08:30); `DayMin` 0-2879 for computed
  times (>= 1440 = after midnight). Hours `close_min` up to 1800. UI formats/parses "HH:MM" in `format.ts`.
- Coordinates: places store `lat`/`lon` (WGS84, editable); every place also carries read-only `x_m`/`y_m` in the map's local
  metres, so the frontend never projects. `WeeklyHours` = 7 arrays (Monday first) of 0-2 `{open_min, close_min}`.
- Conflict `title` and `message` are ready to display. Conflict codes: closed, over_budget, too_much_walking, early_start,
  pace_exceeded, pinned_late, late_finish, no_stay (see ADR.md).
- Shared responses: Unauthorized 401, NotFound 404, Conflict 409, StalePlan 409, ValidationFailed 422, Unsolvable 422.
