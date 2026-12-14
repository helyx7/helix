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
cargo build --release -p helvyx-cli

if [ -f /etc/systemd/system/helvyx.service ] && systemctl list-unit-files helvyx.service >/dev/null 2>&1; then
  echo "==> system install"
  sudo install -Dm755 target/release/helvyx /usr/local/bin/helvyx
  # Reinstall the unit too, so changes in deploy/helvyx.service apply.
  sudo install -m644 deploy/helvyx.service /etc/systemd/system/helvyx.service
  sudo install -Dm755 scripts/calendar-token.sh /usr/local/lib/helvyx/calendar-token.sh
  # Secrets (#33): same permissions as install.sh, values never printed.
  if [ -d /srv/helvyx ]; then
    sudo install -d -o root -g helvyx -m 750 /srv/helvyx/secrets
    [ -e /srv/helvyx/config.toml ] && sudo chown helvyx:helvyx /srv/helvyx/config.toml && sudo chmod 640 /srv/helvyx/config.toml
    [ -d /srv/helvyx/data ] && sudo chmod 750 /srv/helvyx/data
    for f in ntfy.env calendar.env; do
      [ -e "/srv/helvyx/secrets/$f" ] && sudo chown root:helvyx "/srv/helvyx/secrets/$f" && sudo chmod 640 "/srv/helvyx/secrets/$f"
    done
    # Fail loudly if the hub user cannot read its config or secrets (values never printed).
    sudo runuser -u helvyx -- test -r /srv/helvyx/config.toml || { echo "!! helvyx ne peut pas lire /srv/helvyx/config.toml (droits à corriger)" >&2; exit 1; }
    for f in ntfy.env calendar.env; do
      [ -e "/srv/helvyx/secrets/$f" ] || continue
      sudo runuser -u helvyx -- test -r "/srv/helvyx/secrets/$f" || { echo "!! helvyx ne peut pas lire /srv/helvyx/secrets/$f (droits à corriger)" >&2; exit 1; }
    done
  fi
  sudo systemctl daemon-reload
  sudo systemctl restart helvyx
  echo "==> done"
  sudo systemctl --no-pager --lines=5 status helvyx || true
else
  echo "==> user install"
  install -Dm755 target/release/helvyx "$HOME/.local/bin/helvyx"
  # Reinstall the unit too (same @HOME@ substitution as install.sh).
  mkdir -p "$HOME/.config/systemd/user"
  # Escape sed replacement specials (& | \) in $HOME.
  esc=$(printf '%s' "$HOME" | sed 's/[&|\\]/\\&/g')
  sed "s|@HOME@|$esc|g" deploy/helvyx-user.service > "$HOME/.config/systemd/user/helvyx.service"
  if ! systemctl --user daemon-reload; then
    echo "!! systemctl --user daemon-reload failed: the new unit file may not be active"
  fi
  systemctl --user restart helvyx 2>/dev/null || true
  echo "==> done"
  systemctl --user --no-pager --lines=5 status helvyx 2>/dev/null || true
fi

echo
~/.local/bin/helvyx doctor | tail -20 || true
