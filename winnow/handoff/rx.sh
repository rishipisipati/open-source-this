#!/usr/bin/env bash
# Run a shell command inside the winnow-rust dev container, in the container path matching your host cwd.
# Usage: handoff/rx.sh 'cargo test -q 2>&1 | tail -20'
set -euo pipefail
HOST_ROOT="/Users/rishipisipati/Documents/Github/open source this"
rel="${PWD#"$HOST_ROOT"}"
[ "$rel" = "$PWD" ] && rel="/winnow/api"
exec docker exec -i -w "/work$rel" \
  -e CARGO_TARGET_DIR=/target \
  -e DATABASE_URL=postgres://postgres@winnow-pg:5432/winnow \
  -e TEST_DATABASE_URL=postgres://postgres@winnow-pg:5432/postgres \
  -e CARGO_BUILD_JOBS=6 -e RUSTUP_HOME=/usr/local/rustup -e CARGO_HOME=/usr/local/cargo \
  -e PATH=/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
  winnow-rust bash -c "$*"
