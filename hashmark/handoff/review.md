# Review (2026-11-25)
## Fixed (mechanical)
- openapi.yaml: PATCH /instances 422 already present; added 400 to PUT video; tolerance_ms clamp note. `gen:api` re-run.
- web/src/lib/hm/TeleShapes.svelte: hardcoded `rgb(0 0 0 / .55)` halo -> `rgb(var(--u-shadow-rgb) / .55)`.
## Clean
No unwrap/expect/println outside tests, no console.log/any/ts-ignore/TODO, no string-built SQL, Origin check wraps media router (upload),
upload ext allowlist + magic-byte sniff + server-generated names, nginx + CloudFront security headers present, contract_coverage green.
## Substantive
- Low: PlaylistEditor.svelte:304 sums clip duration client-side (display only; API also returns total_duration_ms on the list, not on the detail).
- Low: ALLOWED_EXT check in api/src/http/video.rs:120 is skipped when the filename has no extension (sniffing still gates the type, so safe).
- Low: smoke.spec.ts against the real API not run in this review.
