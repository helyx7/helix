#!/usr/bin/env bash
# Records the result of the last helix-backup run for the health check (#38).
# Runs as root through ExecStopPost=+ of helix-backup.service, so it writes
# whatever the outcome. Writes only in its own root-owned directory, never in
# the data directory. Installed outside the repo (/usr/local/lib/helix/).
set -euo pipefail

dir="${HELIX_BACKUP_STATE:-/var/lib/helix-backup}"
env_file="${HELIX_RESTIC_ENV:-/srv/helix/secrets/restic.env}"
offsite=false
[ -f "$env_file" ] && offsite=true

mkdir -p -m 711 "$dir"
tmp=$(mktemp "$dir/.status.XXXXXX")
printf '{"at":"%s","result":"%s","exit_status":"%s","offsite_configured":%s}\n' \
  "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "${SERVICE_RESULT:-unknown}" "${EXIT_STATUS:-}" "$offsite" > "$tmp"
chmod 644 "$tmp"
mv -f "$tmp" "$dir/status.json"
