# Stile API endpoints (23)

Contract: `handoff/arch/openapi.yaml` (source of truth). All under `/api`, JSON, cookie `stile_session` required except login and meta.
Errors: `application/problem+json` {type,title,status,detail,errors?}, type prefix `https://stile.dev/problems/`. Non-GET requires a matching `Origin` (else 403).
Roles: `User.role` = student | teacher. Wrong role -> 403 `forbidden`. Teacher on a class they do not own, or student not enrolled in it, or someone else's problem -> 404.
Math values: `Rational` {num:i64, den:i64>0, display:"−3/4"} lowest terms, the only number format for math. `Equation` {text (ASCII input syntax), display (server rendering, "−")}. `SolutionSet` {kind one|all|none, value?:Rational, display}. BKT probabilities are plain JSON numbers 0..1.
Engine 422s: parse error on submit (errors.text = message with 1-based char position), overflow (type `.../overflow`, "That number is too large to check.").

| # | Method | Path | Role | Purpose | Key fields |
|---|---|---|---|---|---|
| 1 | POST | /api/auth/login | public | Sign in, set cookie | req {email,password}; 200 User {id,email,name,role}; 401; 422; 429 (Retry-After) |
| 2 | POST | /api/auth/logout | any | Delete session, clear cookie | 204; 401 |
| 3 | GET | /api/auth/me | any | Current user (boot, nav by role) | 200 User incl. role; 401 -> sign-in |
| 4 | GET | /api/meta | public | Sign-in demo hint | {demo, version}; show demo logins only when demo |
| 5 | POST | /api/parse | any | Solver live preview (debounce 150 ms) | req {text<=200}; 200 always: {ok:true, display} or {ok:false, error{message, position}}; never a solution |
| 6 | GET | /api/workspaces | student | Workspaces home + Continue card | {current: {problem_id, workspace_id, workspace_name, equation} or null, workspaces[{id,code,name,position,status,skills[SkillMastery]}]} |
| 7 | GET | /api/workspaces/{workspaceId} | student | Solver load (skill rail + open or last problem) | {workspace, status, skills[{skill,p_l,n_obs,mastered}], problem: ProblemState or null} |
| 8 | POST | /api/workspaces/{workspaceId}/problems | student | Start first / next problem (selection) | no body; 201 new ProblemState, 200 if one is already open (idempotent); selection_reason "Distribute is at 0.41."; 409 no-templates |
| 9 | POST | /api/problems/{problemId}/steps | student | Submit a line | req {line_no (= next_line_no), text}; 200 {step: StepView, mastery[{skill,before,after,mastered}], solved, next_line_no, next_reason}; rejected is 200 with verdict rejected + reason + message + explain{before,after,text}; 409 stale-line / already-solved; 422 parse/overflow |
| 10 | POST | /api/problems/{problemId}/hints | student | Hint level 1 goal, 2 action, 3 next line | req {level <= shown+1}; 200 {level, of:3, text, line? (level 3), counted, mastery[]}; 409 hint-order; level 3 = bottom-out (struggling) |
| 11 | GET | /api/skills/{skillId}/trace?student_id= | any | Explain trace (student: own; teacher: student_id required) | {skill, student, params{p_l0,p_t,p_g,p_s}, p_l, mastered, threshold .95, total, observations[{n,at,source,line,correct,prior,posterior,arithmetic}]} newest 100 |
| 12 | PUT | /api/skills/{skillId}/params | teacher | Save BKT params, replay log for that skill | req BktParams (each 0..1, p_g+p_s<1); 200 {skill: SkillDetail, recompute{students, observations, duration_ms}}; client then refetches #15 |
| 13 | GET | /api/classes | teacher | Class select | [{id, name, student_count}] |
| 14 | GET | /api/classes/{classId}/live | teacher | Class live poll (~3 s) | {class, generated_at, active_window_seconds 1800, idle_after_seconds 120, counts{all,struggling,idle}, cards[{student, simulated, workspace, problem_id, equation, solved, steps, errors, flag none/struggling/idle, idle_seconds, last_event_at}]} sorted flagged first then name |
| 15 | GET | /api/classes/{classId}/mastery | teacher | Skills report heatmap + params editor data | {class, threshold, skills[SkillDetail with params+defaults], students[{student, simulated, cells[{skill_id, p_l or null, mastered}]}], class_average[cells]} |
| 16 | GET | /api/classes/{classId}/students/{studentId}/steps?limit=50 | teacher | Class live drawer: recent events | {student, items[{id, at, problem_id, kind step/hint, line_no, display, verdict?, step_name?, reason?, message?, explain_text?, hint_level?}]} newest first |
| 17 | GET | /api/classes/{classId}/simulator | teacher | Simulator button state | {class_id, running, seed, ticks, tick_ms 2000, simulated_students, started_at} |
| 18 | PUT | /api/classes/{classId}/simulator | teacher | Start/stop simulator (desired state) | req {running}; 200 SimulatorStatus; 409 no-simulated-students |
| 19 | GET | /api/templates | teacher | Template list grouped by workspace (tabs) | {workspaces[{id,code,name,position, templates[Template]}]} |
| 20 | POST | /api/templates | teacher | Create template | req TemplateInput {workspace_id, pattern, params[{name a..w,min,max,nonzero}], derived, solution{min,max}}; 201 Template (+id, skills, problem_count, updated_at); 422 errors.pattern etc. |
| 21 | PUT | /api/templates/{templateId} | teacher | Replace template | req TemplateInput; 200 Template; 404; 422 |
| 22 | DELETE | /api/templates/{templateId} | teacher | Delete template (problems keep their text) | 204; 404 |
| 23 | POST | /api/templates/preview | teacher | Live preview (debounce 300 ms) | req TemplateInput + seed (default 1); 200 always: {ok, error?{field, message, position?}, instances[5 x {equation, solution: Rational, path[{display, step_kind, skill}]}], skills} |

Enums lanes must share: SkillCode (8), StepKind (9, with the skill each credits), RejectReason (7 misconceptions + not_equivalent + no_progress), WorkspaceRef.code (one_step, two_step, distributive, both_sides), LiveFlag. See the schema descriptions.
