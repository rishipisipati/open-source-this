# arch status
done: openapi.yaml (25 operations, 2287 lines), endpoints.md, schema.sql, moments.md (47 lines), ADR.md (73 lines)
in progress: none
not started: none
last green check: redocly lint valid, 1 warning (GET /api/health has no 4xx; intended);
  prism mock on 4010: health 200, matches 200, snapshot 200, gsi 200, live without cookie 401; stopped.
  schema.sql applied cleanly in a throwaway PG16 cluster (removed after): ticks 126 B/row,
  snapshot = backward PK scan, one-live-match unique index rejects a 2nd live row, band query OK.
key decisions: SSE (/api/live/stream) + GET /api/live; normalized ticks (PK only) + inventory change log
  + raw GSI kept for newest 5 matches; aggregates/curves/items/deaths/moments written at match end;
  lifecycle: start on PRE_GAME/IN_PROGRESS, end on POST_GAME, 300 s timeout -> incomplete (reopenable).
next step: freeze; implementers read endpoints.md first.
