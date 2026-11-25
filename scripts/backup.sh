#!/usr/bin/env bash
# Local backup of the database and blobs.
#
#   ./scripts/backup.sh [destination]
#
# Default destination: <data_dir>/backups. That protects against a bad write,
# NOT against disk loss: copy the destination off-site (Borg, kDrive, a disk
# at work). The readiness check only reports the local backup.

set -euo pipefail

DATA="${HELIX_DATA_DIR:-$HOME/.local/share/helix}"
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

# Keep the last 7 database snapshots and 3 blob archives.
ls -1t "$DEST"/helix-*.db 2>/dev/null | tail -n +8 | xargs -r rm -f
ls -1t "$DEST"/blobs-*.tar.gz 2>/dev/null | tail -n +4 | xargs -r rm -f

echo "==> done: $DEST"
du -sh "$DEST" 2>/dev/null || true
