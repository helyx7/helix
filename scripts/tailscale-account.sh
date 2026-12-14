#!/usr/bin/env bash
# Switch this machine to another Tailscale account and re-point Helvyx.
#
#   ./scripts/tailscale-account.sh
#
# Must be run in a real terminal (sudo asks for your password). Do NOT run it
# over Tailscale SSH: logging out kills the session you are using.
#
# What it does:
#   1. logs the node out of the current tailnet,
#   2. starts a new login (open the printed URL, choose the NEW account),
#   3. waits for the node, re-creates `tailscale serve` on the Helvyx port,
#   4. writes the new https://….ts.net URL into config.toml and restarts Helvyx.
#
# The old URL, the old PWA icon and the old calendar subscription stop working.
# The phone must sign in to Tailscale with the new account too.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CONF="${HELVYX_CONFIG:-$HOME/.config/helvyx/config.toml}"

if ! command -v tailscale >/dev/null 2>&1; then
  echo "!! tailscale introuvable"
  exit 1
fi

PORT=$(grep -E '^port *= *[0-9]+' "$CONF" 2>/dev/null | head -1 | tr -dc '0-9')
PORT=${PORT:-8787}

echo "Compte / nœud actuel :"
tailscale status 2>&1 | head -3
echo
echo "Le nœud va quitter le tailnet actuel."
echo "L'URL https actuelle, la PWA installée et l'abonnement calendrier cesseront"
echo "de fonctionner. Le PC reste joignable en local sur http://helvyx.localhost:$PORT."
echo
read -r -p "Continuer ? [o/N] " answer
case "$answer" in
  o|O|oui|OUI) ;;
  *) echo "annulé"; exit 1 ;;
esac

echo
echo "==> déconnexion du compte actuel"
sudo tailscale logout

echo
echo "==> connexion"
echo "    Ouvre l'URL affichée ci-dessous et choisis le NOUVEAU compte."
echo "    (Si aucune URL n'apparaît : sudo tailscale up --force-reauth)"
echo
sudo tailscale up

echo
echo "==> attente du nœud…"
STATE=""
for _ in $(seq 1 60); do
  STATE=$(tailscale status --json 2>/dev/null \
    | grep -m1 '"BackendState"' \
    | sed -E 's/.*"BackendState": "([^"]+)".*/\1/')
  [ "$STATE" = "Running" ] && break
  sleep 1
done

DNS=$(tailscale status --json 2>/dev/null \
  | grep -m1 '"DNSName"' \
  | sed -E 's/.*"DNSName": "([^"]+)".*/\1/' \
  | sed 's/\.$//')

if [ -z "$DNS" ] || [ "$STATE" != "Running" ]; then
  echo "!! le nœud n'est pas connecté (état: ${STATE:-inconnu})."
  echo "   termine la connexion, puis : sudo tailscale serve --bg $PORT"
  exit 1
fi

echo "    nouveau nom : $DNS"

echo
echo "==> HTTPS (Tailscale peut demander d'activer HTTPS dans le nouveau tailnet)"
sudo tailscale serve --bg "$PORT"

echo
echo "==> mise à jour de $CONF"
sed -i "s|^base_url = .*|base_url = \"https://$DNS\"|" "$CONF"
sed -i "s|^secure_cookies = .*|secure_cookies = true|" "$CONF"
systemctl --user restart helvyx
sleep 1

if curl -fsS -m 10 "https://$DNS/healthz" >/dev/null 2>&1; then
  echo
  echo "Helvyx : https://$DNS"
else
  echo
  echo "!! https://$DNS ne répond pas encore."
  echo "   Vérifie : tailscale serve status"
  echo "   Puis : sudo tailscale serve --bg $PORT"
fi

cat <<EOF

À faire sur le téléphone
  1. Tailscale : se déconnecter de l'ancien compte, se connecter au nouveau.
  2. Ouvrir https://$DNS dans Chrome → se connecter → « Installer l'application ».
  3. Réinstaller la PWA : l'ancienne icône pointe vers l'ancienne URL.
  4. Réajouter le calendrier : helvyx connect (nouvelle URL ICS).
EOF
