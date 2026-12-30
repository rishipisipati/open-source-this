#!/usr/bin/env bash
# Build crates/wasm into web/src/wasm/pkg (ADR §2).
#   1. cargo build --release --target wasm32-unknown-unknown -p tells-wasm
#      (normal target if installed; otherwise build-std from rust-src, used in the sandbox)
#   2. wasm-bindgen --target web --omit-default-module-path, names/producers removed
#   3. wasm-opt -Oz if it is on PATH (optional)
# Never strips the profile (bindgen needs the target_features section).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
TARGET=wasm32-unknown-unknown
OUT="$ROOT/web/src/wasm/pkg"
BINDGEN="${WASM_BINDGEN:-wasm-bindgen}"
command -v "$BINDGEN" >/dev/null 2>&1 || BINDGEN="$HOME/.cargo/bin/wasm-bindgen"

want_bindgen="0.2.131"
have_bindgen="$("$BINDGEN" --version 2>/dev/null | awk '{print $2}')" || true
if [ "$have_bindgen" != "$want_bindgen" ]; then
  echo "build-wasm: need wasm-bindgen-cli $want_bindgen (found '${have_bindgen:-none}')." >&2
  echo "  cargo install wasm-bindgen-cli --version $want_bindgen --locked" >&2
  exit 1
fi

if rustup target list --installed 2>/dev/null | grep -qx "$TARGET"; then
  echo "build-wasm: using installed $TARGET target"
  cargo build --release --locked --target "$TARGET" -p tells-wasm
else
  echo "build-wasm: $TARGET not installed; falling back to -Zbuild-std (needs rust-src)"
  RUSTC_BOOTSTRAP=1 cargo build --release --locked --target "$TARGET" -p tells-wasm \
    -Zbuild-std=std,panic_abort
fi

rm -rf "$OUT"
mkdir -p "$OUT"
"$BINDGEN" "$CARGO_TARGET_DIR/$TARGET/release/tells_wasm.wasm" \
  --target web --omit-default-module-path \
  --remove-name-section --remove-producers-section \
  --out-dir "$OUT"

if command -v wasm-opt >/dev/null 2>&1; then
  # Features are detected from the target_features section (why the profile never strips).
  wasm-opt -Oz "$OUT/tells_wasm_bg.wasm" -o "$OUT/tells_wasm_bg.wasm"
  echo "build-wasm: wasm-opt -Oz applied"
fi

# The glue must not resolve the module by URL (no fetch under connect-src 'none').
if grep -q "import.meta.url" "$OUT/tells_wasm.js"; then
  echo "build-wasm: glue references import.meta.url; check wasm-bindgen flags" >&2
  exit 1
fi
printf 'build-wasm: %s bytes -> %s\n' "$(wc -c < "$OUT/tells_wasm_bg.wasm")" "${OUT#"$ROOT"/}"
