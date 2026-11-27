# Switchyard API endpoints

Contract: `handoff/arch/openapi.yaml` (source of truth). All under `/api`, JSON, cookie `switchyard_session` required except login.
Errors: `application/problem+json` {type,title,status,detail,errors?}. Non-GET requires a matching `Origin` (else 403).

| # | Method | Path | Purpose | Key fields |
|---|---|---|---|---|
| 1 | POST | /api/auth/login | Sign in, set cookie | req {email,password}; 200 User; 401 bad creds; 422 invalid; 429 rate limit (Retry-After) |
| 2 | POST | /api/auth/logout | Delete session, clear cookie | 204; 401 |
| 3 | GET | /api/auth/me | Current user (app boot) | 200 {id,email,name}; 401 -> sign-in |
| 4 | GET | /api/journeys | Journeys table | [JourneyListItem {id,name,status,live_version,has_unpublished_changes,entered_7d,converted_7d,entered_daily[7] oldest first,updated_at}] |
| 5 | POST | /api/journeys | New journey modal | req {name, graph?} (starter graph is a frontend constant using ids from GET /templates); 201 Journey; 409 dup name |
| 6 | GET | /api/journeys/{id} | Load canvas | Journey {..., revision, active_enrollments, graph, validation{valid,issues[]}, versions[]} |
| 7 | PUT | /api/journeys/{id} | Save draft (canvas autosave) | req {name, graph, revision}; 200 Journey (invalid graphs ARE saved, issues returned); 409 stale revision |
| 8 | POST | /api/journeys/{id}/publish | Publish vN | req {revision}; 201 {journey_id,status,version,previous_version_active}; 422 GraphInvalid {validation}; 409 stale/unchanged |
| 9 | POST | /api/journeys/{id}/status | Pause / resume | req {status: paused\|live}; 200 Journey (active_enrollments for the toast); 409 bad transition (draft, same state) |
| 10 | GET | /api/journeys/{id}/versions/{version} | Version history read-only view | JourneyVersion {version,published_at,published_by,node_count,active_enrollments,graph} |
| 11 | POST | /api/journeys/{id}/simulate | SIGNATURE dry-run (debounced 150 ms) | req {graph (draft), source {kind:real} \| {kind:simulator,profiles 10..5000,seed}, trace_profile_id?}; 200 {ran, validation, meta{window_from,window_to,events_replayed,profiles_total,profiles_replayed,elapsed_ms}, totals{entered,converted,sent,suppressed,deferred}, nodes[{node_id,entered,sent,suppressed,deferred,in_progress}], edges[{from,port,to,count,share}], suppression_reasons[{reason,count}], holdouts[{node_id,treat,held,uplift{estimate,ci_low,ci_high,confidence,method,sufficient_data}\|null}], trace_candidates[≤25], trace\|null} |
| 12 | GET | /api/segments | Segments list + Entry/Split selects | [Segment {id,name,description,rules,profile_count,updated_at}] |
| 13 | POST | /api/segments | New segment | req SegmentInput {name,description?,rules RuleGroup}; 201 Segment; 409 dup name; 422 rule errors keyed `rules.conditions.N.field` |
| 14 | PUT | /api/segments/{id} | Save segment | req SegmentInput; 200 Segment |
| 15 | POST | /api/segments/preview | Live audience (debounced 150 ms) | req {rules}; 200 {count,total_profiles,sample[≤10 ProfileSummary]} |
| 16 | GET | /api/templates | Messages tabs, Message node select | ?channel=email\|sms\|push; [Template {id,name,channel,subject\|null,body,updated_at}] |
| 17 | POST | /api/templates | New template | req TemplateInput {name,channel,subject (null for sms),body}; 201; 422 parse error with line/col in detail |
| 18 | PUT | /api/templates/{id} | Save template | req TemplateInput; 200; 409 channel change while referenced |
| 19 | POST | /api/templates/preview | Server-side render (Messages pane, Message drawer) | req {channel,subject,body,profile_id}; 200 {ok,subject,body,errors[{field,line,column,message}]}; 404 profile |
| 20 | GET | /api/guardrails | Guardrails panel, Message drawer summary | {frequency_cap{enabled,max_messages,window_hours}, quiet_hours{enabled,start "HH:MM",end,channels[]}, default_timezone, updated_at} |
| 21 | PUT | /api/guardrails | Save guardrails | req GuardrailsInput; 200 Guardrails |
| 22 | GET | /api/profiles | Profiles table, trace profile picker | ?q&page&page_size(≤100, default 50); {items[ProfileSummary {id,external_id,name,email,plan,country,timezone,signed_up_at,sessions_7d}],total,page,page_size} |
| 23 | GET | /api/profiles/{id} | Profile detail | {profile (+phone,attributes,created_at,last_event_at), recent_events[≤20], memberships[{enrollment_id,journey_id,journey_name,version,status,current_node_id,current_node_title,holdout_arm,entered_at,completed_at,converted_at}], outbox[≤50 OutboxItem]} |
| 24 | GET | /api/profiles/{id}/trace | Live explain-trace drawer | ?journey_id (required); Trace {source:live,version,steps[{at,node_id,node_type,node_title,outcome,port,text,predicates[{text,passed}],reason,caused_by_outbox_id,deferred_until}]}; 404 never entered |
| 25 | POST | /api/events | Event ingest (session auth for the demo) | req {events[1..1000 {profile (external id),name,ts?,props?,traits?,client_id?}]}; 202 {accepted,duplicates,profiles_created} |
| 26 | GET | /api/catalog | Event + attribute pickers (rule builder, Entry trigger, Wait event) | {events[name], attributes[{key,type}]} |

Graph JSON (`Graph`): `{goal: {event, within_days} | null, nodes: [{id, type, title, position{x,y}, config}], edges: [{from, port, to}]}`.
Node `config` by `type`: entry `{segment_id|null, trigger_event|null, re_entry: never|after_exit}` · message `{template_id}` ·
delay `{amount, unit: minutes|hours|days}` · split `{rule: RuleGroup}` · wait `{event, timeout: Duration, event_label, timeout_label}` ·
holdout `{percent 1..50, seed}` · exit `{reason}`. Output ports: entry/message/delay `out`; split `yes`,`no`; wait `event`,`timeout`;
holdout `treat`,`held`; exit none. Each output port has exactly one edge; a node has one input (entry none).
RuleGroup: `{combinator: and|or, conditions: [attribute{attribute,operator,value} | event_count{event,operator gte|lte|eq,count,within_days} | group{combinator,conditions[no groups]}]}`.
All numbers in responses are computed by the API (counts, shares, rates, CI); the frontend only formats.
