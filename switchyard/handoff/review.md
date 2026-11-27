# Review (fresh reviewer)

Checks: clippy -D warnings clean; cargo test all pass (incl. contract_coverage); svelte-check 0/0; eslint clean.
Mechanical sweep found nothing to fix: no non-test unwrap/expect/println; no any/ts-ignore/console.log/TODO;
no hardcoded hex/rgb outside tokens.css (only `text-[Npx]`/fixed widths, low); no format!-built SQL;
template plumbing intact (Origin CSRF in http/auth.rs:237, DefaultBodyLimit http/mod.rs:174, password min auth.rs:38,
nginx headers web/nginx.conf:14-20). Runner is batched (no N+1). Newcombe/Wilson and holdout hash match ADR §3/§4.

## Substantive findings
### Medium
1. Real-source simulate loads ALL profiles + 14d(+lookback) events per request; ADR §5 hash-sampling not implemented,
   `profiles_replayed` always == `profiles_total` (api/src/http/journeys.rs:262-269, 287-288). Fine at 5k, ~1 s/40 MB at 10x.
2. Hourly segment-only entry pass loads every profile and all events in lookback inside one tx under an advisory lock
   (api/src/runner.rs:366-373); same 10x scaling risk, holds a long transaction.
3. Replay uses current profile attributes (ADR known limitation) so "real" simulate can disagree with what live did;
   ensure the rail tooltip states it (not verified in web/src/lib/journey/SimulationRail.svelte).
### Low
4. set_status returns 409 for same-state transitions (api/src/http/journeys.rs:198): fine per contract, but a double-click
   on Pause surfaces an error toast; UI should disable the button while pending.
5. Fixed pixel sizes (`w-[296px]`, `text-[15px]`) instead of tokens in several components
   (SimulationRail.svelte:67, Modal.svelte:69, CanvasView.svelte:334); acceptable, not tokenised.
6. Timezone fallback chain silently uses UTC for invalid profile tz (api/src/domain/guardrails.rs:~88); quiet hours may
   then be applied in the wrong zone with no trace note.
