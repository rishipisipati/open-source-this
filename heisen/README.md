# Heisen

Heisen finds the flaky tests in your CI and keeps track of the ones you've decided to quarantine. You send it JUnit XML from your pipeline, and it tells you which tests are flaky, which are actually broken, and which quarantines are hiding something they shouldn't. It's self-hosted and MIT-licensed, an open-source alternative inspired by commercial flaky-test detection tools.

![Overview: flake matrix and policy simulator (dark)](docs/screenshots/overview-dark.png)

## Why

Your PR goes red on a test you never touched. You can spend an hour proving it isn't your fault, or you can hit retry. Most people hit retry, and after a few months of that nobody trusts a red build anymore. That's how a real regression gets merged with a shrug and a "probably flaky".

I wanted a tool that only calls a test flaky when it can show you why, and that doesn't let a quarantine quietly become permanent.

## What it does

A test only gets labeled flaky when it passed and failed on the same commit. Heisen shows you that exact pair of runs, so you can open both logs and see for yourself. A test that goes red on a commit and stays red is labeled broken instead, along with the commit where it broke. Flip rates come with a Wilson 95% confidence interval, which keeps one failure in three runs from looking like a confident 33%.

Every quarantine has an owner, a reason and an expiry date (14 days by default). When it runs out, the test goes back on the critical path and shows up on the Quarantine screen, so you don't end up with a pile of skipped tests nobody remembers adding.

Before you turn on an automatic quarantine policy, you can try it out. Drag the thresholds (minimum flip rate, minimum evidence pairs, window) and watch the list of tests it would quarantine update, along with the re-runs and CI minutes it would save. It also shows the real failures that policy would have hidden, which is the number that usually changes people's minds.

It runs on your own infrastructure, so test names and failure messages stay inside your network.

| Light | Test detail | Quarantine |
|---|---|---|
| ![Overview light](docs/screenshots/overview-light.png) | ![Test detail](docs/screenshots/test-detail-dark.png) | ![Quarantine](docs/screenshots/quarantine-dark.png) |

## Running it

```bash
docker compose up --build
# open http://localhost:3000 — demo login: admin@heisen.local / heisen-demo
```

The demo loads a made-up project, `acme/monorepo`, with about 450 tests in 12 suites and roughly 280 CI runs over 90 days (around 140k results). A few stories are planted in the data for you to find: flakes caused by timing and test order, a test that really did break on one commit and got fixed four days later, a hand-made quarantine that hid a real regression, an expired quarantine, and one that expires tomorrow.

### Sending it your CI results

```bash
curl -X POST "$HEISEN_URL/api/v1/projects/<project>/runs" \
  -H "Authorization: Bearer $HEISEN_TOKEN" -H "Content-Type: application/xml" \
  -H "X-Heisen-Sha: $GITHUB_SHA" -H "X-Heisen-Branch: ${GITHUB_HEAD_REF:-$GITHUB_REF_NAME}" \
  -H "X-Heisen-Run-Id: $GITHUB_RUN_ID" -H "X-Heisen-Attempt: $GITHUB_RUN_ATTEMPT" \
  --data-binary @junit.xml
```

You create the token on the Runs screen. Until a project has any runs, that screen walks you through the setup, including a ready-made GitHub Actions step. Your CI can ask which tests are currently quarantined with `GET /api/v1/projects/<project>/quarantine`, using the same token.

Heisen reads the JUnit flavors produced by JUnit, Jest, pytest, Playwright and cargo2junit. As an end-to-end check, it was fed its own Playwright suite's reports (50 tests, 0 flaky).

### Without Docker

```bash
# Postgres 16 running; then
export DATABASE_URL=postgres://postgres@127.0.0.1:5432/heisen HEISEN_SEED=1 HEISEN_INSECURE_COOKIES=1
cargo run -p heisen-api --release -- serve          # API on :8080 (migrations run on start)
cd web && npm ci && API_PROXY=http://127.0.0.1:8080 npm run dev   # UI on :5173
# add HEISEN_ALLOWED_ORIGINS=http://localhost:5173 to the API env for the dev proxy
```

## How it's built

```
engine/   pure Rust domain crate, no I/O: classification (healthy/flaky/broken), flip rate + Wilson CI,
          same-SHA evidence pairs, broken streaks, error-message normalisation, policy simulation
api/      Axum + Tokio + sqlx (compile-checked queries, offline data in .sqlx/), Postgres 16.
          JUnit ingest (quick-xml, UNNEST bulk inserts, stats recomputed in the ingest transaction),
          session auth (argon2id, HttpOnly cookie, sliding), hashed per-project ingest tokens
web/      Svelte 5 (runes) + TypeScript strict + Tailwind 4; typed client generated from the OpenAPI spec
handoff/  design history: brief, design spec + mockups, OpenAPI 3.1 spec, schema, ADR, review notes
```

All the classification logic lives in `engine/`, and the frontend never duplicates it. When you drag a slider in the policy simulator, the UI waits 150 ms, cancels any request still in flight and asks the API, which answers from precomputed per-test stats in a few milliseconds. Because the engine does no I/O, it could later be compiled to WASM and run in the browser.

## Tests

```bash
DATABASE_URL=postgres://postgres@127.0.0.1:5432/heisen_build cargo test --workspace   # 94 tests
SQLX_OFFLINE=true cargo clippy --workspace --all-targets -- -D warnings
cd web && npm run check && npm run lint && npm run build && npm run test:e2e        # 50 e2e + axe, desktop + 390 px
HEISEN_API_URL=http://127.0.0.1:8080 npm run test:integration                     # real-API smoke
```

`ci/github-workflow.yml` runs all of the above on every push that touches `heisen/**`, plus a Docker build of both images. To use it, install it as `.github/workflows/heisen.yml` at the repo root.

Deploying to AWS (ECS Fargate, RDS, S3 and CloudFront) is covered step by step in [DEPLOY_AWS.md](DEPLOY_AWS.md).

## Known gaps

- The Docker images and the CI workflow have never actually run. The machine Heisen was built on had no Docker daemon, so the first push will be their first real test.
- Every ingest recomputes the whole project's stats inside the ingest transaction. At demo scale that takes about 0.3 s. Around a million results it would start blocking concurrent uploads, so the next step is to recompute incrementally.
- With `HEISEN_SEED=1`, the demo admin gets the default password. Change it before running this anywhere but your laptop.
- Test detail lists every evidence pair with no "show more" yet. The Quarantine table needs horizontal scrolling below about 1100 px.
- There's no user management, SSO, PR comments or Slack integration. Those were left out of v1 on purpose.

## License

MIT. See [LICENSE](LICENSE).
