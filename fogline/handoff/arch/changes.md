# Contract notes (backend)

1. CSRF 403 is per-route only on `POST /api/auth/logout` in openapi.yaml, but endpoints.md (and the ADR) say every mutating cookie route answers 403 for a foreign `Origin` or non-JSON `Content-Type`. The API does that on DELETE /matches/{id}, PUT /setup/thresholds, PATCH /simulator, POST /simulator/start|stop, POST /setup/gsi-token/rotate. Suggest adding `"403": $ref Forbidden` to those six operations. The contract test treats this 403 as global.
2. Malformed JSON bodies on cookie routes return 422 (`errors[{field:"body"}]`), since those operations list 422 but not 400. Only `/api/gsi` uses 400.
3. `Me`/session: the frontend must send `Content-Type: application/json` on body-less mutating calls too (logout, rotate, stop, DELETE), or the CSRF guard answers 403.
