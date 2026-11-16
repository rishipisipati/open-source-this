# Lintel endpoints (37) — read this first; openapi.yaml is the contract

Conventions: JSON over cookie session `lintel_session`; /api/v1 is admin-only except `auth/*`. Unsafe methods need `Origin` = public URL. Errors `application/problem+json` {type `urn:lintel:problem:<code>`, title, status, detail, errors{field: msg}}; any /api/v1 op may return 401 `unauthenticated` / 403 `not-admin`|`csrf`. Ids UUID v7, timestamps RFC 3339 UTC. Paginated = `limit` (1-100, def 50) + opaque `cursor` -> `{items, next_cursor}` (client keeps a cursor stack for Prev). Groups/apps/policies/zones lists are bounded and unpaginated.

## Auth & sign-in
- POST /api/v1/auth/login — email+password (+`return_to` for hosted OIDC sign-in); console requires is_admin (403 not-admin); 429 rate-limited; sets cookie -> {user, redirect_to}
- POST /api/v1/auth/logout — delete server session, clear cookie -> 204
- GET /api/v1/auth/me — current session user {id,email,display_name,is_admin} (any role; app boot)
- POST /api/v1/auth/mfa — simulated MFA approve {interaction_id} for pending OIDC sign-in -> {redirect_to} (back to /oidc/authorize)

## Overview
- GET /api/v1/overview — {counts{users,groups,apps,policies}, signins_24h[24]{hour_start,allow,mfa,deny}, pending_drafts[PolicySummary]}
- GET /api/v1/audit-events — sign-in events newest first; filters user_id, outcome; paginated; each item has user, app, outcome, reason, policy{id,name,version}, matched_rule_name, context, trace (Recent denials, drawer Activity, "Why?")

## People
- GET /api/v1/users — q (name/email), group_id, status; paginated; {items[UserSummary], total, next_cursor} (also palette + user comboboxes)
- POST /api/v1/users — create {email, display_name, department, country, is_admin?, password?, group_ids?}; 409 email-taken
- GET /api/v1/users/{userId} — drawer: UserSummary + has_password, groups[], created/updated
- PATCH /api/v1/users/{userId} — partial: profile, is_admin, factors[] (replace set), password, status (suspended kills sessions; undo = active)
- GET /api/v1/users/{userId}/access — assigned apps with published-policy Decision in default context (drawer Apps tab)

## Groups
- GET /api/v1/groups — all groups {id,name,description,member_count,app_count}
- POST /api/v1/groups — {name, description?}; 409 name-taken
- GET /api/v1/groups/{groupId} — detail + apps[]
- PATCH /api/v1/groups/{groupId} — name/description; `app_ids` replaces assigned apps (Assign app / unassign)
- GET /api/v1/groups/{groupId}/members — members, paginated, UserPage
- POST /api/v1/groups/{groupId}/members — {user_ids[]} idempotent -> {added, member_count}
- DELETE /api/v1/groups/{groupId}/members/{userId} — remove member -> 204

## Apps
- GET /api/v1/apps — all apps (card grid + edit drawer data): client_id, redirect_uris, policy{id,name}, group_ids
- POST /api/v1/apps — {display_name, redirect_uris[], policy_id, group_ids?} -> 201 App + `client_secret` (shown once)
- PATCH /api/v1/apps/{appId} — name, redirect_uris, policy_id, group_ids (replace set)

## Zones
- GET /api/v1/network-zones — zones {id,name,cidrs[],is_default} for condition editor + simulator

## Policies (Studio)
- GET /api/v1/policies — {id,name,app_count,published_version,draft_change_count,updated_at}
- POST /api/v1/policies — {name, default_action?} -> Policy (v1 published: default rule only)
- GET /api/v1/policies/{policyId} — Studio load: apps[], published VersionSummary, draft{based_on_version, revision, has_changes, rules[], default_action, changes[]}
- PUT /api/v1/policies/{policyId}/draft — autosave {revision, rules[], default_action}; 409 draft-conflict -> Draft (with changes[])
- DELETE /api/v1/policies/{policyId}/draft — discard draft -> Draft (= published)
- GET /api/v1/policies/{policyId}/versions — history newest first, paginated, VersionSummary
- POST /api/v1/policies/{policyId}/versions — publish {based_on_version, draft_revision} or revert {based_on_version, source_version} -> 201 PolicyVersion; 409 version-conflict, 422 no-changes
- GET /api/v1/policies/{policyId}/versions/{version} — one version with rules (History "View", revert source)
- POST /api/v1/policies/{policyId}/simulate — {against draft|published, rules?, default_action?, context{user_id,app_id,zone_id,country,platform,risk}} -> {decision, trace, published{version,outcome,matched_rule_name}, app_uses_policy}
- POST /api/v1/policies/{policyId}/impact — {rules?, default_action?, context?{zone_id,platform,risk,country}, expand_group_ids?} -> {apps[], groups[{cells[{outcome,counts,published_counts,not_assigned,changed}]}], counters{newly_denied,newly_mfa,no_longer_mfa,newly_allowed,changed_pairs,evaluated_pairs}, expanded[users cells]}

## OIDC (issuer = PUBLIC_URL/oidc)
- GET /oidc/.well-known/openid-configuration — discovery
- GET /oidc/jwks — Ed25519 public keys (OKP, EdDSA)
- GET /oidc/authorize — code + PKCE S256; no session -> 302 /signin?return_to; evaluates app's published policy; deny -> redirect_uri?error=access_denied; mfa -> 302 /signin/mfa?interaction=..; allow -> redirect_uri?code&state; writes audit event
- POST /oidc/token — form: authorization_code + code_verifier; client_secret_basic|post -> {access_token, id_token, expires_in 600}; RFC 6749 errors
- GET /oidc/userinfo — Bearer access token -> {sub, email, email_verified, name}

Shared types (see openapi components): Rule{id,name,enabled,conditions[Condition{field,op,values}],action Action{type allow|mfa|deny, factor, frequency, hours}}, Decision, Trace{pre_checks[], steps[], remaining_not_evaluated}, EvalContext.
