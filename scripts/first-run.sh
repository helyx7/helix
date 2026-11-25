#!/usr/bin/env bash
# First run: create the account, optionally add a local folder, sync, report.
#
#   ./scripts/first-run.sh                 # compte « aidan », aucune source
#   ./scripts/first-run.sh aidan ~/vault   # compte + vault Obsidian
#
# The password is asked twice, hidden. Nothing is written to the shell history.

set -euo pipefail

BIN="${HELIX_BIN:-$HOME/.local/bin/helix}"
NAME="${1:-aidan}"
FOLDER="${2:-}"
CONF="${HELIX_CONFIG:-$HOME/.config/helix/config.toml}"

if [ ! -x "$BIN" ]; then
  echo "!! binaire introuvable : $BIN"
  echo "   lance d'abord ./scripts/install.sh"
  exit 1
fi

if "$BIN" user list 2>/dev/null | grep -q .; then
  echo "==> compte déjà présent, rien à créer"
else
  echo "==> création du compte « $NAME » (mot de passe invisible, 8 caractères min.)"
  "$BIN" user add "$NAME"
fi

if [ -n "$FOLDER" ]; then
  if [ ! -d "$FOLDER" ]; then
    echo "!! dossier introuvable : $FOLDER"
    exit 1
  fi
  if "$BIN" source list 2>/dev/null | grep -q "local"; then
    echo "==> une source locale existe déjà, ajout ignoré"
  else
    echo "==> ajout de la source locale : $FOLDER"
    "$BIN" source add-local "Dossier local" "$FOLDER" --category Notes
  fi
fi

echo "==> première synchronisation"
"$BIN" sync || true

echo
"$BIN" doctor || true

PORT=$(grep -E '^port *= *[0-9]+' "$CONF" 2>/dev/null | head -1 | tr -dc '0-9')
PORT=${PORT:-8787}
echo
echo "Interface : http://127.0.0.1:$PORT"
echo "Téléphone : helix connect"
