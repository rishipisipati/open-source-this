# backend status: ROUND 2 DONE (2026-12-05)
Last green check (round 2): cargo build, SQLX_OFFLINE=true cargo build, cargo clippy --all-targets -D warnings, cargo test
(81 tests: 51 unit + auth 10 + contract_coverage 2 + engine 8 + graphs 7 + versions 3), `docker compose --env-file .env.example config -q`.

## Round 2 (all done)
1. C2 assessment profiles: migrations/0003_share_profile.sql (share_profile jsonb + shape CHECK; also clears cached
   thumbnails). domain/profile.rs = AssessmentProfile/ShareMode/Feature (serde) + FeatureGate::blocks(&Plan) (pure, unit-tested).
   EvalInput.gate (FeatureGate::OPEN for /api/evaluate + thumbnails). Blocked row -> kind "error", latex '', code
   disabled_feature, span [0, utf16 len), no geometry. Tables off also blocks regression rows ("Regressions need tables...").
   Inequality = IneqExplicit/IneqImplicit plans; restrictions like {x > 0} are NOT gated. Implicit = Implicit/IneqImplicit.
   POIs off: curve_pois + intersections skipped (pois []), describe drops vertex / y-intercept / wave range.
   Graph.share_profile, ShareState.profile, PublicGraph.profile; PUT share `profile` optional (omitted = unchanged, kept when
   sharing is off); duplicate feature -> 422 errors["profile.disabled"], bad enum/missing field -> 422 errors["body"].
   NEW route POST /api/public/graphs/{slug}/evaluate (http/engine.rs evaluate_public, in the engine router: same rate-limit
   layer/bucket, body limit, slots, deadline, no Origin check); 404 unless shared. Seed: "Find the intersections" public with
   {explore, [points_of_interest, regressions]} (3 public seed graphs now). .sqlx regenerated (compile DB has 0003).
2. Sampling: root cause was geom.rs Sink simplification (greedy 0.2 px check vs the NEXT point only, so error accumulated
   on gentle arcs: projectile 201 samples -> 30 vertices at 1440x900, 8 in the thumbnail). Now every dropped point must stay
   within 0.2 px of the final chord (runs capped at 64). Parametric/polar sampler also splits on > 20° turns over > 1 px
   (depth cap 10, budget 2000/400 unchanged, jump breaks unchanged). Projectile now 45 / 21 vertices, <= 1 px off (tests:
   sample::smooth_parametric_and_polar_arcs_stay_within_a_pixel, tests::projectile_arc_is_smooth..., geom simplification).
   Explicit sampler unchanged (0.5 px vertical criterion was fine; it benefits from the simplifier fix).
3. Rate limit order: http/engine.rs rate_limit already checks the client-IP bucket first (no DB), then the per-user bucket
   for a well-formed (64-hex) cookie; applies to both evaluate routes (test: public_evaluate_shares_the_rate_limit...).
- DEPLOY_AWS.md: public evaluate route noted (rate limit, WAF rule path).

## Notes for Frontend
- Shared view / embed must call POST /api/public/graphs/{slug}/evaluate (not /api/evaluate) to get profile enforcement.
- Hidden rows return no geometry; intersection POIs live on the lower-index row (with_id = other); error rows latex ''.

## Stubbed / not done
- Nothing stubbed. Not built: docker images (no daemon). Release timing not re-measured this round (debug perf test passes).

## Restart
PG: TEMPLATE.md commands (/tmp/pgdata, :5433); compile DB `locus` has 0001-0003 applied by psql (no _sqlx_migrations
table there); api/.env has DATABASE_URL. Tests build their own migrated template DB.
