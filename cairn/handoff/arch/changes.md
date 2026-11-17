## backend (2026-11-16)
- Env names: implemented the lead's CAIRN_ALLOWED_ORIGINS (comma list) + CAIRN_COOKIE_SECURE (default true); ADR's CAIRN_PUBLIC_ORIGIN / CAIRN_INSECURE_COOKIES=1 are accepted as aliases.
- Extra problem slug `bad-request` (400 malformed JSON, 415 non-JSON body); contract mentions 400 but lists no slug.
- Stop rule math: Rasch info is ≤ 0.25/item, so SE < 0.30 needs ≈ 41 well-targeted items (SE ≈ 1/sqrt(1 + 0.25n)).
  With max 30 (screening) / 12 (probe), `se_target` never fires; every test ends at `max_items` (SE ≈ 0.35 / 0.50).
  Options for the lead: se_target 0.35 for screening (fires ≈ item 28) or accept max_items. Implemented as ADR says.

## frontend (2026-11-16)
- Simulate slider: spec shows "true θ 0.50 · CS 550", but the contract has no θ→CS conversion and the web must not re-implement scaling; UI shows θ only. Option: add `engine.scale {center, per_logit, min, max}` to Trace (#13) or `true_cs` to steps.
- openapi.yaml examples: unquoted `reason: … picked #1); …` is cut at ` #` (YAML comment), so Prism serves "…(top 5 pool, picked". Quote those example strings.
- Sign-in demo hint uses the seeded accounts teacher@cairn.test / admin@cairn.test (spec text said @demo.cairn).

## lead decisions (2026-11-16)
- APPROVED: se_target per kind, screening 0.38 / probe 0.50 (cat::se_target). Data value only; schema unchanged.
- APPROVED: backend env names + aliases, `bad-request` slug. Frontend: θ-only slider label (no contract change); seeded demo emails.
- APPROVED: quote openapi example strings containing ` #` (review lane may fix).
