#!/usr/bin/env bash
# npm run helvyx / npm run dev
# Builds the debug binary and serves it on http://helvyx.localhost:8790.
# It does not touch the systemd service (which keeps running on its own port).
set -euo pipefail

# shellcheck disable=SC1091
source "$(dirname "$0")/common.sh"

# Dev-only overrides. Never sourced by start/open/cli, so the service config
# and the real port stay untouched.
if [ -f .env.local ]; then
  set -a
  # shellcheck disable=SC1091
  . ./.env.local
  set +a
fi

PORT="${HELVYX_PORT:-8790}"
HOST="${HELVYX_HOST_ALIAS:-helvyx.localhost}"
URL="http://$HOST:$PORT"

if port_busy "$PORT"; then
  if curl -fsS -m 2 "$URL/healthz" 2>/dev/null | grep -q '"service":"helvyx"'; then
    echo "Helvyx dev tourne déjà : $URL"
    if [ "${HELVYX_NO_OPEN:-0}" != "1" ] && command -v xdg-open >/dev/null 2>&1; then
      xdg-open "$URL" >/dev/null 2>&1 &
    fi
    exit 0
  fi
  echo "!! le port $PORT est déjà utilisé."
  echo "   change HELVYX_PORT dans .env.local, ou arrête l'autre instance."
  ss -ltnp 2>/dev/null | grep -E "[:.]$PORT " | head -3
  exit 1
fi

echo "==> build (debug)"
cargo build -p helvyx-cli

echo
echo "Helvyx dev   : $URL"
echo "Alias       : $HOST (les navigateurs le résolvent vers 127.0.0.1)"
echo "Compte      : celui de ton installation (même base)"
echo "Arrêt       : Ctrl+C"
echo

exec "$ROOT/target/debug/helvyx" serve --port "$PORT"
