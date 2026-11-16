# Lintel — brief (lead)

An open-source alternative inspired by **workforce identity & access management** (SSO / sign-on
policy consoles). Self-hosted: your directory, your Postgres, no per-user pricing.
Name: **Lintel** (the beam above a door — it holds up every entrance). Never use any vendor's
name, logo, copy or assets anywhere in the project.

## Core experience
IT/security admins keep a directory of people and groups, register the apps people sign in to,
and write **sign-on policies**: ordered rules that decide, for a given user + app + context
(network zone, country, device platform, risk), whether to ALLOW, require MFA (which factor,
how often) or DENY. The admin console is where they live all day. Lintel is also a small, real
OIDC provider so registered apps can actually sign people in through those policies.

## What customers pay for
Central directory + group-based app assignment; policy engine for conditional access / MFA;
a single place to answer "who can get into what, and why"; an audit trail.

## Where Lintel is better
1. **Impact preview before publish.** Policies have a draft and a published version. While you
   edit a draft, Lintel evaluates it against the WHOLE directory × every app in seconds and
   shows exactly who newly gets denied / newly gets MFA vs. the published version. Incumbents
   test one scenario at a time.
2. **Every decision explains itself.** Each evaluation (simulator, impact cell, real sign-in)
   returns a step trace: which rules were checked, which condition failed, which rule matched.
   Real sign-ins store their trace in the audit log, so "why was Dana denied?" is one click.
3. **Self-hosted, policy-as-data, open.** Policies are versioned rows with publish history and
   one-click revert; the whole thing is MIT, runs with `docker compose up`.

## SIGNATURE INTERACTION — Policy Studio (carries the demo)
Left: ordered rule list for the draft (drag-and-drop to reorder, keyboard reorder Alt+↑/↓,
inline edit conditions/action). Right top: **Simulator** (pick user, app, zone, country,
platform, risk → decision + trace, updates live, debounced ~150 ms). Right bottom: **Impact
heatmap** — rows = groups (expand to users), columns = apps, cells coloured by outcome
(allow / MFA / deny) with a "changed vs published" ring; header counters "+12 newly denied,
−30 MFA". Every edit (reorder, toggle, condition change) re-requests impact from the API
(debounced 150 ms). Publish button with a confirm that lists the changes.

## SCOPE BOX (hard caps)
- ≤ 40 API endpoints (ceiling, not target) and exactly these 5 screens + sign-in:
  1. **Overview** — counts, sign-ins last 24h by outcome (small chart), recent denials.
  2. **People** — directory table (search, filter by group/status), user drawer: profile,
     groups, enrolled factors (data flags: totp / webauthn / none), apps they can reach,
     suspend/activate. Create/edit user.
  3. **Groups** — list + detail: members (add/remove), app assignments.
  4. **Apps** — registered OIDC apps: create/edit (name, redirect URIs, client id shown,
     client secret shown once on create), assigned groups, which policy applies.
  5. **Policies** — list of policies + Policy Studio (signature) + publish history/revert.
  (Audit log lives as a panel on Overview and a tab in the user drawer; not its own screen.)
- Minimal real OIDC provider: discovery, JWKS, /authorize (auth code + PKCE S256 only, uses the
  Lintel session; evaluates the app's published policy; MFA step is a simulated "approve"
  page for demo), /token, /userinfo. Ed25519 or RS256 signed ID tokens. These count toward 40.
- Domain logic lives in ONE place: the Rust policy engine (api). The frontend calls
  POST simulate / impact for every computed result. Never re-implement evaluation in TS.
- Realistic seed (env flag): ~120 people across 8 departments/groups, 3 countries, 10 apps
  (e.g. "Payroll", "Code Hosting", "CRM", "Wiki", "Design Tool", "Data Warehouse"... generic
  names, not brands), 3 network zones (Office HQ, VPN, Anywhere), 2 policies with 4–6 rules,
  ~2,000 sign-in audit events over 14 days, a draft with a pending change.
- Admin sign-in for the console: users table flag is_admin; argon2id; server-side sessions.
- OUT OF SCOPE: SCIM/LDAP/HR imports, CSV import/export, SAML, real TOTP/WebAuthn ceremonies
  (factors are enrollment flags + a simulated approve step), self-service password reset,
  multi-tenancy, admin role hierarchy, email sending, custom attributes beyond the fixed set,
  branding/theming of the hosted sign-in page.

## Non-negotiables
Distinctive, keyboard-first UI (command palette Ctrl/⌘K to jump to person/app/policy; `/`
focuses search; `g p` / `g g` / `g a` / `g o` navigation), good empty states, full dark theme.
