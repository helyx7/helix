#!/usr/bin/env bash
# Install or reinstall Helix. Idempotent.
#
#   ./scripts/install.sh          # user install (desktop, no sudo)
#   ./scripts/install.sh system   # system install (Pi, needs sudo)
#
# What it does: build --release, install the binary, create config/data dirs,
# install and start a systemd unit, then print the readiness checklist.

set -euo pipefail

cd "$(dirname "$0")/.."
MODE="${1:-user}"

# Binaire déjà compilé (self-update.sh, sans droits) ou compilation ici.
if [ -n "${HELIX_PREBUILT_BIN:-}" ]; then
  built="$HELIX_PREBUILT_BIN"
else
  echo "==> build (release)"
  cargo build --release -p helix-cli
  built=target/release/helix
fi

if [ "$MODE" = "system" ]; then
  BIN=/usr/local/bin/helix
  DATA=/srv/helix
  CONF=/srv/helix/config.toml
  echo "==> install $BIN (sudo)"
  sudo install -Dm755 "$built" "$BIN"
  if ! id helix >/dev/null 2>&1; then
    sudo useradd --system --home "$DATA" --shell /usr/sbin/nologin helix
  fi
  # Compte de compilation de la mise à jour automatique : aucun droit, son dossier
  # porte la toolchain, le cache cargo et le dossier de build (voir docs/SERVER.md).
  if ! id helix-build >/dev/null 2>&1; then
    sudo useradd --system --home /var/lib/helix-build --shell /usr/sbin/nologin helix-build
  fi
  sudo install -d -o helix-build -g helix-build -m 755 /var/lib/helix-build
  # /srv/helix belongs to root: the hub may write data/ and config.toml, not replace
  # the directory's contents (secrets, restic). Safe on an existing install: the
  # owner and mode of the parent are fixed, its contents are left alone.
  sudo install -d -o root -g root -m 755 "$DATA"
  sudo install -d -o helix -g helix -m 750 "$DATA/data"
  # The hub writes config.toml on first run; create it helix-owned so that works.
  [ -e "$CONF" ] || sudo install -m600 -o helix -g helix /dev/null "$CONF"
  # Secrets (#33): config.toml 640 helix, data/ 750, secrets/ root:helix 750 with root:helix 640 files.
  # The hub reads them, it never writes there. Values are never printed.
  sudo install -d -o root -g helix -m 750 "$DATA/secrets"
  sudo chown helix:helix "$CONF" && sudo chmod 640 "$CONF"
  sudo chmod 750 "$DATA/data"
  for f in ntfy.env calendar.env; do
    [ -e "$DATA/secrets/$f" ] && sudo chown root:helix "$DATA/secrets/$f" && sudo chmod 640 "$DATA/secrets/$f"
  done
  # Fail loudly if the hub user cannot read what it needs: a silent failure here
  # would only show up as a broken calendar feed or missing notifications later.
  sudo runuser -u helix -- test -r "$CONF" || { echo "!! helix ne peut pas lire $CONF (droits à corriger)" >&2; exit 1; }
  for f in ntfy.env calendar.env; do
    [ -e "$DATA/secrets/$f" ] || continue
    sudo runuser -u helix -- test -r "$DATA/secrets/$f" || { echo "!! helix ne peut pas lire $DATA/secrets/$f (droits à corriger)" >&2; exit 1; }
  done
  sudo -u helix env HELIX_CONFIG="$CONF" HELIX_DATA_DIR="$DATA/data" "$BIN" doctor >/dev/null || true
  sudo install -m644 deploy/helix.service /etc/systemd/system/helix.service
  sudo install -Dm755 scripts/calendar-token.sh /usr/local/lib/helix/calendar-token.sh
  sudo install -Dm755 scripts/backup.sh /usr/local/lib/helix/backup.sh
  sudo install -Dm755 scripts/self-update.sh /usr/local/lib/helix/self-update.sh
  sudo install -Dm755 scripts/backup-status.sh /usr/local/lib/helix/backup-status.sh
  sudo install -Dm755 scripts/offsite.sh /usr/local/lib/helix/offsite.sh
  sudo install -Dm644 scripts/restic-env.sh /usr/local/lib/helix/restic-env.sh
  sudo install -d -o root -g root -m 755 /etc/helix
  sudo install -d -o root -g root -m 711 /var/lib/helix-backup
  # Root-owned state of the automatic update; the hub only reads status.json in it.
  sudo install -d -o root -g root -m 711 /var/lib/helix-update
  sudo install -m644 deploy/helix-backup.service deploy/helix-offsite.service deploy/helix-backup.timer \
    deploy/helix-update.service deploy/helix-update.timer deploy/helix-alert@.service \
    /etc/systemd/system/
  # Drop-in for the off-site unit (#38): ProtectSystem=strict makes the USB key
  # (mp0 bind) read-only in the unit namespace; restic needs to write there.
  if [ -d deploy/helix-offsite.service.d ]; then
    sudo install -d -m 755 /etc/systemd/system/helix-offsite.service.d
    sudo install -m644 deploy/helix-offsite.service.d/*.conf /etc/systemd/system/helix-offsite.service.d/
  fi
  sudo systemctl daemon-reload
  sudo systemctl enable --now helix-backup.timer helix-update.timer
  # enable --now does not restart a running service: after an update the old
  # binary would keep running. restart starts it, or replaces the old process.
  sudo systemctl enable helix
  sudo systemctl restart helix
  echo "==> installed as a system service (helix.service)"
  HELIX_CONFIG="$CONF" HELIX_DATA_DIR="$DATA/data" "$BIN" doctor || true
  exit 0
fi

BIN="$HOME/.local/bin/helix"
DATA="$HOME/.local/share/helix"
CONF="$HOME/.config/helix/config.toml"

echo "==> install $BIN"
install -Dm755 "$built" "$BIN"
mkdir -p "$HOME/.config/helix" "$DATA"

# First run writes config.toml (and its calendar token) and creates the database.
HELIX_CONFIG="$CONF" HELIX_DATA_DIR="$DATA" "$BIN" doctor >/dev/null 2>&1 || true

# Stop a previous instance so the port preflight does not see ourselves.
systemctl --user stop helix 2>/dev/null || true

PORT=$(grep -E '^port *= *[0-9]+' "$CONF" 2>/dev/null | head -1 | tr -dc '0-9')
PORT=${PORT:-8787}
if command -v ss >/dev/null 2>&1 && ss -ltn 2>/dev/null | grep -qE "[:.]$PORT "; then
  echo "!! le port $PORT est déjà utilisé par un autre programme"
  echo "   choix d'un autre port :"
  echo "     sed -i 's/^port = .*/port = 8788/' \"$CONF\""
  echo "     sed -i 's|^base_url = .*|base_url = \"http://127.0.0.1:8788\"|' \"$CONF\""
  echo "   puis relancer ./scripts/install.sh"
  ss -ltnp 2>/dev/null | grep -E "[:.]$PORT " | head -3
  exit 1
fi

echo "==> install user service"
mkdir -p "$HOME/.config/systemd/user"
# Escape sed replacement specials (& | \) in $HOME.
esc=$(printf '%s' "$HOME" | sed 's/[&|\\]/\\&/g')
sed "s|@HOME@|$esc|g" deploy/helix-user.service > "$HOME/.config/systemd/user/helix.service"
systemctl --user daemon-reload
# enable + restart (not enable --now), so a running old binary is replaced.
systemctl --user enable helix
systemctl --user restart helix

sleep 1
if systemctl --user is-active --quiet helix; then
  echo "==> helix is running on http://127.0.0.1:$PORT"
else
  echo "!! service did not start, check: systemctl --user status helix"
fi

HELIX_CONFIG="$CONF" HELIX_DATA_DIR="$DATA" "$BIN" doctor || true

cat <<'EOF'

Next steps
  1. create the account:   ./scripts/first-run.sh [nom] [dossier]
     ou seulement :        ~/.local/bin/helix user add <nom>
  2. add a source:         ~/.local/bin/helix source kinds
  3. connect a phone:      ~/.local/bin/helix connect
  4. update later:         ./scripts/update.sh
EOF
