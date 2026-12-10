#!/usr/bin/env bash
# Local backup of the database and blobs.
#
#   ./scripts/backup.sh [destination]
#
# Default destination: <data_dir>/backups. That protects against a bad write,
# NOT against disk loss: scripts/offsite.sh copies it off-site, as root, with
# credentials this script never sees (#38). See docs/SERVER.md.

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

echo "==> done: $DEST"
du -sh "$DEST" 2>/dev/null || true
