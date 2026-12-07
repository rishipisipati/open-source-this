# Heisen

**Flaky tests, with proof.** A self-hosted flaky-test detector and quarantine manager for CI —
an open-source alternative inspired by commercial flaky-test detection & quarantine tools.

A red build that has nothing to do with your change leaves two bad options: spend an hour proving it,
or hit retry. Retry culture is how teams stop trusting CI, and how real regressions get waved through
as "probably flaky". Heisen ingests your JUnit XML, tells flaky from broken with evidence, quarantines
flaky tests with an owner and an expiry, and lets you simulate a quarantine policy before you enforce it.

![Overview — flake matrix and policy simulator (dark)](docs/screenshots/overview-dark.png)

## What's different

1. **Evidence, not a score.** A test is only called *flaky* when it both passed and failed on the
   **same commit** — and Heisen shows you that exact pair of runs. A test that turns red on a commit
   and stays red is *broken* (with the commit it broke on), never "flaky". Flip rates come with a
   Wilson 95% confidence interval, so 1 failure in 3 runs doesn't look like 33% certainty.
2. **Quarantines expire.** Every quarantine has an owner, a reason and an expiry (default 14 days).
   Expired quarantines put the test back on the critical path and surface on the Quarantine screen —
   no graveyard of skipped tests nobody remembers.
3. **Simulate the policy before you enforce it.** Drag the thresholds (min flip rate, min evidence
   pairs, window) and see live which tests would be quarantined, the re-runs and CI minutes saved —
   and the **risk**: real failures the policy would have hidden.
4. **Self-hosted.** Test names and failure messages never leave your network.

| Light | Test detail | Quarantine |
|---|---|---|
| ![Overview light](docs/screenshots/overview-light.png) | ![Test detail](docs/screenshots/test-detail-dark.png) | ![Quarantine](docs/screenshots/quarantine-dark.png) |

## Run it

```bash
docker compose up --build
# open http://localhost:3000 — demo login: admin@heisen.local / heisen-demo
```

The demo seeds a deterministic project (`acme/monorepo`: ~450 tests, 12 suites, ~280 CI runs over
90 days, ~140k results) with planted stories: timing- and order-dependent flakes, a test that genuinely
broke on one commit and was fixed four days later, a hand-made quarantine that hid a real regression,
an expired quarantine and one expiring tomorrow.

### Send it your CI results

```bash
curl -X POST "$HEISEN_URL/api/v1/projects/<project>/runs" \
  -H "Authorization: Bearer $HEISEN_TOKEN" -H "Content-Type: application/xml" \
  -H "X-Heisen-Sha: $GITHUB_SHA" -H "X-Heisen-Branch: ${GITHUB_HEAD_REF:-$GITHUB_REF_NAME}" \
  -H "X-Heisen-Run-Id: $GITHUB_RUN_ID" -H "X-Heisen-Attempt: $GITHUB_RUN_ATTEMPT" \
  --data-binary @junit.xml
```

Create the token on the Runs screen (its empty state walks you through it, including a GitHub Actions
step). CI can ask which tests are quarantined with `GET /api/v1/projects/<project>/quarantine` (same token).
JUnit dialects from JUnit, Jest, pytest, Playwright and cargo2junit are supported. Heisen was verified
end-to-end by ingesting its own Playwright suite's JUnit reports (50 tests, 0 flaky).

### Native (no Docker)

```bash
# Postgres 16 running; then
export DATABASE_URL=postgres://postgres@127.0.0.1:5432/heisen HEISEN_SEED=1 HEISEN_INSECURE_COOKIES=1
cargo run -p heisen-api --release -- serve          # API on :8080 (migrations run on start)
cd web && npm ci && API_PROXY=http://127.0.0.1:8080 npm run dev   # UI on :5173
# add HEISEN_ALLOWED_ORIGINS=http://localhost:5173 to the API env for the dev proxy
```

## Architecture

```
engine/   pure Rust domain crate, no I/O: classification (healthy/flaky/broken), flip rate + Wilson CI,
          same-SHA evidence pairs, broken streaks, error-message normalisation, policy simulation
api/      Axum + Tokio + sqlx (compile-checked queries, offline data in .sqlx/), Postgres 16.
          JUnit ingest (quick-xml, UNNEST bulk inserts, stats recomputed in the ingest transaction),
          session auth (argon2id, HttpOnly cookie, sliding), hashed per-project ingest tokens
web/      Svelte 5 (runes) + TypeScript strict + Tailwind 4; typed client generated from the OpenAPI contract
handoff/  design history: brief, design spec + mockups, OpenAPI 3.1 contract, schema, ADR, review notes
```

All domain logic lives in `engine/`; the UI never re-implements it. The policy simulator calls a preview
endpoint over precomputed per-test window stats (~3 ms server time), debounced at 150 ms with stale
requests aborted. The engine has no I/O, so it can later be compiled to WASM for in-browser preview.

## Tests & CI

```bash
DATABASE_URL=postgres://postgres@127.0.0.1:5432/heisen_build cargo test --workspace   # 94 tests
SQLX_OFFLINE=true cargo clippy --workspace --all-targets -- -D warnings
cd web && npm run check && npm run lint && npm run build && npm run test:e2e        # 50 e2e + axe, desktop + 390 px
HEISEN_API_URL=http://127.0.0.1:8080 npm run test:integration                     # real-API smoke
```

`ci/github-workflow.yml` (installed as `.github/workflows/heisen.yml` at the repo root) runs all of the
above plus a Docker build of both images on every push touching `heisen/**`.

Deploying to AWS (ECS Fargate + RDS + S3/CloudFront): see [DEPLOY_AWS.md](DEPLOY_AWS.md).

## What's rough

- The Docker images and the CI workflow were written but not executed where Heisen was built (no Docker
  daemon); the first push runs them for real.
- Every ingest recomputes the project's stats inside the ingest transaction. Fine at demo scale
  (~0.3 s); at ~1M results it would serialise concurrent uploads — incremental recompute is the next step.
- The seeded demo admin password is the default when `HEISEN_SEED=1`; change it for anything non-local.
- Test detail lists every evidence pair (no "show more" yet); the Quarantine table scrolls below ~1100 px.
- No user management, SSO, PR comments or Slack — out of scope for v1.

## License

MIT — see [LICENSE](LICENSE).
