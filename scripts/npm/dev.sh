#!/usr/bin/env bash
# npm run helix / npm run dev
# Builds the debug binary and serves it on http://helix.localhost:8790.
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

PORT="${HELIX_PORT:-8790}"
HOST="${HELIX_HOST_ALIAS:-helix.localhost}"

if port_busy "$PORT"; then
  echo "!! le port $PORT est déjà utilisé."
  echo "   change HELIX_PORT dans .env.local, ou arrête l'autre instance."
  ss -ltnp 2>/dev/null | grep -E "[:.]$PORT " | head -3
  exit 1
fi

echo "==> build (debug)"
cargo build -p helix-cli

echo
echo "Helix dev   : http://$HOST:$PORT"
echo "Alias       : $HOST (les navigateurs le résolvent vers 127.0.0.1)"
echo "Compte      : celui de ton installation (même base)"
echo "Arrêt       : Ctrl+C"
echo

exec "$ROOT/target/debug/helix" serve --port "$PORT"
