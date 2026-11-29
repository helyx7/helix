#!/usr/bin/env bash
# Helix — configurer les notifications push (ntfy) depuis Termux.
#
# Affiche l'URL d'abonnement au sujet ntfy (https://ntfy.sh/<sujet>), ouvre-la
# dans le navigateur si termux-open-url est disponible, et lance un message
# test vers le sujet.
set -euo pipefail

CONFIG="/home/aidan/.config/helix/config.toml"
NTFY_URL="https://ntfy.sh"

topic="$(grep -oP 'ntfy_topic = "\K[^"]+' "$CONFIG" 2>/dev/null | head -1 || true)"
[ -n "$topic" ] || topic="$(date +%s)"

url="${NTFY_URL}/${topic}"
echo "Abonne-toi au sujet Helix depuis l'app ntfy :"
echo "  ${url}"

if command -v termux-open-url >/dev/null 2>&1; then
    termux-open-url "$url" || true
fi

if command -v curl >/dev/null 2>&1; then
    curl -fsS -m 5 -d "test helix" "$url" -o /dev/null -w "test envoyé (http %{http_code})\n" || true
fi
