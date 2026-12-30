# Placet code review

## Mechanical fixes made
- web/src/routes/SignIn.svelte: removed leftover single-child wrapper around the heading.
- web/src/lib/format.ts, web/src/lib/labels.ts: removed unused helpers and `DOC_KIND`.
- api/src/http/cases.rs, api/src/seed.rs: audit summary now says "1 unmet criterion" (was "1 unmet criteria").

## Checks after fixes
cargo build, SQLX_OFFLINE build, clippy -D warnings: clean. cargo test: 62 passed, 0 failed.
svelte-check 0/0, lint clean, vite build ok, e2e + axe 29/29. Smoke test against a real stack not run.

## Substantive findings (not fixed)
"Probed" = reproduced with a throwaway engine test (removed afterwards). Others are from reading the code.

### High (engine gives a false "Met" / "Ready to approve")
1. Duration takes the largest duration anywhere in the sentence, not the one about the phrase. "Back pain for 9 months, physical therapy for 2 weeks." is Met. api/src/domain/engine.rs:322 (probed; follows ADR section 4, so the ADR needs to change too).
2. Planned or not-done care counts. "Plan: start physical therapy for 6 weeks.", "Physical therapy was not completed in 8 weeks.", "Will order an x-ray." and "X-ray not yet performed." are all Met. Only cues before the phrase are checked, and recency falls back to the note date. engine.rs:322, engine.rs:355, api/src/domain/text.rs:187 (probed).
3. Number rules read the first digits after the label, including dates and targets. "BMI on 10/14/2026 was 42." gives 10; "Goal BMI under 40." meets BMI >= 40. text.rs:233 (probed).
4. "Latest mention" is by position, not by the date in the text. "Current BMI 38. BMI was 44 in 2020." is Met with 44. engine.rs:280 (probed).

### Medium
5. Negation crosses commas and semicolons: "No fever; has foot drop." and "Denies pain, exam shows foot drop." are Not met. Related: "No relief with physical therapy for 8 weeks." is Not found. text.rs:167-200 (probed).
6. Publish can deadlock with case writes. Publish locks the policy row FOR UPDATE, then the cases. A case write holds its case lock, then inserts audit_log with policy_id, which needs a key-share lock on the policy. One side fails with a 500. api/src/store/policies.rs:65, api/src/http/policies.rs:208. Likely fix: FOR NO KEY UPDATE.
7. New request racing a publish stays pinned to the superseded version: create reads the published version without the policy lock. api/src/http/cases.rs (create, `version_in_state`), policies.rs:208.
8. Delete draft racing publish can leave a policy with no published version (it then disappears from the list). delete_draft takes no policy lock, and publish does not check rows affected. http/policies.rs:131, store/policies.rs:155.
9. A reviewer can decide under a tree they never saw. After a publish moves the case, their next evidence or override write returns the new version number while the screen keeps the old tree, so the stale-version check passes. web/src/routes/case/state.svelte.ts `applied()`.
10. Nurses can add or remove evidence and set or clear overrides on a case that is with a physician, and the first such write assigns the case to them. http/cases.rs `load_for_write`, store/cases.rs `store_evaluation`. Owner decision.
11. Policy editor: inline errors are keyed by tree position and are not cleared when a node is removed, moved or changes rule type. Save can stay blocked with nothing highlighted. web/src/routes/Policies.svelte:78 (`setLocal`), web/src/routes/policy/TreeEditor.svelte:158.

### Low
12. Keyboard select mode splits sentences at decimals ("BMI 42." / "3"). web/src/routes/case/DocumentPane.svelte:155 (`sentences`).
13. Unsaved draft edits are lost without warning when switching policy or screen. Policies.svelte `select`/`setDetail`.
14. Duplicate `unmet_criterion_keys` are accepted and counted twice. http/cases.rs `decide`.
15. Insights "override rate" counts any engine/final difference, including reviewer evidence, not only overrides. http/cases.rs `decide`, store/insights.rs.
16. A nurse can approve a case with unmet criteria (the dialog lists them). Allowed by the ADR; confirm it is intended. domain/decide.rs.

## unslop-ui
Verdict: light. Only the sign-in wrapper. No tasks beyond those already in handoff/status/frontend.md.
