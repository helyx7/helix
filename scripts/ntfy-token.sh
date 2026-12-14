#!/usr/bin/env bash
# Gère le jeton ntfy de Helix. À lancer DANS le conteneur CT `<CT>` (root).
#   ./scripts/ntfy-token.sh set      # saisie masquée du jeton, redémarrage, test
#   ./scripts/ntfy-token.sh migrate  # sort le jeton de config.toml vers secrets/ntfy.env
#   ./scripts/ntfy-token.sh status   # indique si un jeton est présent (sans l'afficher)
#   ./scripts/ntfy-token.sh revoke   # supprime le jeton local
# Le jeton n'est jamais écrit dans config.toml ni dans Git.
set -euo pipefail

dir=/srv/helix/secrets
file="$dir/ntfy.env"
bin=/usr/local/bin/helix
cfg=/srv/helix/config.toml
data=/srv/helix/data

# Fichier temporaire en cours : supprimé à la sortie, même après une erreur.
TMP_FILE=""
cleanup_tmp() { if [ -n "$TMP_FILE" ]; then rm -f -- "$TMP_FILE"; fi; }
trap cleanup_tmp EXIT

# Écriture atomique : fichier temporaire dans le même dossier, puis renommage.
write_token() { # $1 = valeur ; écrit root:helix 640
  install -d -m 750 -o root -g helix "$dir"
  TMP_FILE=$(mktemp "$dir/.ntfy.env.XXXXXX")
  printf 'HELIX_NTFY_TOKEN=%s\n' "$1" > "$TMP_FILE"
  chown root:helix "$TMP_FILE"; chmod 640 "$TMP_FILE"
  mv -f "$TMP_FILE" "$file"; TMP_FILE=""
}

# Vide la valeur du jeton dans config.toml, en gardant propriétaire et droits.
blank_config_token() {
  TMP_FILE=$(mktemp /srv/helix/.config.toml.XXXXXX)
  sed -E 's/^([[:space:]]*ntfy_token[[:space:]]*=[[:space:]]*)"[^"]+"/\1""/' "$cfg" > "$TMP_FILE"
  chown --reference="$cfg" "$TMP_FILE"; chmod --reference="$cfg" "$TMP_FILE"
  mv -f "$TMP_FILE" "$cfg"; TMP_FILE=""
}

case "${1:-status}" in
  set)
    read -r -s -p "Jeton ntfy (commence par tk_) — saisie masquée : " tok; echo
    [[ "$tok" == tk_* ]] || { echo "Le jeton doit commencer par tk_"; exit 1; }
    write_token "$tok"
    export HELIX_NTFY_TOKEN="$tok"; unset tok
    systemctl restart helix
    sleep 2
    runuser -u helix -- env HELIX_CONFIG="$cfg" HELIX_DATA_DIR="$data" "$bin" notify test \
      || echo "Test échoué : voir 'helix notify history' et docs/NTFY.md"
    ;;
  migrate)
    tok=$(sed -nE 's/^[[:space:]]*ntfy_token[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$cfg" | head -n1)
    [ -n "$tok" ] || { echo "Aucun jeton ntfy dans $cfg : rien à migrer."; exit 0; }
    [[ "$tok" == tk_* ]] || { echo "Le jeton dans $cfg ne commence pas par tk_ : rien touché, à vérifier à la main."; exit 1; }
    write_token "$tok"; unset tok
    blank_config_token
    systemctl restart helix
    echo "Jeton déplacé vers $file, config.toml nettoyé, helix redémarré."
    ;;
  status)
    if [ -s "$file" ]; then echo "jeton présent ($file)"; else echo "aucun jeton"; fi
    if [ -n "$(sed -nE 's/^[[:space:]]*ntfy_token[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$cfg")" ]; then
      echo "ATTENTION : un jeton est encore dans $cfg (lance : $0 migrate)"
    fi
    ;;
  revoke)
    rm -f "$file"
    systemctl restart helix
    echo "Jeton local supprimé. Révoque-le aussi sur ntfy.sh (compte → Access tokens)."
    ;;
  *)
    echo "usage: $0 set|migrate|status|revoke"; exit 2 ;;
esac
