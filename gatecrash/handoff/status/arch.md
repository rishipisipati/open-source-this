# ARCH v2 status - DONE (FROZEN v2 2026-11-29)
- Done: schema-v2.sql (migration 0003; applied cleanly on a scratch DB over 0001+0002 with v1 rows; backfill verified; scratch DB dropped, Postgres stopped).
- Done: openapi.yaml 0.2.0 (20 operations, 1763 lines). redocly lint valid (2 pre-existing v1 warnings: localhost server, unused Forbidden); examples valid; prism mock smoke 200 on all 4 new GETs + POST /rides + answers.
- Done: endpoints.md ("FROZEN v2" first line, (v2) marks, rows 17-20), ADR.md "v2" section (60 lines, flow->endpoint gate passed), changes-v2.md (breaking shapes + reasons, additive list, DB, lane notes).
- Key decisions: courses = (bank, seed) with no table (items immutable); records/ghost derived from finished speedrun rides + presentations; timing = served_at + 1 s lead, client paused_ms, clamp [300, timeout_ms]; splits every ceil(n/5) cleared; Classic finish = POST quit -> end_reason finished; tz = IANA stored on POST /rides; streak credit at the 5th answered gate of a ride.
- Breaking v1 shapes: Ride.pips/health nullable, end_reason + finished, new required fields (BE expect tests).
- Last green check: redocly lint + prism smoke (2026-11-29).
- Next: none for ARCH; contract changes now need an ADR note + lane heads-up.
- v1 backups + patch script: scratchpad (not needed by lanes).
