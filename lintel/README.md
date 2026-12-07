# Lintel

Lintel is a self-hosted sign-on console for a company's staff: a directory, app assignments, sign-on policies and a small but real OIDC provider. It's an open-source alternative inspired by workforce identity and access management consoles (SSO, conditional access, MFA policy). A lintel is the beam above a door that holds up the entrance.

![Policy Studio](docs/screenshots/policy-studio-light.png)

## Why

You tighten one rule, publish it, and twenty minutes later people who can't get into payroll start filling the support channel. Most consoles test a policy one scenario at a time, one user and one app, which doesn't tell you who else you've locked out.

I wanted to see the whole blast radius before pressing Publish, and to know why any single sign-in was denied.

## What it does

Policies have a draft and a published version. While you edit the draft, Lintel runs it against every person for every app (about a millisecond on the demo data) and shows who is newly denied or newly needs MFA, and which cells changed.

Each decision carries a step-by-step trace: the pre-checks, which rule was checked, which condition failed, and which rule matched. The simulator, each heatmap cell and every real sign-in show it, and real sign-ins keep it in the audit log, so "why was Dana denied?" takes one click.

Policies are versioned data: drafts autosave with optimistic revisions, publishing creates an immutable version, and reverting republishes an old one. The directory lives in your Postgres, with no per-user pricing.

| | |
|---|---|
| ![Overview](docs/screenshots/overview-light.png) | ![Overview, dark](docs/screenshots/overview-dark.png) |
| ![People drawer](docs/screenshots/people-light.png) | ![Policy Studio, dark](docs/screenshots/policy-studio-dark.png) |

- Overview: counts, sign-ins over the last 24 h by outcome, pending drafts, and recent denials with a "Why?" link.
- People: a searchable directory. The drawer has profile, groups, enrolled factors, reachable apps (with traces), activity, and suspend/undo.
- Groups: members and app assignments.
- Apps: registered OIDC clients. The client secret is shown once.
- Policies → Policy Studio: ordered rules (drag-and-drop, or Alt+↑/↓), a live simulator with the decision trace, and the impact heatmap (groups × apps, rings on changed cells, counters, and expand-to-people). Plus publish, history and revert.

For the keyboard, Ctrl/⌘K opens the command palette, `/` searches, `g o` / `g p` / `g g` / `g a` / `g l` navigate, and `?` lists every shortcut. There are light, dark and system themes.

## Running it

```bash
cp .env.example .env            # set LINTEL_SECRET_KEY (openssl rand -base64 48)
docker compose up --build       # → http://localhost:8080
```

The demo admin is **admin@lintel.dev / lintel-demo-admin**, seeded when `LINTEL_SEED=true`. Every other seeded person signs in to the hosted OIDC page with `lintel-demo-user`.

### Without Docker

```bash
# API (Postgres 16 running locally)
cd api
export DATABASE_URL=postgres://USER@127.0.0.1:5432/lintel LINTEL_SECRET_KEY=$(openssl rand -base64 48) \
       LINTEL_PUBLIC_URL=http://localhost:5173 LINTEL_COOKIE_SECURE=false LINTEL_SEED=true
cargo run --release             # migrations run on start; listens on :8080

# Web
cd web && npm install && npm run dev   # http://localhost:5173, proxies /api and /oidc to :8080
```

For AWS, see [DEPLOY_AWS.md](DEPLOY_AWS.md): ECR, ECS Fargate behind an ALB, RDS, Secrets Manager, S3 and CloudFront with a security-headers policy, ACM, and teardown.

## How it's built

```
browser ──► nginx (web) ──► SPA (Svelte 5 + TS strict + Tailwind 4)
                 │  /api, /oidc
                 ▼
            lintel-api (Rust · Axum · Tokio · sqlx) ──► Postgres 16
                 └── crates/policy: the only place rules are evaluated (pure, unit-tested)
```

The API was designed from `handoff/arch/openapi.yaml` (37 endpoints, OpenAPI 3.1). A test checks the utoipa spec against it, and the web client is generated from it (openapi-typescript + openapi-fetch).

Auth uses argon2id and server-side sessions (hashed tokens) in an HttpOnly SameSite=Lax cookie with sliding expiry. An Origin check blocks CSRF, and a per-IP+email login rate limit fails closed.

The OIDC side covers discovery, JWKS, authorization code with PKCE S256 only, token and userinfo. The Ed25519 key is generated at first boot and encrypted at rest with `LINTEL_SECRET_KEY`. `/oidc/authorize` evaluates the app's published policy and writes an audit event with the trace.

`handoff/` holds the design history: brief, design spec and mockups, ADR, schema, review and build status notes.

## Tests

```bash
cd api && cargo clippy --workspace --all-targets -- -D warnings
DATABASE_URL=postgres://postgres@127.0.0.1:5433/lintel cargo test --workspace   # 72 tests: engine, API, OIDC, contract
cd web && npm run lint && npm run build
npx playwright test                       # 12 e2e + axe scans, against a Prism mock of the contract
SMOKE_BASE_URL=http://localhost:4173 LINTEL_DEMO_PASSWORD=lintel-demo-admin npm run test:smoke   # real API
```

## Known gaps

- MFA is simulated. Factors are enrollment flags, and `/signin/mfa` is an "approve" step with no real TOTP or WebAuthn ceremony. Tokens still say `amr: mfa`, so don't trust it in production yet.
- Console admins bypass policies and MFA. That's a break-glass path, so a bad publish can't lock you out.
- Access and ID tokens last 10 minutes and can't be revoked. There are no refresh tokens, and no SAML or SCIM.
- The login rate limiter is in-process, so add a shared store before running several API replicas.
- The Docker images haven't been built in CI. The compose file and Dockerfiles are written but unverified.
- `handoff/review.md` has the full list of review findings.

## License

MIT. Not affiliated with any identity vendor.
