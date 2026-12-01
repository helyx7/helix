#!/usr/bin/env bash
# Gère le jeton ntfy de Helix. À lancer DANS le conteneur CT 101 (root).
#   ./scripts/ntfy-token.sh set      # saisie masquée du jeton, redémarrage, test
#   ./scripts/ntfy-token.sh status   # indique si un jeton est présent (sans l'afficher)
#   ./scripts/ntfy-token.sh revoke   # supprime le jeton local
# Le jeton n'est jamais écrit dans config.toml ni dans Git.
set -euo pipefail

dir=/srv/helix/secrets
file="$dir/ntfy.env"
bin=/usr/local/bin/helix
cfg=/srv/helix/config.toml
data=/srv/helix/data

case "${1:-status}" in
  set)
    install -d -m 750 -o root -g helix "$dir"
    read -r -s -p "Jeton ntfy (commence par tk_) — saisie masquée : " tok; echo
    [[ "$tok" == tk_* ]] || { echo "Le jeton doit commencer par tk_"; exit 1; }
    umask 027
    printf 'HELIX_NTFY_TOKEN=%s\n' "$tok" > "$file"
    chown root:helix "$file"; chmod 640 "$file"
    export HELIX_NTFY_TOKEN="$tok"; unset tok
    systemctl restart helix
    sleep 2
    runuser -u helix -- env HELIX_CONFIG="$cfg" HELIX_DATA_DIR="$data" "$bin" notify test \
      || echo "Test échoué : voir 'helix notify history' et docs/NTFY.md"
    ;;
  status)
    if [ -s "$file" ]; then echo "jeton présent ($file)"; else echo "aucun jeton"; fi
    ;;
  revoke)
    rm -f "$file"
    systemctl restart helix
    echo "Jeton local supprimé. Révoque-le aussi sur ntfy.sh (compte → Access tokens)."
    ;;
  *)
    echo "usage: $0 set|status|revoke"; exit 2 ;;
esac
