# Contract changes (lead-approved)
1. PATCH /api/instances/{id}: add 422 (ValidationFailed) — trim with no room. (Backend already returns it.)
2. POST video upload: add 400 (BadRequest) — broken multipart stream.
3. GET practice-score: tolerance_ms is clamped to its documented range (no 422); document the clamp in the parameter description.
