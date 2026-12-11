#!/usr/bin/env bash
# Gère le jeton de l'URL ICS de Helix (#33). À lancer DANS le conteneur CT 101 (root).
#   ./scripts/calendar-token.sh status    # où est le jeton (jamais sa valeur)
#   ./scripts/calendar-token.sh migrate   # sort le jeton de config.toml vers secrets/calendar.env
#   ./scripts/calendar-token.sh rotate    # nouveau jeton : l'ancienne URL ICS cesse de marcher
# Le jeton n'est jamais affiché. Après rotate, relis la nouvelle URL avec « helix connect »
# et réabonne les calendriers (Google, Apple, Outlook) à la nouvelle adresse.
set -euo pipefail

dir=/srv/helix/secrets
file="$dir/calendar.env"
cfg=/srv/helix/config.toml

in_config() { grep -Eq '^[[:space:]]*token[[:space:]]*=[[:space:]]*"[^"]+"' "$cfg" 2>/dev/null; }

write_token() { # $1 = valeur ; écrit root:helix 640
  install -d -m 750 -o root -g helix "$dir"
  ( umask 027; printf 'HELIX_CALENDAR_TOKEN=%s\n' "$1" > "$file" )
  chown root:helix "$file"; chmod 640 "$file"
}

case "${1:-status}" in
  status)
    if [ -s "$file" ]; then echo "jeton dans $file"; else echo "pas de fichier $file"; fi
    if in_config; then echo "ATTENTION : un jeton est encore dans $cfg (lance : $0 migrate)"; else echo "rien dans config.toml"; fi
    ;;
  migrate)
    in_config || { echo "Aucun jeton dans $cfg : rien à migrer."; exit 0; }
    tok=$(sed -nE 's/^[[:space:]]*token[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$cfg" | head -n1)
    write_token "$tok"; unset tok
    # Vide la valeur sans changer propriétaire ni droits de config.toml.
    tmp=$(mktemp); sed -E 's/^([[:space:]]*token[[:space:]]*=[[:space:]]*)"[^"]+"/\1""/' "$cfg" > "$tmp"
    cat "$tmp" > "$cfg"; rm -f "$tmp"
    systemctl restart helix
    echo "Jeton déplacé vers $file, config.toml nettoyé, helix redémarré."
    ;;
  rotate)
    write_token "$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')"
    # Une valeur restée dans config.toml serait ignorée (le fichier gagne), mais on la vide.
    if in_config; then
      tmp=$(mktemp); sed -E 's/^([[:space:]]*token[[:space:]]*=[[:space:]]*)"[^"]+"/\1""/' "$cfg" > "$tmp"
      cat "$tmp" > "$cfg"; rm -f "$tmp"
    fi
    systemctl restart helix
    echo "Nouveau jeton en place. L'ancienne URL ICS ne fonctionne plus : lis la nouvelle avec « helix connect »."
    ;;
  *)
    echo "usage: $0 status|migrate|rotate"; exit 2 ;;
esac
