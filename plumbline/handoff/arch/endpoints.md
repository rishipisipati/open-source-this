# Plumbline API — endpoint index (32 operations, contract frozen 2026-12-03)

Source of truth: `openapi.yaml`. Staff auth = `pl_session` cookie; delivery = `pl_attempt` cookie (Path=/api/delivery).
Unsafe methods need a matching `Origin`. Errors: `application/problem+json` with a stable `code`. Stats: 4-dp doubles; scores ints.
`Stat` = `{value, estimated?, trace: ExplainTrace{key, label, formula, inputs[{name,value,source}], steps[], result, sentence, caveats?}}`.

## Ops / auth / program
- GET /api/health — liveness + DB ping (no auth) — → `{status}`
- POST /api/auth/login — staff sign-in, sets `pl_session`; 401 bad-credentials, 429 after 5 fails/60 s — `{email, password}` → `Me{user{id,email,name}, program_name}`
- POST /api/auth/logout — delete session, clear cookie — → 204
- GET /api/auth/me — app-shell boot / auth probe — → `Me`
- GET /api/blueprint — domains, weights, levels, targets — → `{form_length, default_cut_score, target_p_min/max, kr20_target, max_exposure, min_n_for_stats, levels[], domains[{id,code,name,weight,position,prior_p,prior_r_pb}]}`

## Items
- GET /api/items — bank table + builder bank pane — `q, domain_id, level, status, hide_over_exposed, sort(code|p|r_pb|exposure, '-' desc), limit≤500, offset` → `{items: ItemSummary[], total}`; ItemSummary = `{id, code, domain_id, level, status, stem_preview, p, r_pb, exposure, stats_estimated, over_exposed, enemy_ids[]}`
- POST /api/items — new draft item — `{domain_id, level, stem, options[4]{label,text}, key, rationale?, enemy_ids?}` → 201 `Item`
- GET /api/items/{itemId} — editor drawer — → `Item` = ItemSummary + `{stem, options, key, rationale, version, updated_at, history[{from_status,to_status,comment,actor_name,created_at}]}`
- PATCH /api/items/{itemId} — save edits (content only in draft/in_review; enemies unless retired) — `{version, …ItemContent}` → `Item`; 409 item-locked/version-conflict
- POST /api/items/{itemId}/transitions — status change with required comment; also Results "Send to review" — `{to, comment, version}` → `Item`; 409 invalid-transition
- GET /api/items/{itemId}/stats — stats strip + explain — → `{item_id, n, p: Stat, r_pb: Stat, exposure, over_exposed, by_form[{form_id, form_name, n, p, r_pb}]}`

## Forms (builder)
- GET /api/forms — form pickers (builder, results, new sitting) — `status?` → `FormSummary[]{id, name, status, length, cut_score, item_count, attempt_count, version, published_at, updated_at}`
- POST /api/forms — new draft — `{name, length?, cut_score?}` → 201 `Form`
- GET /api/forms/{formId} — open in builder — → `Form` = FormSummary + `items[{position, item: ItemSummary}]`
- PATCH /api/forms/{formId} — autosave draft — `{version, name?, cut_score?, item_ids?[] (full ordered list)}` → `Form`; 409 form-published/version-conflict
- POST /api/forms/evaluate — live evaluation of an UNSAVED draft (debounced 150 ms, stores nothing) — `{length, cut_score, item_ids[]}` → `{publishable, item_count, estimated_item_count, blueprint[{domain_id,target_count,actual_count,target_share,actual_share,delta}], difficulty{bins[10]{lo,hi,count}, mean_p, in_band_count}, expected_mean, projected_sd, projected_kr20, projected_pass_rate: Stat, violations[{code, severity, message, item_ids}]}`
- POST /api/forms/assemble — deterministic auto-fill (stores nothing) — `{length, item_ids[] (kept)}` → `{item_ids[] (kept+picked), picks[{item_id, domain_id, reason}], unfilled[{domain_id, missing, reason}]}`
- POST /api/forms/{formId}/publish — re-evaluate, snapshot, lock forever — `{version}` → `Form`; 422 publish-blocked `{violations}`

## Results
- GET /api/forms/{formId}/results — KPI strip, histogram, item table — `sitting_id?` → `{form_id, form_name, length, cut_score, computed_at, kpis{n, mean, sd, kr20, sem, pass_rate: Stat}, histogram[{score,count}] (0..length), items[{item_id, code, position, domain_id, status, p, r_pb, flags[], option_shares[{label,share}]}]}`; 409 form-not-published
- GET /api/forms/{formId}/results/items/{itemId} — item detail drawer — `sitting_id?` → `{stem, key, n, upper_n, lower_n, p: Stat, r_pb: Stat, flags[{code,label,trace}], distractors[{label, text, is_key, share, share_upper, share_lower, r_pb, flags[]}]}`

## Sittings
- GET /api/sittings — list pane — `when=upcoming|past` → `SittingSummary[]{id, name, form_id, form_name, opens_at, closes_at, capacity, seats_used, duration_minutes, submitted_count, simulated_count}`
- POST /api/sittings — new sitting (published form only) — `{name, form_id, opens_at, closes_at, capacity, duration_minutes}` → 201 `Sitting`
- GET /api/sittings/{sittingId} — detail + roster — → `Sitting` = summary + `candidates[{id, name, email, access_code, accommodation, attempt_status, started_at, submitted_at}]`
- PATCH /api/sittings/{sittingId} — edit sitting (form/duration only before first start) — partial `SittingFields` → `Sitting`
- POST /api/sittings/{sittingId}/candidates — add candidate, generates PLX-XXXX-XXXX — `{name, email, accommodation? (1–3, step .25)}` → 201 `Candidate`; 409 sitting-full/candidate-exists
- DELETE /api/sittings/{sittingId}/candidates/{candidateId} — remove; code + attempt session die now — → 204; 409 attempt-submitted
- POST /api/sittings/{sittingId}/simulate — demo: N seeded simulated candidates submit — `{n ≤ 2000, seed?}` → `{simulated, submitted_total, seed}`

## Delivery (candidate player, `pl_attempt`)
- POST /api/delivery/session — redeem access code, set cookie, instructions — `{access_code}` → `{exam_name, candidate_name, item_count, accommodation, allowed_minutes, closes_at, attempt_status}`; 404 code-not-recognised, 409 sitting-not-open/attempt-submitted, 429 after 10 failed codes/60 s/IP
- POST /api/delivery/attempt/start — start clock (idempotent) — → `Attempt{status, exam_name, item_count, started_at, deadline_at, server_now, items[{position, stem, options}] (no keys), responses[{position, choice, flagged, saved_at}]}`
- GET /api/delivery/attempt — resume after reload — → `Attempt`; auto-finalises past deadline
- PUT /api/delivery/attempt/responses/{position} — save answer + flag (upsert) — `{choice: A-D|null, flagged}` → `{position, choice, flagged, saved_at}`; 409 attempt-closed after deadline + 5 s
- POST /api/delivery/attempt/submit — submit (idempotent), server grades — → `{status, submitted_at, reason: candidate|timeout, answered, item_count}`
