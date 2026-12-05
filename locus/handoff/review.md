# Review (2026-12-04)

No High findings. Security checklist, contract coverage and engine robustness verified (hostile-input test added).

## Medium
- api/src/http/engine.rs:77 - evaluate rate limit does a session DB lookup (for any well-formed 64-hex cookie) BEFORE the limiter; a flood of random cookies costs one query each and is only throttled by the shared per-IP bucket after the lookup. Consider limiting by IP first, then by user.

## Low
- api/src/http/engine.rs:84 - when ConnectInfo is absent the key is the shared `ip:unknown` (fails closed, but one bucket for all); only reachable in tests/misconfig.
- api/src/http/auth.rs:130 - login limiter counts successful logins toward the per-IP budget (30/min); shared NAT users can lock each other out.
- web/nginx.conf:23 - HSTS is commented out (documented to send it from the edge); verify the CloudFront/ALB policy in DEPLOY_AWS.md is applied.
- web/src/routes/index.ts:17 - `Component<any>` kept with an eslint-disable (screens take differing props; fixing needs casts).
- web/src components - many arbitrary Tailwind sizes (text-[15px], rounded-[10px], w-[292px]) instead of tokens; cosmetic, not colours.
- api/src/seed.rs:61 - seed only (SEED_DEMO), fine.

## Fixed mechanically
- web/src/lib/graph/palette.svelte.ts:46 hardcoded '#fff' fallback -> 'Canvas'.
- api/src/domain/tests.rs (end): added hostile_inputs_never_panic_or_emit_non_finite_numbers (deep parens/unary/pow/calls, 1/0, 0^0, 1e308, huge viewports, cycles).

## Round 2 (C2) review
Scope: assessment profiles (migration 0003, profile/gate, public evaluate, share endpoint, seed, web viewer/chip/modal) + sampler/simplifier fix.
Verified (no gaps): public evaluate sits in the engine router (rate limit, global 1 MiB body limit, engine-slot semaphore, 300 ms deadline, no Origin check);
gate comes only from the DB row by slug (EvaluateRequest has no gate/profile field; unknown fields ignored); POIs are suppressed at source
(`mod.rs:304,494`) and `describe.rs` drops vertex/intercept/range wording when pois are off; blocked rows return `disabled_feature` with
span = whole row and skip the description; PUT share validates uniqueness, enum shapes via serde + DB CHECK; profile survives sharing off;
Shared/Embed viewers evaluate only through the public route; local rows never leave memory. Integration tests cover enforcement, 404, 422, limits, share round trip.

### High
- none
### Medium
- none
### Low
- web/src/lib/components/ShareModal.svelte:58 `saveProfile` sends `public: true`: if the link was turned off in another tab, editing the profile silently re-shares (new slug). Consider omitting `public` or making it optional in the contract.
- web/src/lib/graph/viewer.svelte.ts:77 explore mode lets a viewer add rows without checking MAX_EXPRESSIONS (author rows + local); past the cap every evaluate returns 422 and the viewer shows an engine-error banner. Cap `addLocal` or show a message.
- api/src/domain/describe.rs:183 quadratic descriptions with POIs off still print coefficients (vertex derivable) and "Horizontal line y = c"; unavoidable by design (the equation is visible), noting so the "must not mention POIs" rule is understood as wording, not information.
- api/src/http/engine.rs:117 every public evaluate does one slug lookup query (rate limited, indexed); acceptable, a short TTL cache would cut slider-play load.

### Fixed mechanically
- web/src/routes/Embed.svelte: removed a `console.error` debug log (and the now unused `ApiError` import) from the load error path.

Checks (green): clippy -D warnings, cargo test (all suites), npm check/lint/build, e2e 36 passed.
