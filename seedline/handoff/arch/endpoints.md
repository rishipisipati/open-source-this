# Seedline API endpoints (30), read this first

Contract: `openapi.yaml` (OpenAPI 3.1, source of truth). Base path `/api/v1`. JSON in/out; errors `application/problem+json`
`{type,title,status,detail,errors[{pointer,message}]}`. Money `*_cents` = i64 cents, rates/ROI `*_bps` = i32 basis points
(10000 = 100% / 1.00x). Auth: cookie `seedline_session`; every endpoint except login returns 401 without it; unsafe methods
need a same-origin `Origin` (else 403). Shared schema components `Id`, `Cents`, `Bps`, `Count`, `Version`, `Timestamp`
map to Rust newtypes/aliases (`Cents(i64)`, `Bps(i32)`); the spec-comparison test should normalize these `$ref`s to primitives.

## Auth / shell
1. POST /auth/login: sign in, set cookie (429 rate limit) | body `email, password` -> `Me`
2. POST /auth/logout: delete session, clear cookie | 204
3. GET /auth/me: boot + sidebar footer | `user{id,email,display_name}, shop_name, sim_day, pending_requests`

## Simulator
4. POST /sim/advance: tick world N days, one transaction per sim day, 409 if one is running | body `days 1..30` -> `sim_day, new_requests, auto_approved, auto_rejected, samples_shipped, new_videos, new_orders, invites_sent`

## Overview
5. GET /overview?days=30|90: KPI row, funnel, chart, top/bottom 5 | `kpis{gmv_30d_cents, sample_spend_30d_cents, roi_bps, posted_rate_bps}` each `{value, previous, delta_bps, sparkline[7]}`, `funnel[{stage,count,conversion_bps}]`, `gmv_by_day[{date,gmv_cents,sample_spend_cents}]`, `top_creators/bottom_creators[{creator,cost_cents,attributed_gmv_cents,roi_bps}]`, `pending_requests`

## Requests (triage)
6. GET /requests?status&tier&category&verdict&q&cursor&limit: inbox list, keyset paged | items `SampleRequest{id, requested_at, status, creator, product, snapshot{9 rule fields}, cogs_cents, shipping_cents, verdict{action, rule_set_version, matched_rule_id, matched_rule_name, conditions[{field,op,expected,actual,passed}]}, decided_by}`, `next_cursor`, `total`. Pending rows get verdict from the LIVE version at read time.
7. GET /requests/{id}/explanation: full trace, all rules in order | `rules[{rule_id,name,action,status matched|not_matched|skipped,conditions[]}]`, `matched_rule_id`, `rule_set_version`
8. POST /requests/{id}/decision: approve / reject / revert (Undo) | body `decision` -> `SampleRequest`; 409 wrong state, shipped, or no stock
9. POST /requests/bulk-decision: same for up to 200 ids, per-item results | body `ids[], decision` -> `succeeded, failed, results[{id,ok,status,error}]`

## Rules (signature)
10. GET /rules: live + draft | `live|null, draft|null` as `RuleSet{version,status,revision,base_version,fallthrough,rules[],note,author,updated_at,published_at}`
11. PUT /rules/draft: create/replace the single draft (optimistic `revision`, 409 on stale) | body `revision?, rules[]` -> `RuleSet`
12. DELETE /rules/draft: Discard | 204
13. POST /rules/replay: replay UNSAVED rules vs live over last 90 days (debounced 150 ms, read-only) | body `rules[], flip_filter all|would_sell|wasted, flip_offset, flip_limit` -> `before/after{approved, sample_spend_cents, attributed_gmv_cents, estimated_gmv_cents, roi_bps, posted_rate_bps}, rule_matches[{rule_id,matched}], fallthrough_matched, weekly[{week_start,before_roi_bps,after_roi_bps}], flips{total,offset,limit,items[{request_id, creator, product, from, to, outcome{basis,sold_gmv_cents,posted_videos,wasted_cost_cents}, trace(with changed_by_draft)}]}, request_count, elapsed_ms`
14. POST /rules/publish: saved draft -> live, old live -> archived | body `revision, note` -> `RuleSet`; 409 stale/no draft
15. GET /rules/versions: History list | `items[{version,status,note,author,published_at,rule_count}]`
16. GET /rules/versions/{version}: one version; "Restore as draft" = PUT /rules/draft with its rules | `RuleSet`

Rule DSL: `rules[]` ordered, first match wins, max 20; rule `{id ^[a-z0-9_-]{1,32}$, name, action auto_approve|auto_reject|send_to_review, conditions[] max 8, AND}`; condition `{field, op gte|lte|eq, value}`; fields `followers, avg_views, gmv_30d_cents, posting_rate_bps, open_samples, category_match(bool, eq only), est_roi_bps, product_price_cents, product_stock`. Fallthrough is always `send_to_review`. A null actual never passes.

## Creators
17. GET /creators?tier&stage&category&roi_min_bps&roi_max_bps&q&sort&order&page&page_size: CRM table, page-based | items `CreatorRow{id,handle,display_name,tier,stage,followers,posting_rate_bps,gmv_30d_cents,cost_cents,attributed_gmv_cents,roi_bps,last_activity_at}`, `page,page_size,total`
18. GET /creators/{id}: drawer | `CreatorRow + avg_views, categories, open_samples, tags, notes, roi{sample_cogs_cents,shipping_cents,commission_cents,payback_days}, timeline[{stage,at,actor}], requests[], videos[]`
19. PATCH /creators/{id}: notes / tags / stage (stage change adds timeline event) | body any of `notes, tags[], stage` -> `CreatorDetail`
20. GET /creators/{id}/orders?cursor&limit: drawer Orders tab | items `{id, ordered_at, video_id, product_name, qty, gmv_cents, commission_cents, attributed}`

## Products
21. GET /products: catalog for filters, category list, campaign product picker | `items[{id,sku,name,category,price_cents,cogs_cents,shipping_cents,commission_bps,sample_stock}]`

## Campaigns (outreach)
22. GET /campaigns: list with counts | `items[Campaign{id,name,status,product_id,audience,template,daily_cap,counts{queued,sent,accepted,declined},sending_today,created_at,launched_at}]`
23. POST /campaigns: create draft | body `CampaignInput{name, product_id, audience, template, daily_cap 1..500}` -> 201 `Campaign`; 422 unknown `{{var}}`
24. GET /campaigns/{id}: composer load | `Campaign`
25. PUT /campaigns/{id}: save composer (draft/paused; audience/product locked after launch -> 409) | body `CampaignInput` -> `Campaign`
26. POST /campaigns/audience-preview: live count (debounced 150 ms) | body `AudienceFilter{tiers[],stages[],categories[],roi_min_bps,roi_max_bps}` -> `count`
27. POST /campaigns/template-preview: render for Nth matching creator | body `template, product_id, audience, sample_index` -> `rendered, creator|null, sample_index, audience_count, unknown_variables[]`
28. POST /campaigns/{id}/launch: launch draft or resume paused; materializes audience into outbox on first launch | -> `Campaign` (`sending_today`); 409 if running/done
29. POST /campaigns/{id}/pause: pause running | -> `Campaign`; 409 unless running
30. GET /campaigns/{id}/outbox?state&cursor&limit: outbox table | items `{id, creator, state queued|sent|accepted|declined, queued_at, sent_at, resolved_at}`

Template variables: `{{handle}}, {{first_name}}, {{product}}, {{commission}}` (commission rendered from product `commission_bps`, e.g. `15%`).
Not in the contract (ops only): `GET /healthz` (liveness, no auth) for the compose healthcheck and smoke test; see ADR.
