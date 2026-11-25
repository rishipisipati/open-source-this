#!/usr/bin/env bash
# Import a Maildir tree you supply yourself (for example the public Enron email dataset, extracted
# to .../maildir/<custodian>/<folder>/<n>.) into Winnow as a new, separate matter.
#
# This script never downloads, bundles or commits any data. The Enron dataset contains real
# people's personal email: keep it out of shared or public deployments. Imported matters have no
# ground truth, so the demo reviewer and the elusion "actual recall" panel are not available.
#
# Usage: DATABASE_URL=postgres://... scripts/import-enron.sh <path-to-extracted-maildir> [matter name]
# Binary: $WINNOW_API_BIN, else `winnow-api` on PATH, else api/target/release|debug/winnow-api.
set -euo pipefail

if [ $# -lt 1 ] || [ "$1" = "-h" ] || [ "$1" = "--help" ]; then
  sed -n '2,11p' "$0" | sed 's/^# \{0,1\}//'
  exit 2
fi
src=$1
matter=${2:-"Enron email (imported)"}
[ -d "$src" ] || { echo "not a directory: $src" >&2; exit 1; }
: "${DATABASE_URL:?set DATABASE_URL to the Winnow database}"

here=$(cd "$(dirname "$0")/.." && pwd)
bin=${WINNOW_API_BIN:-}
if [ -z "$bin" ]; then
  if command -v winnow-api >/dev/null 2>&1; then bin=$(command -v winnow-api)
  elif [ -x "$here/api/target/release/winnow-api" ]; then bin="$here/api/target/release/winnow-api"
  elif [ -x "$here/api/target/debug/winnow-api" ]; then bin="$here/api/target/debug/winnow-api"
  else echo "winnow-api binary not found; build it (cd api && cargo build --release) or set WINNOW_API_BIN" >&2; exit 1
  fi
fi

custodians=$(find "$src" -mindepth 1 -maxdepth 1 -type d | wc -l | tr -d ' ')
echo "importing $custodians custodian folder(s) from $src as matter \"$matter\""
"$bin" import-maildir "$src" --matter "$matter"
echo "done. Start the API with WINNOW_ACTIVE_MATTER=<the id above> to review it (the search index builds on start)."
