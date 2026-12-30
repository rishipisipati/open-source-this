## BACKEND notes (2026-12-30) - contract implemented as written; clarifications only
- POST /cases/{id}/evaluate: a proposed override has no reason/by/at, so `override` echoes the saved one when key+status match, else `{reason: "", by: <caller>, at: <now>}`.
- Engine finding spans: phrase = the phrase; negated = cue..phrase ("Denies chest pain"); duration/recency/number = union of the phrase/label and the nearest duration/date/value. The openapi example quote "Completed 6 weeks of physical therapy" would come out as "6 weeks of physical therapy" (examples are illustrative).
- Audit cursor is opaque `<unix micros>.<id>`. Unknown/malformed query params on GET lists -> 400 (BadRequest), per contract.
- DEPLOY_AWS.md: replaced the distribution-wide CloudFront "403 -> /index.html" error mapping with a viewer-request SPA rewrite function, because Placet's API legitimately returns 403 problem+json (role checks).
## ADR section 4 amendment (approved by lead, 2026-12-30)
- duration: each asserted mention binds the nearest "N weeks|months" in its own clause (split at `,` `;`; ties prefer the one after the phrase); the largest bound duration decides. Not "largest in the sentence".
- Mentions that are hypothetical (will, plan, start, schedule(d), recommend, consider, order(ed) without a result word, pending) or negated after the phrase ("not yet/done/completed/performed", never, declined) do not count; for phrase rules post-negation is a negated finding.
- Negation scope stops at `;` and at a comma that opens a new clause; "no relief/improvement/benefit ..." negates the outcome, not the phrase.
- number: dates, bare years after in/since, and goal/target contexts are skipped; precedence current/today > unmarked > historical (prior, ago, old date/year), then latest mention.
