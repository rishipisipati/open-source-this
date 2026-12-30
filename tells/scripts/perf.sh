#!/usr/bin/env bash
# 1M-message performance run (docs/METRICS.md "Performance").
#   scripts/perf.sh [N]   (default 1000000)
# 1. tells-samplegen --messages N -> target/perf/
# 2. native: crates/core/tests/analysis_perf.rs in release (peak RSS from /proc/self/status)
# 3. wasm in Node (same pkg the browser uses), if web/src/wasm/pkg exists
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
N="${1:-1000000}"
OUT="$CARGO_TARGET_DIR/perf"
rm -rf "$OUT" && mkdir -p "$OUT"

echo "== machine"
uname -srm
grep -m1 'model name' /proc/cpuinfo 2>/dev/null || true
echo "cpus: $(nproc)"
free -h 2>/dev/null | head -2 || true

echo "== generate $N messages"
cargo run --release --locked -q -p tells-samplegen -- "$OUT" --messages "$N"

echo "== native (release)"
BIN=$(cargo test --release --locked -q -p tells-core --test analysis_perf --no-run --message-format=json \
  | grep -o '"executable":"[^"]*analysis_perf[^"]*"' | tail -1 | cut -d'"' -f4)
TELLS_PERF_DIR="$OUT" "$BIN" --ignored --nocapture 2>&1 \
  | grep -E 'perf:' || true

if [ -f web/src/wasm/pkg/tells_wasm.js ]; then
  echo "== wasm in Node $(node --version)"
  node --max-old-space-size=4096 scripts/perf-wasm.mjs "$ROOT/web/src/wasm/pkg" "$OUT"
fi
