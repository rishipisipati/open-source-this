# Winnow API endpoints (39)

Contract: `handoff/arch/openapi.yaml` (source of truth). All under `/api`, JSON, cookie `winnow_session` required except login.
Errors: `application/problem+json` {type,title,status,detail,errors?}. Non-GET requires a matching `Origin` (else 403).
Active matter: the UI assumes one; every route is scoped to it server-side (lowest matter id, or `WINNOW_ACTIVE_MATTER`).
Lists: keyset `cursor` + `limit` (≤ 200) → `next_cursor` (null on last page). Highlights: `{start,end}` UTF-16 offsets.
Coding shape everywhere: `codes{status: uncoded|responsive|not_responsive, responsive: bool|null, privileged: attorney_client|work_product|null, hot, tags[]}` (+ note, coded_by, coded_at, version on documents).

| # | Method | Path | Purpose | Key fields |
|---|---|---|---|---|
| 1 | POST | /api/auth/login | Sign in, set cookie | req {email,password}; 200 User; 401; 422; 429 (Retry-After) |
| 2 | POST | /api/auth/logout | Delete session | 204; 401 |
| 3 | GET | /api/auth/me | Current user (app boot) | 200 {id,email,name}; 401 -> sign-in |
| 4 | GET | /api/matter | Active matter | {id,name,corpus_kind: generated\|imported} |
| 5 | GET | /api/matter/summary | Ingest summary | messages, attachments, families, threads, exact_dup_copies, exact_dup_savings_pct, near_dup_groups, custodians[], index{schema_version,stale} |
| 6 | POST | /api/matter/reindex | Rebuild Tantivy from Postgres (admin) | 202 Job; 409 running |
| 7 | GET | /api/jobs/{jobId} | Job progress (poll 500 ms) | kind, status, progress_done/total, error, result_id |
| 8 | GET | /api/audit | Audit log, newest first | ?user_id&action&since&cursor → items[{at,user,actor,action,target_kind,target_id,detail}] |
| 9 | POST | /api/search | Search + facets + highlights | {q, filters{custodian_ids,from,to,date_from,date_to,has_attachment,kind,coding_status,privileged,hot,tags}, collapse_duplicates, inclusive_only, sort, cursor, limit} → {total,took_ms,hits[{snippet{text,highlights}, family_count, thread_count, dup_count, codes, score}], facets{custodian,month,has_attachment,coding_status,tags}}; 422 errors.q on bad syntax |
| 10 | GET | /api/saved-searches | Saved searches | [{id,name,q,filters,collapse_duplicates,inclusive_only}] |
| 11 | POST | /api/saved-searches | Save search | {name,q,filters,...}; 201; 409 name taken |
| 12 | DELETE | /api/saved-searches/{id} | Delete saved search | 204 |
| 13 | GET | /api/batches | Batches with progress | [{id,name,kind,item_count,coded_count}] |
| 14 | POST | /api/batches | "Review these" | {name, saved_search_id \| search \| document_ids}; 201 Batch |
| 15 | GET | /api/batches/{id}/queue | Batch queue rows | ?cursor&limit → {source,coded,total,items[{position,doc_id,subject,from,date,codes,score}]} |
| 16 | GET | /api/queue/prioritized | Uncoded by model score desc | same QueuePage |
| 17 | GET | /api/queue/next | Next row + full Document in one call (< 100 ms) | ?batch_id&after_doc_id&direction=next\|prev&uncoded_only&q → {coded,total,item,document} (nulls when done) |
| 18 | GET | /api/documents/{id} | Document pane | ?q → headers, custodian, also_held_by[], sha256, body_text, highlights[], family{members[]}, thread_id, near_dup_group_id, dup_copy_count, codes{version}, produced_in[] |
| 19 | PUT | /api/documents/{id}/codes | Code doc (or family) | {responsive,privileged,hot,note,tags,apply_to_family,version,batch_id} → {codes,family_applied[],retrain_job_id}; 409 stale version |
| 20 | GET | /api/documents/{id}/thread | Thread tree | {thread_id,linked_by: headers\|subject_fallback\|mixed, nodes[{doc_id,parent_id,depth,reason,inclusive,inclusive_reason,codes}]} |
| 21 | GET | /api/documents/{id}/near-dups | Near-dup siblings | {group_id,pivot_id,threshold,members[{doc_id,is_pivot,jaccard}]} |
| 22 | GET | /api/documents/{id}/diff | Word diff vs pivot/other | ?against → {jaccard,shingles_shared,shingles_total,ops[{op: eq\|ins\|del,text}]} |
| 23 | GET | /api/documents/{id}/why | Why panel inputs | {thread{reason,explanation}, duplicates{copy_count,custodians}, near_dup{jaccard,shingles_*}, privilege_hits[{rule,rule_detail,field,matched,line}], ranking{score,terms[{term,weight}]}} |
| 24 | GET | /api/privilege/documents | Possibly privileged / confirmed | ?status=suggested\|confirmed&cursor → {total,items[{doc_id,date,from,subject,rules[],codes}]} |
| 25 | GET | /api/privilege/log | Privilege log (JSON or CSV) | ?format=json\|csv → [{document_id,date,author,recipients,basis,description,version}] |
| 26 | POST | /api/privilege/log | Add log line | {document_id,basis,description}; 201; 409 exists |
| 27 | PATCH | /api/privilege/log/{docId} | Edit basis/description | {basis?,description?,version}; 409 stale |
| 28 | DELETE | /api/privilege/log/{docId} | Remove log line | 204 |
| 29 | GET | /api/productions | Productions | [{id,name,status,bates_begin,bates_end,doc_count,zip_bytes,job_id,built_at}] |
| 30 | POST | /api/productions | Create + start build | {name,source{kind: saved_search\|tag,...},bates_prefix,start_number} → 202 {production,job}; 409 overlap/running |
| 31 | POST | /api/productions/preview | Arithmetic preview | → {responsive_in_source,privileged_removed,family_added,duplicates_removed,to_produce,bates_begin,bates_end,lines[{op,label,value,explanation}]} |
| 32 | GET | /api/productions/{id}/download | Zip (text per Bates, loadfile.csv, privilege_log.csv) | application/zip; 409 while building |
| 33 | GET | /api/model | Model card | {status,min_codes,codes_total,codes_since_train,run,histogram[20],top_positive,top_negative,job} |
| 34 | POST | /api/model/train | Retrain now | 202 Job; 422 < 50 codes; 409 running |
| 35 | GET | /api/validations | Elusion tests | [Validation] |
| 36 | POST | /api/validations | Run elusion test | {sample_size,cutoff?} → 201 {null_set_size,sample_size,batch_id,...} |
| 37 | GET | /api/validations/{id} | Elusion result | {recorded,hits,produced_responsive,result{elusion_rate,ci_low,ci_high,est_missed_low/high,recall_low/high,formula},actual_recall} |
| 38 | PUT | /api/validations/{id}/items/{docId} | Record sample judgement | {responsive} → Validation; 409 after complete |
| 39 | POST | /api/demo/auto-review | Demo reviewer | {count,error_rate,batch_id?} → 202 Job; 409 imported corpus |
