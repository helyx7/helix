#!/usr/bin/env bash
# Off-site copy (#38), run as root by helix-offsite.service after a good local backup.
# restic reads RESTIC_REPOSITORY and RESTIC_PASSWORD (or RESTIC_PASSWORD_FILE) from
# the environment, which systemd loads from secrets/restic.env. The helix user never
# gets these credentials, so a compromised hub cannot delete the off-site snapshots.
# Values are never printed.
#
#   ./scripts/offsite.sh      (the unit sets HELIX_DATA_DIR and HELIX_CONFIG)
set -euo pipefail

DATA="${HELIX_DATA_DIR:-/srv/helix/data}"
CONF="${HELIX_CONFIG:-/srv/helix/config.toml}"
EXTRA="${HELIX_OFFSITE_EXTRA:-/srv/helix/davmail}"

if [ -z "${RESTIC_REPOSITORY:-}" ] || { [ -z "${RESTIC_PASSWORD:-}" ] && [ -z "${RESTIC_PASSWORD_FILE:-}" ]; }; then
  echo "!! copie hors site non configurée (secrets/restic.env absent ou incomplet) : rien n'est envoyé"
  exit 0
fi

echo "==> copie hors site (restic)"
paths=("$DATA/backups")
[ -f "$CONF" ] && paths+=("$CONF")
[ -e "$EXTRA" ] && paths+=("$EXTRA")
restic backup "${paths[@]}"
# Retention deletes snapshots. With an append-only target (recommended, see
# docs/SERVER.md) the writer cannot delete: set HELIX_OFFSITE_PRUNE=no in restic.env
# and prune from an admin machine with other credentials.
if [ "${HELIX_OFFSITE_PRUNE:-yes}" = yes ]; then
  restic forget --keep-daily 7 --keep-weekly 4 --prune
else
  echo "==> rétention non appliquée (HELIX_OFFSITE_PRUNE=no)"
fi
echo "==> done: hors site"
