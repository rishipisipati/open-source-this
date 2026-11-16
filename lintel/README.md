# Lintel

**Self-hosted workforce sign-on: a directory, app assignments, sign-on policies you can preview before you publish, and a small real OIDC provider.**

Lintel is an open-source alternative inspired by workforce identity & access management consoles
(SSO / conditional-access / MFA policy tools). A lintel is the beam above a door: it holds up every entrance.

![Policy Studio](docs/screenshots/policy-studio-light.png)

## Why it's different

1. **Impact preview before publish.** Policies have a draft and a published version. While you edit
   the draft, Lintel evaluates it against the *whole directory × every app* (about a millisecond for
   the demo data) and shows exactly who is newly denied or newly needs MFA, and which cells changed.
   Most consoles test one scenario at a time.
2. **Every decision explains itself.** The simulator, each heatmap cell and every real sign-in carry a
   step-by-step trace: pre-checks, which rule was checked, which condition failed, which rule matched.
   Real sign-ins store that trace in the audit log, so "why was Dana denied?" takes one click.
3. **Policy as versioned data, self-hosted, MIT.** Drafts autosave with optimistic revisions, publishing
   creates an immutable version, revert republishes an old one. Your directory lives in your Postgres,
   and there's no per-user pricing.

## Screens

| | |
|---|---|
| ![Overview](docs/screenshots/overview-light.png) | ![Overview, dark](docs/screenshots/overview-dark.png) |
| ![People drawer](docs/screenshots/people-light.png) | ![Policy Studio, dark](docs/screenshots/policy-studio-dark.png) |

- **Overview**: counts, sign-ins over the last 24 h by outcome, pending drafts, and recent denials with "Why?".
- **People**: searchable directory; the drawer has profile, groups, enrolled factors, reachable apps (with traces), activity, and suspend/undo.
- **Groups**: members and app assignments.
- **Apps**: registered OIDC clients. The client secret is shown once.
- **Policies → Policy Studio**: ordered rules (drag-and-drop, or Alt+↑/↓), a live simulator with decision
  trace, and the impact heatmap (groups × apps, changed rings, counters, expand to people). Publish, history and revert.

Keyboard-first: Ctrl/⌘K command palette, `/` to search, `g o` / `g p` / `g g` / `g a` / `g l` to navigate, `?` for all shortcuts. Light, dark and system themes.

## Architecture

```
browser ──► nginx (web) ──► SPA (Svelte 5 + TS strict + Tailwind 4)
                 │  /api, /oidc
                 ▼
            lintel-api (Rust · Axum · Tokio · sqlx) ──► Postgres 16
                 └── crates/policy: the only place rules are evaluated (pure, unit-tested)
```

- **Contract first:** `handoff/arch/openapi.yaml` (37 endpoints, OpenAPI 3.1). The API's utoipa spec
  is checked against it in a contract test, and the web client is generated from it (openapi-typescript + openapi-fetch).
- **Auth:** users table + argon2id, server-side sessions (hashed tokens) in an HttpOnly SameSite=Lax cookie with
  sliding expiry, CSRF via an Origin check, and a per-IP+email login rate limit that fails closed.
- **OIDC:** discovery, JWKS (Ed25519, generated at first boot and encrypted at rest with `LINTEL_SECRET_KEY`),
  authorization code + PKCE S256 only, token, userinfo. `/oidc/authorize` evaluates the app's published policy and
  writes an audit event with the trace.
- **Design history:** `handoff/` holds the brief, design spec + mockups, ADR, schema, the review and each lane's status.

## Run it

```bash
cp .env.example .env            # set LINTEL_SECRET_KEY (openssl rand -base64 48)
docker compose up --build       # → http://localhost:8080
```

Demo admin: **admin@lintel.dev / lintel-demo-admin** (seeded when `LINTEL_SEED=true`). Every other seeded person
uses `lintel-demo-user` for the hosted OIDC sign-in.

Native (no Docker):

```bash
# API (Postgres 16 running locally)
cd api
export DATABASE_URL=postgres://USER@127.0.0.1:5432/lintel LINTEL_SECRET_KEY=$(openssl rand -base64 48) \
       LINTEL_PUBLIC_URL=http://localhost:5173 LINTEL_COOKIE_SECURE=false LINTEL_SEED=true
cargo run --release             # migrations run on start; listens on :8080

# Web
cd web && npm install && npm run dev   # http://localhost:5173, proxies /api and /oidc to :8080
```

AWS: see [DEPLOY_AWS.md](DEPLOY_AWS.md) (ECR, ECS Fargate + ALB, RDS, Secrets Manager, S3 + CloudFront with a security-headers policy, ACM, teardown).

## Tests

```bash
cd api && cargo clippy --workspace --all-targets -- -D warnings
DATABASE_URL=postgres://postgres@127.0.0.1:5433/lintel cargo test --workspace   # 72 tests: engine, API, OIDC, contract
cd web && npm run lint && npm run build
npx playwright test                       # 12 e2e + axe scans, against a Prism mock of the contract
SMOKE_BASE_URL=http://localhost:4173 LINTEL_DEMO_PASSWORD=lintel-demo-admin npm run test:smoke   # real API
```

## What's rough / next

- MFA is simulated: factors are enrollment flags, and `/signin/mfa` is an "approve" step with no real TOTP/WebAuthn
  ceremony. Tokens still say `amr: mfa`, so don't trust it in production yet.
- Console admins bypass policies and MFA (break-glass, so a bad publish can't lock you out).
- Access/ID tokens (10 min) can't be revoked; there are no refresh tokens and no SAML or SCIM.
- The login rate limiter is in-process, so add a shared store before running several API replicas.
- Docker images were not built in CI yet. The compose file and Dockerfiles are written but unverified.
- See `handoff/review.md` for the full list of review findings.

MIT licensed. Not affiliated with any identity vendor.
