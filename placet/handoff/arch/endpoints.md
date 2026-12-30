# Placet API endpoints (FROZEN, 22 operations)

Contract: `handoff/arch/openapi.yaml` (source of truth; every op needs an `expect()` test). Rules: `handoff/arch/ADR.md`.
All under `/api`, JSON, cookie `placet_session` required except login. Errors: `application/problem+json`
{type,title,status,detail,errors?}. Non-GET requires a matching `Origin` (else 403). Offsets = UTF-16 code units, `[start,end)`.
Rates = basis points (`*_bp`, null when denominator < 5). Durations = minutes. Every computed value comes from the API.

| # | Method | Path | Purpose (screen) | Key fields |
|---|---|---|---|---|
| 1 | POST | /api/auth/login | Sign in, set cookie (Sign-in) | req {email,password}; 200 User {id,email,name,role}; 401; 422; 429 Retry-After |
| 2 | POST | /api/auth/logout | Sign out (user menu) | 204; 401 |
| 3 | GET | /api/auth/me | Current user incl. `role` (app boot, user menu) | 200 User; 401 -> sign-in |
| 4 | GET | /api/users | Staff list for the "User" filter (Audit log) | 200 [UserRef {id,name,role}] |
| 5 | GET | /api/cases | Worklist page (Worklist) | q: status=open\|with_physician\|waiting_on_info\|decided, urgency, policy_id, mine, sla, q, sort=due_at (default)\|-due_at\|received_at\|-received_at, limit<=200, offset<=10000; 200 {as_of,total,counts{open,with_physician,waiting_on_info,decided},items[CaseSummary{id,member,service_name,cpt_codes,icd10_codes,urgency,status,recommendation,policy,received_at,sla{due_at,state},assignee,decided_at}]} |
| 6 | POST | /api/cases | New request (Worklist modal) | req {member_id M-000000,age,sex F\|M\|U,urgency,cpt_codes[],icd10_codes[],provider_name?,policy_id? (null = match by CPT prefix),documents[{kind,title?,document_date?,text}]}; 201 CaseDetail; 422 (policy_id: no match) |
| 7 | GET | /api/cases/{caseId} | Case review payload (Case review) | 200 CaseDetail {id,version,status,as_of,member,...,sla,assignee,allowed_actions[],editable,policy{id,name,disclaimer,version_id,version,tree},documents[{id,kind,title,document_date,text}],evaluation,decisions[]}; 404 |
| 8 | POST | /api/cases/{caseId}/evaluate | Live preview, saves nothing (debounced 150 ms while an override is pending) | req {attachments[{criterion_key,document_id,start,end}],overrides[{criterion_key,status}]} (replace saved ones); 200 CaseEvaluation {case_id,version,evaluation} |
| 9 | POST | /api/cases/{caseId}/evidence | Attach selected span to a criterion (keys 1-9 / drag) | req {criterion_key,document_id,start,end}; 201 {case_id,version,attachment_id,evaluation}; 409 decided/duplicate; 422 bad span/unknown key |
| 10 | DELETE | /api/cases/{caseId}/evidence/{attachmentId} | Remove evidence / toast Undo | 200 CaseEvaluation; 404; 409 decided |
| 11 | PUT | /api/cases/{caseId}/overrides/{criterionKey} | Mark met / not met with reason | req {status met\|not_met, reason (non-blank)}; 200 CaseEvaluation; 409 decided; 422 |
| 12 | DELETE | /api/cases/{caseId}/overrides/{criterionKey} | Clear override | 200 CaseEvaluation; 404 no override; 409 decided |
| 13 | POST | /api/cases/{caseId}/decisions | Approve / deny / route / request info (decision bar) | req {action,note?,rationale?,unmet_criterion_keys[]?,version}; 200 {case_id,status,version,decision}; 403 role; 409 stale-version\|invalid-transition; 422 missing note/rationale/unmet keys |
| 14 | GET | /api/policies | Policy list (Policies sidebar; New request "Policy" select) | 200 [{id,name,cpt_prefixes,published_version,has_draft,open_case_count}] |
| 15 | GET | /api/policies/{policyId} | Published + draft trees (Policies editor) | 200 {id,name,disclaimer,cpt_prefixes,open_case_count,can_edit,published:PolicyVersion,draft:PolicyVersion\|null}; PolicyVersion {id,version,state,revision,tree,updated_at,updated_by,published_at} |
| 16 | POST | /api/policies/{policyId}/draft | "Create draft" (copy of published) | 201 PolicyVersion(state=draft, version=next); 403 nurse; 409 draft-exists |
| 17 | PUT | /api/policies/{policyId}/draft | "Save draft" | req {revision,tree}; 200 PolicyVersion (revision+1); 403; 404 no draft; 409 stale-revision; 422 errors keyed by tree path e.g. `tree.children[1].matcher.min` |
| 18 | DELETE | /api/policies/{policyId}/draft | "Delete draft" | 204; 403; 404 |
| 19 | POST | /api/policies/{policyId}/draft/replay | Replay panel (unsaved tree OK, saves nothing) | req {tree}; 200 {policy_id,evaluated,changed,open_cases,window_days,truncated,transitions[{from,to,count,cases[{id,member_id,status}]}]}; 403; 422 |
| 20 | POST | /api/policies/{policyId}/draft/publish | "Publish version" | req {revision}; 200 {version:PolicyVersion,moved_open_cases}; 403; 404; 409 stale-revision; 422 invalid tree |
| 21 | GET | /api/insights | All Insights figures | q: days=30\|90, top<=50; 200 {days,from,to,decided_total,sla{met,total,rate_bp},turnaround{median_minutes,p90_minutes,series[{urgency,points[{week_start,median_minutes,count}]}]},ready_on_arrival{ready,total,rate_bp},outcomes[{action,count}],override_rates[{policy_id,policy_name,criterion_key,criterion_text,evaluated,overridden,rate_bp}]} |
| 22 | GET | /api/audit | Audit log, newest first, keyset | q: action, actor_id, member_id, case_id, from, to (dates, inclusive UTC), cursor, limit<=100; 200 {items[{id,at,actor,action,case_id,member_id,policy_id,criterion_key,summary,before,after,note}],next_cursor} |

Roles (403 `forbidden` problem): decisions per ADR table; draft/replay/publish = physician|admin; everything else any signed-in role.
409 problem `type` slugs: `stale-version`, `invalid-transition`, `case-decided`, `duplicate`, `draft-exists`, `stale-revision`.
Audit `action` labels (UI): case_created "Created request", evidence_added "Added evidence", evidence_removed "Removed evidence",
override_set "Overrode criterion", override_cleared "Cleared override", approved, denied, routed_to_physician, info_requested, policy_published.
