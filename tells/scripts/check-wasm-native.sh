#!/usr/bin/env bash
# The demo view must be byte-identical natively and in wasm (integer maths, no libm).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
TMP="$(mktemp -d)"
TELLS_DUMP="$TMP/native.json" cargo test --release --locked -q -p tells-core --test analysis_perf \
  dump_demo_view -- --ignored >/dev/null
node scripts/wasm-demo.mjs "$ROOT/web/src/wasm/pkg" > "$TMP/wasm.json"
if cmp -s "$TMP/native.json" "$TMP/wasm.json"; then
  echo "check-wasm-native: identical ($(wc -c < "$TMP/wasm.json") bytes)"
else
  echo "check-wasm-native: DIFFERENT (see $TMP)" >&2
  exit 1
fi
rm -rf "$TMP"
