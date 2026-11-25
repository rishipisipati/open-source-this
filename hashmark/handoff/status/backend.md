# BACKEND lane status
Done (all 32 contract ops implemented + tested):
- migrations/0002_domain.sql (= arch/schema.sql). Cargo: axum/multipart, tokio fs+io-util, tower-http fs.
- domain/: windowing (lead/lag/clamp, toggle start/stop, exclusive groups, trim normalise, labels, duration clamp),
  matrix, sorter (+plain words), sim (SplitMix64, 1 Hz script + 10 Hz positions per window, golden seed 20260412 = 233 events),
  scoring, codewin (validation + football template), clips (telestration rules). 31 unit tests.
- store/ (matches, code_windows, instances, playlists; UNNEST batch writes), http/ (matches, video, code_windows,
  instances [+matrix, sorter], playlists, params). Media router: no body limit + 4 h timeout; rest keeps 30 s.
- error.rs: +UnsupportedFile(415), TooLarge(413), RangeNotSatisfiable(416, Content-Range */size); 23P01 -> 409.
- config: HASHMARK_MEDIA_DIR (default ./media), HASHMARK_MAX_UPLOAD_BYTES (default 2 GiB).
- seed_demo: Football window (12 buttons, 3 label groups), Spring Cup (259 inst.), League R7 (252), drill (0),
  playlists "Shots on target" (6 clips, 2 telestrated), "Set pieces" (6, 1). Practice score Spring Cup: P 0.91 / R 0.86.
- tests: matches, code_windows, coding, playlists, video (+ auth, contract_coverage) all green.
- infra: compose media volume, api/Dockerfile /data/media owned by 65532, nginx video location (2100m, no buffering),
  .env.example footage vars, DEPLOY_AWS.md section 7b EFS + task def volume + teardown + ALB idle 300 s.
Contract notes (no YAML change): PATCH /instances "no room" -> 422 (contract has no 409 there);
practice-score tolerance out of range is clamped (no 422 in contract); malformed multipart stream -> 400.
"Ownership" = single-team install: every id is existence-checked (404) and cross-checked (button/labels in the
match's window, label target in the same match, clip instances exist, reorder ids belong to the playlist).
Compile DB `hashmark` on :5433 is migrated + seeded by the binary (usable for smoke). .sqlx regenerated (76 queries).
Last green check (2026-11-25): cargo build, SQLX_OFFLINE=true build, cargo test, clippy --all-targets -D warnings.
Next: nothing required; answer lead/frontend questions.
