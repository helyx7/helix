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
# Tokens (ntfy.env, calendar.env). Only root's off-site copy takes them: they are
# encrypted by restic, and the local backup (backup.sh) never includes them.
SECRETS="${HELIX_SECRETS_DIR:-/srv/helix/secrets}"
# The knowledge vault (course notes copied from the PC) and uploaded documents
# live under /srv/helix too. The local backup does not take them; the off-site
# copy is the only encrypted copy, so it must.
VAULT="${HELIX_OFFSITE_VAULT:-/srv/helix/vault}"
DOCUMENTS="${HELIX_OFFSITE_DOCUMENTS:-/srv/helix/data/documents}"

. "$(dirname "$0")/restic-env.sh"
rc=0
restic_env_load "$RESTIC_ENV" || rc=$?
if [ "$rc" = 2 ]; then
  echo "!! copie hors site non configurée ($RESTIC_ENV absent) : rien n'est envoyé"
  exit 0
fi
[ "$rc" = 0 ] || exit 1
if ! restic_env_complete; then
  echo "!! $RESTIC_ENV incomplet (RESTIC_REPOSITORY ou mot de passe manquant) : rien n'est envoyé" >&2
  exit 1
fi

# Refuse to write the "off-site" copy onto this CT's own disk: if the target is the USB
# key, it must be mounted (otherwise /mnt/usb is an empty directory on the CT).
case "$RESTIC_REPOSITORY" in
  /mnt/usb|/mnt/usb/*)
    if ! mountpoint -q /mnt/usb; then
      echo "!! clé USB non montée sur /mnt/usb : copie hors site annulée" >&2
      exit 1
    fi
    ;;
esac

echo "==> copie hors site (restic)"
# Each path must resolve to itself: a symlink anywhere in it would make root back up
# other files. Only the resolved path (the same string) goes to restic.
resolve() {
  local r
  r=$(realpath -e -- "$1") && [ "$r" = "$1" ] && printf '%s\n' "$r"
}
add_path() {
  local r
  r=$(resolve "$1") || { echo "!! $1 : chemin non canonique ou lien symbolique (rien n'est envoyé)" >&2; exit 1; }
  paths+=("$r")
}
paths=()
add_path "$DATA/backups"
if [ -e "$CONF" ] || [ -L "$CONF" ]; then add_path "$CONF"; fi
if [ -e "$EXTRA" ] || [ -L "$EXTRA" ]; then add_path "$EXTRA"; fi
if [ -e "$SECRETS" ] || [ -L "$SECRETS" ]; then add_path "$SECRETS"; fi
if [ -e "$VAULT" ] || [ -L "$VAULT" ]; then add_path "$VAULT"; fi
if [ -e "$DOCUMENTS" ] || [ -L "$DOCUMENTS" ]; then add_path "$DOCUMENTS"; fi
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
