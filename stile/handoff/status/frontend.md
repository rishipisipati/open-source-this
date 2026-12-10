# frontend status
- DONE (renders real content vs Prism mock): /workspaces, /solver?w= (student); /class, /skills, /templates
  (teacher); /sign-in; NotFound. '/' and other-role routes redirect to the role home (App.svelte guard, ROUTES.role).
- DONE components: SkillBar, StepLine, MasteryCell, TraceDrawer (solver + skills report), ClassSelect;
  stores/classes (shared class pick, localStorage); lib/debounce. Fonts installed + imported in main.ts.
- DONE e2e: auth, a11y (SCREENS by role, light+dark), solver, classlive, skills, templates (old components.spec
  checks moved onto real screens). smoke.spec: teacher walk, student walk + one submit-step write (type-checks;
  not run here, needs the real stack).
- DONE unslop pass (surface on), verdict Light: cut Solver empty-state sentence (spec: button only), Skills
  editor subtitle trimmed (U3) and "Select a cell..." hint (U4), template row "N problems ·" chain (U6),
  "Ctrl S saves" hint (U5/U7), pattern helper rewritten; modal padding 20->24 (U18). Earlier: no 650 weights,
  toast/table-row edge stripes removed (U24), segmented shadow removed.
- Unslop tasks: U23 stat cards none; unverifiable claims none; copy from data = server strings (JIT messages,
  hints, step names, selection reasons, preview errors) rendered as given, owned by the API lane.
- Token-level findings (tokens.css untouched): none blocking; mono minus (U+2212) in JetBrains Mono is close
  to hyphen width, designer may want to check.
- Screenshot critique: 1 round vs mockup-light (Solver matches layout; added ::selection in accent-soft).
- Last green check: check + lint + build + test:e2e (28 passed), 2026-12-10. Dev servers stopped.
- Decisions: class select lives in teacher page headers (not TopBar) so there is one picker; Prism /me is the
  student, tests use helpers.asTeacher(page); template params are explicit rows (no client pattern parsing);
  hint wording follows HintResult.counted ("Counted as a miss for X." / "Not counted...").
- Next step: none required; optional second critique round on teacher screens.
