#!/usr/bin/env bash
# Shared loader for the restic credentials file (#38). Sourced by offsite.sh and
# backup-status.sh, never run on its own. The file lives in /etc/helix (root-owned),
# not under /srv/helix: the hub user owns /srv/helix and could replace the file.
#
#   restic_env_load FILE
#     returns 0: loaded into the environment (set -a)
#     returns 2: absent
#     returns 1: refused (symlink, not owned by root, or writable by group/other)
# Values are never printed.

restic_env_load() {
  local f=$1 st uid mode
  if [ -L "$f" ]; then
    echo "!! $f : lien symbolique refusé" >&2
    return 1
  fi
  if [ ! -e "$f" ]; then
    return 2
  fi
  st=$(stat -c '%u %g %a' -- "$f") || return 1
  read -r uid gid mode <<<"$st"
  if [ "$uid" != 0 ] || [ "$gid" != 0 ] || [ $(( 8#$mode & 077 )) -ne 0 ]; then
    echo "!! $f : doit appartenir à root:root et ne pas être lisible hors root (600)" >&2
    return 1
  fi
  set -a
  # shellcheck disable=SC1090
  . "$f"
  set +a
}

# restic_env_complete: 0 when the loaded environment can run restic (repository and
# password, or password file). Call after restic_env_load returned 0.
restic_env_complete() {
  [ -n "${RESTIC_REPOSITORY:-}" ] && { [ -n "${RESTIC_PASSWORD:-}" ] || [ -n "${RESTIC_PASSWORD_FILE:-}" ]; }
}
