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
  # Reinstall the unit too, so changes in deploy/helix.service apply.
  sudo install -m644 deploy/helix.service /etc/systemd/system/helix.service
  sudo install -Dm755 scripts/calendar-token.sh /usr/local/lib/helix/calendar-token.sh
  # Secrets (#33): same permissions as install.sh, values never printed.
  if [ -d /srv/helix ]; then
    sudo install -d -o root -g helix -m 750 /srv/helix/secrets
    [ -e /srv/helix/config.toml ] && sudo chown helix:helix /srv/helix/config.toml && sudo chmod 640 /srv/helix/config.toml
    [ -d /srv/helix/data ] && sudo chmod 750 /srv/helix/data
    for f in ntfy.env calendar.env; do
      [ -e "/srv/helix/secrets/$f" ] && sudo chown root:helix "/srv/helix/secrets/$f" && sudo chmod 640 "/srv/helix/secrets/$f"
    done
    # Fail loudly if the hub user cannot read its config or secrets (values never printed).
    sudo runuser -u helix -- test -r /srv/helix/config.toml || { echo "!! helix ne peut pas lire /srv/helix/config.toml (droits à corriger)" >&2; exit 1; }
    for f in ntfy.env calendar.env; do
      [ -e "/srv/helix/secrets/$f" ] || continue
      sudo runuser -u helix -- test -r "/srv/helix/secrets/$f" || { echo "!! helix ne peut pas lire /srv/helix/secrets/$f (droits à corriger)" >&2; exit 1; }
    done
  fi
  sudo systemctl daemon-reload
  sudo systemctl restart helix
  echo "==> done"
  sudo systemctl --no-pager --lines=5 status helix || true
else
  echo "==> user install"
  install -Dm755 target/release/helix "$HOME/.local/bin/helix"
  # Reinstall the unit too (same @HOME@ substitution as install.sh).
  mkdir -p "$HOME/.config/systemd/user"
  # Escape sed replacement specials (& | \) in $HOME.
  esc=$(printf '%s' "$HOME" | sed 's/[&|\\]/\\&/g')
  sed "s|@HOME@|$esc|g" deploy/helix-user.service > "$HOME/.config/systemd/user/helix.service"
  if ! systemctl --user daemon-reload; then
    echo "!! systemctl --user daemon-reload failed: the new unit file may not be active"
  fi
  systemctl --user restart helix 2>/dev/null || true
  echo "==> done"
  systemctl --user --no-pager --lines=5 status helix 2>/dev/null || true
fi

echo
~/.local/bin/helix doctor | tail -20 || true
