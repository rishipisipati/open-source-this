# Ullage API endpoints (24)

Contract: `handoff/arch/openapi.yaml` (source of truth). All under `/api`, JSON, cookie `ullage_session` required except login.
Units: `*_gal` integer gallons, `*_micros` integer micro-dollars per gallon, `*_cents` integer cents, `*_minutes` integer, `*_m` integer metres, timestamps RFC3339 UTC. Errors: `application/problem+json` {type,title,status,detail,errors?}. Non-GET requires matching `Origin`.
Optimistic concurrency: loads carry `version`; PATCH/advance send it back, stale -> 409.

| # | Method | Path | Purpose | Key fields |
|---|---|---|---|---|
| 1 | POST | /api/auth/login | Sign in, set cookie | req {email,password}; 200 User; 401 bad creds; 429 rate limit |
| 2 | POST | /api/auth/logout | Delete session, clear cookie | 204 |
| 3 | GET | /api/auth/me | Current user (app boot) | {id,email,name}; 401 -> sign-in |
| 4 | GET | /api/sim/clock | Top-bar sim clock, Setup | {now,seed,step_count,plan_window{from,to},last_step} |
| 5 | POST | /api/sim/step | Advance sim (+1 h / +6 h) | req {hours 1..24}; returns SimClock with last_step{deliveries_landed,tanks_below_safety,tanks_run_dry,rack_prices_changed} |
| 6 | POST | /api/sim/reset | Reset to deterministic seed | req {seed?}; returns SimClock |
| 7 | GET | /api/inventory | Inventory grid | q: product,reorder_only,q,sort; {as_of,summary{runout_lt_12h,in_reorder_window,healthy},rows[{tank_id,site,product,gallons,capacity_gal,safety_gal,fill_pct,runout_at,minutes_to_runout,severity,reorder_window{opens_at,closes_at,open_now},sparkline{history[48],forecast[24]}}]} |
| 8 | GET | /api/sites/{siteId}/inventory | Site drawer chart + why | tanks[{...TankStatus,target_drop_gal,history[{at,gallons}],projection[],why{reading_gallons,reading_at,avg_rate_gal_per_hour,safety_gal,minutes_to_safety,minutes_to_runout}}] |
| 9 | GET | /api/best-buy | Ranked buying options | q: product_id,site_id,gallons=9000; options[{rank|null,terminal,supplier,contract_id,rack_price_id,rack/freight/tax/landed_micros,total_cents,allocation_gal,allocation_remaining_gal,rankable,excluded_reason,why{straight_m,road_factor_milli,road_m,freight_rate_micros_per_gal_km}}] |
| 10 | GET | /api/rack-prices/history | Best Buy 7-day sparklines | q: product_id,days=7; series[{terminal_id,supplier_id,points[{date,price_micros}]}] |
| 11 | GET | /api/rack-prices | Setup rack-price tab (today) | q: date?,product_id?; {date,items[RackPrice]} |
| 12 | PATCH | /api/rack-prices/{priceId} | Inline edit rack price | req {price_micros, multiple of 100}; 422 errors.price_micros |
| 13 | GET | /api/dispatch/board | Board lanes + tray | {now,window,snap_minutes,lanes[{truck{compartments},shift,used_minutes,shift_severity,loads[Load]}],unassigned[Load]} |
| 14 | POST | /api/plan/evaluate | SIGNATURE: stateless placement check (drag, 150 ms debounce) | req {load_id?,product_id,truck_id,start_at,terminal_id,supplier_id,drops[{site_id,compartments[{position,gallons}]}]}; {overall,trip{legs},drops[{arrival_at,runout_at,margin_minutes,runout_severity,ullage_at_arrival_gal,fits}],compartments[{position,capacity_gal,gallons,over_by_gal}],shift{used,limit,legal_max,severity},landed{rack,freight,tax,landed,best_landed,delta_vs_best_micros,total_cents,allocation_remaining_gal,severity,why},issues[{code,message,blocking}]} |
| 15 | POST | /api/loads/suggest | "Auto-suggest loads" | {created[Load],tanks_uncovered} |
| 16 | GET | /api/loads | Loads list + status counts | q: status,limit<=200,cursor; {counts{all,planned,dispatched,loaded,delivered},items[Load],next_cursor} |
| 17 | POST | /api/loads | Create unassigned load (Inventory/Best Buy) | req {product_id,terminal_id?,supplier_id?,drops[1..2]{site_id,compartments?}}; omitted source = best buy, omitted split = server split of target_drop_gal; 201 Load |
| 18 | GET | /api/loads/{loadId} | Load detail / Why drawer | {load,cost{rack/freight/tax/landed_micros,rack/freight/tax/total_cents},events[{from_status,to_status,at,user_name}],evaluation|null} |
| 19 | PATCH | /api/loads/{loadId} | Place / move / unassign (drop, Delete, Undo) | req {version,truck_id|null,start_at|null,terminal_id?,supplier_id?,drops?}; 409 stale/overlap/before now/not planned |
| 20 | POST | /api/loads/{loadId}/advance | Status advance | req {to: dispatched|loaded|delivered, version}; 409 invalid transition; delivered adds readings |
| 21 | GET | /api/products | Product filters | [{id,code,name,tax_micros_per_gal}] |
| 22 | GET | /api/sites | Setup Sites tab, Best Buy site picker | [{id,code,name,city,lat,lon,tanks[{id,product_id,capacity_gal,safety_gal,target_drop_gal}]}] |
| 23 | GET | /api/terminals | Setup Terminals tab (with contracts) | [{...,contracts[{id,supplier,product_id,period_start,period_end,allocation_gal,allocation_remaining_gal}]}] |
| 24 | GET | /api/trucks | Setup Trucks tab | [{id,code,capacity_gal,compartments[{position,capacity_gal}],shift|null}] |

Load (shared shape): {id,code "L-1042",status,version,product,terminal,supplier,truck_id|null,start_at|null,end_at|null,gallons,drops[{seq,site,tank_id,gallons}],compartments[{position,site_id,gallons}],landed_micros,total_cents,check_status green|amber|red|null,earliest_runout_at}.
Severity: green|amber|red everywhere (badge OK / WATCH / RUNOUT).
Not in the contract: `GET /healthz` (ops liveness probe outside `/api`, no UI; see ADR).
