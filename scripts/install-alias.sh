#!/usr/bin/env bash
# Install the `helvyx-run` shell alias (zsh/bash), idempotently.
#
#   ./scripts/install-alias.sh          # ~/.zshrc (or $ZDOTDIR/.zshrc)
#   ./scripts/install-alias.sh --bash   # ~/.bashrc
#
# The alias only launches the dev server; the `helvyx` command stays the CLI.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SHELL_RC="$HOME/.zshrc"
if [ "${1:-}" = "--bash" ]; then
  SHELL_RC="$HOME/.bashrc"
elif [ -n "${ZDOTDIR:-}" ]; then
  SHELL_RC="$ZDOTDIR/.zshrc"
fi

MARK_BEGIN="# >>> helvyx-run >>>"
MARK_END="# <<< helvyx-run <<<"

if grep -qF "$MARK_BEGIN" "$SHELL_RC" 2>/dev/null; then
  echo "alias helvyx-run déjà présent dans $SHELL_RC"
  exit 0
fi

{
  echo
  echo "$MARK_BEGIN"
  echo "# Ouvre le hub local : http://helvyx.localhost:8790 (Ctrl+C pour arrêter)"
  printf "alias helvyx-run='cd %q && npm run helvyx'\n" "$ROOT"
  echo "$MARK_END"
} >> "$SHELL_RC"

echo "alias helvyx-run ajouté à $SHELL_RC"
echo "active-le maintenant : source \"$SHELL_RC\""
echo "puis : helvyx-run"
