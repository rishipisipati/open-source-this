#!/usr/bin/env bash
# Instantiate the starter template into a new project directory.
#   scripts/init.sh <slug> <Name> [target-dir]      e.g. scripts/init.sh acme Acme ../acme
# slug: lowercase letters/digits (crate, cookie, compose, AWS names). Name: display name.
# Replaces __APP_SLUG__, __APP_NAME__, __APP_ENV__ (= uppercase slug) in file contents and in
# file/dir names; binary files are copied untouched. Portable (GNU/BSD sed not required).
set -euo pipefail

usage() { echo "usage: $0 <slug> <Name> [target-dir]" >&2; exit 2; }
[ $# -ge 2 ] || usage
slug=$1
name=$2
dest=${3:-../$slug}
case $slug in
  [a-z]*) ;;
  *) echo "slug must start with a lowercase letter" >&2; exit 2 ;;
esac
if printf '%s' "$slug" | LC_ALL=C grep -q '[^a-z0-9]'; then
  echo "slug may contain only lowercase letters and digits" >&2; exit 2
fi
env_prefix=$(printf '%s' "$slug" | tr '[:lower:]' '[:upper:]')

src=$(cd "$(dirname "$0")/.." && pwd)
if [ -e "$dest" ] && [ -n "$(ls -A "$dest" 2>/dev/null)" ]; then
  echo "target $dest exists and is not empty" >&2; exit 1
fi
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
case $dest in "$src"|"$src"/*) echo "target must be outside the template" >&2; exit 1 ;; esac

# Copy (never build outputs).
(cd "$src" && tar cf - \
  --exclude='./api/target' --exclude='./web/node_modules' --exclude='./web/dist' \
  --exclude='./web/test-results' --exclude='./web/playwright-report' --exclude='./scripts' .) \
  | (cd "$dest" && tar xf -)

# Escape replacement text for sed (delimiter |).
esc() { printf '%s' "$1" | sed -e 's/[\\|&]/\\&/g'; }
r_slug=$(esc "$slug"); r_name=$(esc "$name"); r_env=$(esc "$env_prefix")

# 1) contents: text files containing a placeholder (grep -I skips binary files).
grep -rlI '__APP_\(SLUG\|NAME\|ENV\)__' "$dest" | while IFS= read -r f; do
  tmp="$f.init.$$"
  sed -e "s|__APP_SLUG__|$r_slug|g" -e "s|__APP_NAME__|$r_name|g" -e "s|__APP_ENV__|$r_env|g" "$f" > "$tmp"
  cat "$tmp" > "$f" && rm -f "$tmp"   # keeps the original file mode
done

# 2) names: deepest first so parent renames do not break child paths.
find "$dest" -depth -name '*__APP_*' | while IFS= read -r p; do
  base=$(basename "$p")
  new=$(printf '%s' "$base" | sed -e "s|__APP_SLUG__|$r_slug|g" -e "s|__APP_NAME__|$r_name|g" -e "s|__APP_ENV__|$r_env|g")
  mv "$p" "$(dirname "$p")/$new"
done

# 3) ARCH starts from the base contract.
[ -f "$dest/handoff/arch/openapi.yaml" ] || cp "$dest/handoff/arch/openapi.base.yaml" "$dest/handoff/arch/openapi.yaml"
[ -f "$dest/handoff/arch/endpoints.md" ] || cp "$dest/handoff/arch/endpoints.base.md" "$dest/handoff/arch/endpoints.md"

left=$(grep -rlI '__APP_\(SLUG\|NAME\|ENV\)__' "$dest" || true)
[ -z "$left" ] || { echo "placeholders left in: $left" >&2; exit 1; }
echo "created $dest ($name, slug $slug, env prefix ${env_prefix}_)"
