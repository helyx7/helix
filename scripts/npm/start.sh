#!/usr/bin/env bash
# npm start — start the installed systemd user service and print the alias URL.
set -euo pipefail

# shellcheck disable=SC1091
source "$(dirname "$0")/common.sh"

PORT="$(helix_port)"
HOST="${HELIX_HOST_ALIAS:-helix.localhost}"

if ! systemctl --user cat helix >/dev/null 2>&1; then
  echo "!! service utilisateur « helix » absent."
  echo "   installe-le avec : npm run setup (ou ./scripts/install.sh)"
  echo "   pour développer sans service : npm run dev"
  exit 1
fi

systemctl --user start helix

for _ in $(seq 1 20); do
  if curl -fsS -m 1 "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1; then
    echo "Helix : http://$HOST:$PORT"
    exit 0
  fi
  sleep 0.5
done

echo "!! le service ne répond pas sur le port $PORT"
systemctl --user status helix --no-pager --lines=10 || true
exit 1
