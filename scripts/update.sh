#!/usr/bin/env bash
# Pull, rebuild, reinstall and restart. Keeps data untouched.
#
#   ./scripts/update.sh
#
# Refuses to run with local changes (commit or stash them first).

set -euo pipefail

cd "$(dirname "$0")/.."

if [ -n "$(git status --porcelain)" ]; then
  echo "!! working tree is dirty — commit or stash before updating"
  git status --short
  exit 1
fi

echo "==> git pull"
git pull --ff-only

echo "==> build"
cargo build --release -p helix-cli

if [ -f /etc/systemd/system/helix.service ] && systemctl list-unit-files helix.service >/dev/null 2>&1; then
  echo "==> system install"
  sudo install -Dm755 target/release/helix /usr/local/bin/helix
  sudo systemctl restart helix
  echo "==> done"
  sudo systemctl --no-pager --lines=5 status helix || true
else
  echo "==> user install"
  install -Dm755 target/release/helix "$HOME/.local/bin/helix"
  systemctl --user restart helix 2>/dev/null || true
  echo "==> done"
  systemctl --user --no-pager --lines=5 status helix 2>/dev/null || true
fi

echo
~/.local/bin/helix doctor | tail -20 || true
