# Contract changes (lead-approved)

## C1 (2026-11-20) — ADR §8 acks
- APPROVED: Access tab "Remove" for direct grants (preview `grant_remove` → `DELETE /grants/{id}`).
- APPROVED: sources configured via `COFFER_SOURCES` env at boot; no add-source endpoint. Files "No storage connected" copy becomes: "No storage connected. Set COFFER_SOURCES and restart, or ask an admin." Policy empty state explains the same.
- APPROVED (endpoint #35): `GET /api/s/{token}` — open a share link. Streams the file (or for a folder link: 200 JSON `{name, files:[{name,size_bytes}]}` is NOT needed — folder links return 409 `folder_link_unsupported` in v1). `anyone` links need no session; `org` links need a valid session (401 otherwise). 404 `link_not_found` for unknown/revoked/expired; 403 `blocked_by_label_rule` when the label rule blocks links. Audits `link.open` / `access.blocked`. Backend adds it to openapi.yaml and endpoints.md (owned exception). The ShareLink `url` points to `${public_origin}/api/s/{token}`. Frontend needs no new UI beyond showing/copying that URL.
- Seed: 1,500–3,000 files. Demo login `admin@fernhill.example` / `fernhill-demo-2026`.
