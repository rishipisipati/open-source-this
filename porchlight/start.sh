#!/usr/bin/env bash
# Start Porchlight on the first free local port (3000, 3001, …) and print the URL.
# Usage: ./start.sh            -> picks a free port, builds and runs in the background
#        ./start.sh 4500       -> starts searching from 4500
#        WEB_PORT=8088 ./start.sh -> use exactly this port
set -euo pipefail
cd "$(dirname "$0")"

in_use() {
  local port=$1
  if command -v lsof >/dev/null 2>&1; then
    lsof -nP -iTCP:"$port" -sTCP:LISTEN >/dev/null 2>&1 && return 0
  fi
  # Fallback: anything answering on localhost?
  (exec 3<>"/dev/tcp/127.0.0.1/$port") >/dev/null 2>&1 && return 0
  return 1
}

if [[ -z "${WEB_PORT:-}" ]]; then
  port=${1:-3000}
  limit=$((port + 200))
  while in_use "$port"; do
    port=$((port + 1))
    if (( port > limit )); then echo "No free port found near ${1:-3000}" >&2; exit 1; fi
  done
  export WEB_PORT=$port
fi

echo "▶ Starting Porchlight on port $WEB_PORT …"
docker compose up --build -d
echo
echo "✓ Porchlight is running at http://localhost:$WEB_PORT"
echo "  Logs: docker compose logs -f   ·   Stop: docker compose down"
