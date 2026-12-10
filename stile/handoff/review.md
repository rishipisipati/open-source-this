# Review

## Fixed (mechanical)
- api/src/error.rs: generic 500 text "Something went wrong. Try again." replaced by "The server hit an error. Try again." (UNSLOP U4).
- web/src/routes/Workspaces.svelte: Continue card heading trimmed to "Continue: {workspace}" (length rule, redundant with its button); e2e assertion updated.
- api/src/domain/ideal.rs: added regression test `sweep_paths_are_valid_and_perturbations_rejected` (about 11k generated equations: every ideal step / hint level 3 is accepted by the checker, keeps the solution set, path ends in solved form, wrong answers rejected). Passes.
- No unwrap/expect outside tests, no any/ts-ignore, no debug logs, TODOs, hardcoded colors or em dashes found. Security checklist verified: parameterized SQL only, Origin check on unsafe methods, limiter fails closed on socket IP, sliding cookie re-issue, password policy via hash_new_password, length caps (text 200, pattern 120), nginx headers present. Every operation has an `expect` test (contract_coverage passes), including 403/404 cross-role and cross-class cases.

## Open (substantive)
- [Fixed by lead] Engine: lines equivalent to `x = c` but not written that way (`x+0=2`, `1x=5`) now get a final "write x = c" ideal step, so hints work and the problem can be finished (api/src/domain/ideal.rs, regression test `unsimplified_solved_forms_get_a_final_step`).
- [Medium] Auth: BKT params are global (one `skills` row) but any teacher can PUT them and replay every student's mastery, including students of other teachers' classes; the UI saves and resets with no confirmation (api/src/http/mastery.rs:109, web/src/routes/SkillsReport.svelte:107). Decide: per-class params, admin role, or a ConfirmDialog stating the scope.
- [Medium] Auth: templates are shared across teachers; any teacher can edit or delete any template, which changes problems served to other teachers' students (api/src/http/templates.rs:111, :138). `created_by` is stored but never checked.
- [Medium] 10x story: login limiter allows 30 attempts per IP per minute (in memory, per replica). A school NAT with a class signing in together (30+) gets 429s; with several replicas the limits multiply (api/src/http/mod.rs:47). Raise the per-IP budget or key on IP only for failures.
- [Low] Mastery replay folds every observation of one skill in memory inside one transaction (about 100k rows at target scale, fine) but holds a row lock on the skill while concurrent step submissions wait on its FOR SHARE (api/src/http/mastery.rs:125 to 146).
- [Low] `student_steps` returns the student's events across all classes and problems, not only the class asked about (api/src/http/classes.rs:95); fine with one teacher per student, a leak if students join several teachers' classes.
- [Low] Hint `h` and `?` are swallowed in the Solver input per design spec, so a mistyped `h` costs a counted hint instead of a parse message (web/src/routes/Solver.svelte onInputKey). Spec-conformant; consider requiring `?` only.
- [Low] Generator `draw` uses modulo bias on u64 (negligible) and picks seed from the DB-unseeded `getrandom`; no issue found in derived-placeholder solve (checked, preview sweeps pass).
- [Low] UNSLOP owner tasks: SkillsReport helper "Saving replays the step log for this skill." and Templates helper "Set so the solution lands in range." are kept as non-obvious constraints; ClassLive "Classes are set up on the server..." empty state could name the missing way out once a class-creation flow exists. U23: none.

## Checks
- cargo build, cargo clippy --all-targets -D warnings, cargo test: green (44 lib + 32 integration tests).
- npm run check (0 errors), lint, build: green. test:e2e: 28 passed.
