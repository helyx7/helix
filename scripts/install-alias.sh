#!/usr/bin/env bash
# Install the `helix-run` shell alias (zsh/bash), idempotently.
#
#   ./scripts/install-alias.sh          # ~/.zshrc (or $ZDOTDIR/.zshrc)
#   ./scripts/install-alias.sh --bash   # ~/.bashrc
#
# The alias only launches the dev server; the `helix` command stays the CLI.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SHELL_RC="$HOME/.zshrc"
if [ "${1:-}" = "--bash" ]; then
  SHELL_RC="$HOME/.bashrc"
elif [ -n "${ZDOTDIR:-}" ]; then
  SHELL_RC="$ZDOTDIR/.zshrc"
fi

MARK_BEGIN="# >>> helix-run >>>"
MARK_END="# <<< helix-run <<<"

if grep -qF "$MARK_BEGIN" "$SHELL_RC" 2>/dev/null; then
  echo "alias helix-run déjà présent dans $SHELL_RC"
  exit 0
fi

{
  echo
  echo "$MARK_BEGIN"
  echo "# Ouvre le hub local : http://helix.localhost:8790 (Ctrl+C pour arrêter)"
  printf "alias helix-run='cd %q && npm run helix'\n" "$ROOT"
  echo "$MARK_END"
} >> "$SHELL_RC"

echo "alias helix-run ajouté à $SHELL_RC"
echo "active-le maintenant : source \"$SHELL_RC\""
echo "puis : helix-run"
