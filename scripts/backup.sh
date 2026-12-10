#!/usr/bin/env bash
# Local backup of the database and blobs.
#
#   ./scripts/backup.sh [destination]
#
# Default destination: <data_dir>/backups. That protects against a bad write,
# NOT against disk loss: the off-site copy (restic, #38) runs after it when
# /srv/helix/secrets/restic.env is set up. See docs/SERVER.md.

set -euo pipefail

DATA="${HELIX_DATA_DIR:-$HOME/.local/share/helix}"
CONF="${HELIX_CONFIG:-$HOME/.config/helix/config.toml}"
DEST="${1:-$DATA/backups}"
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"

mkdir -p "$DEST"

if [ ! -f "$DATA/helix.db" ]; then
  echo "!! no database at $DATA/helix.db"
  exit 1
fi

echo "==> sqlite backup"
sqlite3 "$DATA/helix.db" ".backup '$DEST/helix-$STAMP.db'"

if [ -d "$DATA/blobs" ]; then
  echo "==> blobs archive"
  tar -C "$DATA" -czf "$DEST/blobs-$STAMP.tar.gz" blobs
fi

# config.toml holds source URLs and tokens: needed for a full restore.
if [ -f "$CONF" ]; then
  echo "==> config"
  install -m600 "$CONF" "$DEST/config-$STAMP.toml"
fi

# Keep the last 7 database snapshots and 3 blob archives.
ls -1t "$DEST"/helix-*.db 2>/dev/null | tail -n +8 | xargs -r rm -f || true
ls -1t "$DEST"/blobs-*.tar.gz 2>/dev/null | tail -n +4 | xargs -r rm -f || true
ls -1t "$DEST"/config-*.toml 2>/dev/null | tail -n +8 | xargs -r rm -f || true

# Off-site copy (#38), encrypted by restic. Its settings (RESTIC_REPOSITORY and
# RESTIC_PASSWORD or RESTIC_PASSWORD_FILE) come from secrets/restic.env: the systemd
# unit loads it, or this script loads it when it can read it. Values are never printed.
RESTIC_ENV="${HELIX_RESTIC_ENV:-/srv/helix/secrets/restic.env}"
if [ -z "${RESTIC_REPOSITORY:-}" ] && [ -r "$RESTIC_ENV" ]; then
  set -a
  . "$RESTIC_ENV"
  set +a
fi
if [ -z "${RESTIC_REPOSITORY:-}" ] || { [ -z "${RESTIC_PASSWORD:-}" ] && [ -z "${RESTIC_PASSWORD_FILE:-}" ]; }; then
  echo "!! copie hors site non configurée ($RESTIC_ENV absent ou incomplet) : seule la copie locale est faite"
  exit 0
fi

echo "==> copie hors site (restic)"
paths=("$DEST")
[ -f "$CONF" ] && paths+=("$CONF")
EXTRA="${HELIX_OFFSITE_EXTRA:-/srv/helix/davmail}"
[ -e "$EXTRA" ] && paths+=("$EXTRA")
restic backup "${paths[@]}"
restic forget --keep-daily 7 --keep-weekly 4 --prune

echo "==> done: $DEST"
du -sh "$DEST" 2>/dev/null || true
