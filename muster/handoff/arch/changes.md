# Contract changes (lead-approved only)

## Proposed (backend)
Additive only; the implemented spec still matches openapi.yaml exactly (contract test green).
1. `GET /healthz` (outside /api, not in the spec): liveness + DB ping for container/ALB health checks
   (`muster-api healthcheck` probes it inside the distroless image). nginx answers its own `/healthz` statically.
2. Undocumented 422 `validation_failed` responses, same shape as elsewhere: `GET /api/runs` and `GET /api/rollouts`
   for a malformed `cursor` or out-of-range `limit` (the contract lists 422 only on /api/devices and /api/alerts);
   `GET /api/devices/{id}/samples` for an unknown `window` (`points` is clamped to 12..720 instead of rejected).
   Suggest adding 422 to those three operations in v1.0.1.
3. `POST /api/rollouts` returns 409 `invalid_state` also when no device needs the patch (nothing to roll out).

## Lead decision (2026-11-15)
Approved: /healthz outside /api; extra 422s (bad cursor/limit/window); 409 on POST /api/rollouts when no device needs the patch. Frontend treats them via the generic Problem handler.
