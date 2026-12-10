#!/usr/bin/env bash
# Off-site copy (#38), run as root by helix-offsite.service after a good local backup.
# restic reads RESTIC_REPOSITORY and RESTIC_PASSWORD (or RESTIC_PASSWORD_FILE) from
# /etc/helix/restic.env, loaded here after restic-env.sh checks its owner and mode.
# The helix user never gets these credentials, so a compromised hub cannot delete
# the off-site snapshots. Values are never printed.
#
#   ./scripts/offsite.sh      (the unit sets HELIX_DATA_DIR and HELIX_CONFIG)
set -euo pipefail

RESTIC_ENV="${HELIX_RESTIC_ENV:-/etc/helix/restic.env}"
DATA="${HELIX_DATA_DIR:-/srv/helix/data}"
CONF="${HELIX_CONFIG:-/srv/helix/config.toml}"
EXTRA="${HELIX_OFFSITE_EXTRA:-/srv/helix/davmail}"

. "$(dirname "$0")/restic-env.sh"
rc=0
restic_env_load "$RESTIC_ENV" || rc=$?
if [ "$rc" = 2 ]; then
  echo "!! copie hors site non configurée ($RESTIC_ENV absent) : rien n'est envoyé"
  exit 0
fi
[ "$rc" = 0 ] || exit 1
if [ -z "${RESTIC_REPOSITORY:-}" ] || { [ -z "${RESTIC_PASSWORD:-}" ] && [ -z "${RESTIC_PASSWORD_FILE:-}" ]; }; then
  echo "!! copie hors site non configurée ($RESTIC_ENV incomplet) : rien n'est envoyé"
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
