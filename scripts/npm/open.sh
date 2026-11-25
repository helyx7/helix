#!/usr/bin/env bash
# npm run open — open the hub in the browser via the helix.localhost alias.
set -euo pipefail

# shellcheck disable=SC1091
source "$(dirname "$0")/common.sh"

PORT="$(helix_port)"
HOST="${HELIX_HOST_ALIAS:-helix.localhost}"
URL="${HELIX_URL:-http://$HOST:$PORT}"

if ! curl -fsS -m 2 "$URL/healthz" >/dev/null 2>&1; then
  echo "!! rien ne répond sur $URL"
  echo "   démarre le service : npm start"
  echo "   ou le mode dev     : npm run dev"
  exit 1
fi

echo "Helix : $URL"
if command -v xdg-open >/dev/null 2>&1; then
  xdg-open "$URL" >/dev/null 2>&1 &
else
  echo "xdg-open absent : ouvre l'URL manuellement."
fi
