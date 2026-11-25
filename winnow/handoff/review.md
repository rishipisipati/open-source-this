# REVIEW — Winnow (2026-11-25)

## Checks run (all green, after the fixes below)
- api (rx.sh, SQLX_OFFLINE=true): `cargo fmt --check` clean; `cargo clippy --all-targets -D warnings` clean;
  `cargo test` 25 unit + 10 auth + 2 contract-coverage + 12 domain pass.
- web: `npm run check` 0/0, `npm run lint` clean, `npm run build` ok, `npm run test:e2e` 14/14 (run before and after fixes).
- `docker compose --env-file .env.example config -q` ok. Integration smoke not re-run (lead verified).

## Mechanical fixes made
- api/src/ingest.rs:125,130 — `next.next().expect("pre-allocated id")` -> `let Some(..) = .. else { break }`.
- api/src/domain/generator.rs:425 — `m.from.clone().expect(..)` -> `let Some(from) = .. else { return }`.
- api/src/domain/generator.rs:664 — `parent.from.clone().expect("from")` -> `let Some(pfrom) = .. else { continue }`.
- api/src/http/matter.rs:218 — `r.as_object_mut().expect("object")` -> `match`, defaulting to Null fields.
- web/src/routes/Review.svelte:376,380-383 — queue Segmented label is now "Batch"; batch name moved to its own
  truncated line (`title` holds the full name), so "Batch: Shipment delays - first pass" no longer wraps beside Prioritized.
- web/src/routes/Review.svelte:429 — attachment rows with no sender show "Attachment" instead of "Unknown sender".
- web/src/routes/Matter.svelte:173 — tabpanel gets `overflow-auto`, so the footer line stays below the panel instead of overlapping the custodian table.

## Substantive findings (not fixed)
- MEDIUM — Role checks: `require_admin` (http/common.rs:52) is only used at http/matter.rs:71 (reindex). ADR §Roles
  says train, productions create, demo reviewer and validations create are admin-only. Any reviewer can call them
  today. The fix needs 403 responses added to openapi.yaml, plus tests, so it is an ARCH/BACKEND change.
- LOW — Production download (http/productions.rs:517) reads the whole zip into memory (`tokio::fs::read`). This is
  fine at demo size (a few MB), but memory grows with the size of the production. Use `tokio_util::io::ReaderStream`.
- LOW — N+1: `GET validations` (http/validations.rs:91-92) runs one `to_json` query per validation. The list is small
  (a few per matter), but a single grouped query would remove it.
- LOW — Generator exact-duplicate savings are 35.4% against the brief's ~25%. The cc fan-out is higher than the
  brief describes. Either tune `mailboxes()` in domain/generator.rs or update the brief/README number.
- INFO — Domain SQL uses runtime `sqlx::query*`, not macros (deviation from RULES). I checked every call site: all
  values are bound (`$n`). The only `format!` interpolations are compile-time `const` JSON or WHERE fragments
  (JOB_JSON, LINE_JSON, SAVED_JSON, BATCH_JSON, FROM_ADDR, CODE_SUMMARY, `cond`/`unc` literals), plus
  `alloc(table)` in ingest.rs:47, which is called only with literal table names. There is no injection path, but
  the compile-time checking the macros give is lost.

## Verified OK
- No unwrap/expect/dbg/println/TODO outside `#[cfg(test)]` and CLI output (main.rs prints are CLI).
- TS: no `any`, ts-ignore or console.*; no raw colours outside tokens.css (app.css uses `rgb(var(--u-shadow-rgb))`).
- Origin check is a router-wide layer on unsafe methods (http/auth.rs:260, mod.rs:250). The login limiter fails
  closed and uses the socket IP unless `WINNOW_TRUSTED_PROXY_HOPS` (default 0). Sliding sessions re-issue the cookie
  (auth.rs:233-255). Every password set path (demo admin, demo reviewers) goes through `hash_new_password` (12-char minimum).
- nginx: CSP, nosniff, Referrer-Policy, XFO DENY, Permissions-Policy, COOP at server level. DEPLOY_AWS.md has the
  CloudFront ResponseHeadersPolicy with CSP and HSTS.
- Logs carry only ids, counts and timings: no document text, subjects or addresses.
- Enron: scripts/import-enron.sh is opt-in, takes a user-supplied path and never downloads. The bundled fixture is
  48 KB of fictional mail (`*.example`).
- No real e-discovery vendor names anywhere. Email domains are all `.example`, `example.com` (template tests) or
  `admin@winnow.dev`. The unit-test `a@b.c` strings are fine.
- Hand spot-checks:
  - Wilson 3/400 at z=1.96 gives [0.00255, 0.02182], which matches elusion.rs:10.
  - A Python port of shingles + MinHash on two 45-word texts (2 edits) gave a MinHash estimate of 0.664 against an
    exact Jaccard of 0.660, within 1 SE (0.044). The displayed score uses exact Jaccard.
  - Bates: seeded production 1 runs WIN000001..WIN000238, 238 production_docs, families contiguous
    (WIN000001-WIN000002, ...).
  - Production count: the preview gives 224 − 0 + 14 − 0 = 238, which equals doc_count and the produced rows. No
    privileged doc was produced.
