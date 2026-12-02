# Contract notes from the backend lane (no divergence from openapi.yaml; clarifications only)
- backend: ADR §2 promises 415 for a non-JSON body on unsafe methods, but openapi.yaml lists no 415. The API returns 415 problem+json (`urn:seedline:problem:unsupported-media-type`) undocumented; add it to the spec in v1.1 or accept as-is.
- backend: ADR §2 names `TRUSTED_PROXY=1`; implemented as `SEEDLINE_TRUSTED_PROXY_HOPS=N` (0 = socket peer; N = Nth X-Forwarded-For entry from the right). Allowed origins: `PUBLIC_ORIGIN` or `SEEDLINE_ALLOWED_ORIGINS`.
- backend: SQL `ratio_bps()` (schema 0006) raises "integer out of range" above i32 (ROI > 214,748x); Rust clamps to i32::MAX. Unreachable with real data; the Rust==SQL test covers the in-range domain.
- backend: openapi examples use roi_bps 259708 for 214000/8240; the ADR rounding rule gives 259709 (example-only).
- backend: Explanation `skipped` rules still list their conditions with actual values and computed `passed` (context only; status says they did not decide).
