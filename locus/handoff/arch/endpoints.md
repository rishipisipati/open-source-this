FROZEN: 21 endpoints (2026-12-04; C2 2026-12-05). Changes go through ARCH; see ADR.md for rules behind each line.

# Locus API endpoints

Contract: `handoff/arch/openapi.yaml` (source of truth). All under `/api`, JSON, cookie `locus_session` required except login, public, evaluate and examples.
Errors: `application/problem+json` {type,title,status,detail,errors?}. Non-GET requires a matching `Origin` (else 403), except `POST /api/evaluate`.
Graphs of other users answer 404 (never 403). `GraphState` = {schema_version:1, expressions[{id,text,color?,hidden?,line_style?,slider?,table?}], viewport{xmin,xmax,ymin,ymax}, settings{grid,axis_labels,degrees?}}, same shape in graph, version, public, example and evaluate.
Geometry: each polyline / fill ring is a flat `[x0,y0,x1,y1,...]` array in world units; breaks start a new array; never NaN. Error spans are UTF-16 offsets `[start,end)`.

| # | Method | Path | Purpose | Key fields |
|---|---|---|---|---|
| 1 | POST | /api/auth/login | Sign in, set cookie | req {email,password}; 200 User; 401 bad creds; 422 invalid; 429 rate limit (Retry-After) |
| 2 | POST | /api/auth/logout | Delete session, clear cookie | 204; 401 |
| 3 | GET | /api/auth/me | Current user (app boot) | 200 {id,email,name}; 401 -> sign-in |
| 4 | GET | /api/graphs | Library list + search | ?q (title ILIKE) &limit (1-200, def 60) &cursor; 200 {items[GraphSummary{id,title,revision,share_slug,sample,expression_count,updated_at,thumbnail_url}], next_cursor} |
| 5 | POST | /api/graphs | Create: blank, from example, Make a copy (shared), Save as copy (conflict) | req {title?, state?, sample?}; 201 Graph + Location; 413; 422 |
| 6 | GET | /api/graphs/{id} | Open graph (Workspace, History current, Reload) | 200 Graph{id,title,revision,share_slug,share_profile,sample,state,created_at,updated_at,thumbnail_url}; 404 |
| 7 | PATCH | /api/graphs/{id} | Autosave + rename | req {base_revision, title?, state?} (>=1 of title/state); 200 {revision,title,updated_at,checkpoint: VersionSummary\|null}; 409 StaleRevision {current_revision,updated_at}; 413; 422 |
| 8 | DELETE | /api/graphs/{id} | Delete graph + history (client delays call 8 s for Undo) | 204; 404 |
| 9 | POST | /api/graphs/{id}/duplicate | Duplicate card action | 201 Graph "Copy of {title}", no history, not shared |
| 10 | GET | /api/graphs/{id}/thumbnail.svg | Library card image (img src) | ?theme=light\|dark &v={revision}; 200 image/svg+xml 320x200; private max-age 1 day |
| 11 | PUT | /api/graphs/{id}/share | Share modal switch + assessment profile (C2) | req {public, profile?}; 200 {share_slug\|null, profile}; on keeps/mints 16-char slug, off clears it; no revision bump |
| 12 | GET | /api/graphs/{id}/versions | History list, newest first (<= 200) | 200 [VersionSummary{seq,label,kind manual\|auto,created_at,expression_count}] |
| 13 | POST | /api/graphs/{id}/versions | Named snapshot (Ctrl+S); flush pending PATCH first | req {base_revision, label?}; 201 VersionSummary; 409 stale or version-limit |
| 14 | GET | /api/graphs/{id}/versions/{seq} | Version preview + diff source | 200 Version (summary + state); 404 |
| 15 | PATCH | /api/graphs/{id}/versions/{seq} | Rename snapshot (F2) | req {label\|null}; 200 VersionSummary; naming an auto makes it manual |
| 16 | POST | /api/graphs/{id}/versions/{seq}/restore | Restore a version | req {base_revision}; 200 {graph: Graph, backup: VersionSummary\|null}; 409 |
| 17 | GET | /api/public/graphs/{slug} | Shared view + Embed (no session) | 200 PublicGraph{slug,title,state,updated_at,profile}; 404 not shared |
| 18 | POST | /api/evaluate | THE engine (no session, no Origin check) | req {expressions[], viewport, width_px, height_px (16-4096), degrees?}; 200 {results[{id,kind,latex,value?,error?{code,start,end,message,hint?,variable?,fix?},slider?,strict?,polylines[[..]],points[..],fills[[..]],pois[{kind,x,y,with_id?,explain{method,bracket?,iterations,residual,note}}],regression?{params,r2,rmse,residuals,iterations,converged,source_table_id?,explain},truncated?}], description, elapsed_ms, truncated}; 413; 422 shape only; 429 Retry-After; 503 engine busy |
| 19 | GET | /api/examples | "Start from an example" row (no session) | 200 [Example{key,title,description,sample,state,thumbnail_url}] |
| 20 | GET | /api/examples/{key}/thumbnail.svg | Example card image (no session) | ?theme; 200 image/svg+xml; public max-age 1 day; 404 |
| 21 | POST | /api/public/graphs/{slug}/evaluate | Shared view + Embed engine calls; enforces the link's AssessmentProfile (C2) | same req/resp as #18; disabled feature row -> error.code disabled_feature; POIs disabled -> pois []; 404 not shared; 413/422/429/503 |
