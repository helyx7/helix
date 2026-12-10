#!/usr/bin/env bash
# Runs backup.sh and backup-status.sh in a sandbox: fake sqlite3 and restic on PATH,
# no real repository, no real secrets. Checks the off-site copy (#38).
set -euo pipefail
src=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
mkdir -p "$t/stub" "$t/data" "$t/extra/davmail" "$t/state"
echo 'model = 1' > "$t/config.toml"
printf 'db' > "$t/data/helix.db"
cat > "$t/stub/sqlite3" <<'STUB'
#!/bin/sh
f=$(printf '%s' "$2" | cut -d"'" -f2)
printf db > "$f"
STUB
cat > "$t/stub/restic" <<'STUB'
#!/bin/sh
echo "restic $*" >> "$LOG"
[ ! -e "$FAILMARK" ] || { echo "restic: erreur simulée" >&2; exit 1; }
exit 0
STUB
chmod +x "$t/stub/"*
secret='s3cret-test-value'; repo='/fake/repo-test'
printf 'RESTIC_REPOSITORY=%s\nRESTIC_PASSWORD=%s\n' "$repo" "$secret" > "$t/restic.env"
chmod 600 "$t/restic.env"

# Runs backup.sh with an empty environment (no ambient RESTIC_* variables).
backup() {
  env -i PATH="$t/stub:/usr/bin:/bin" HOME="$t" LOG="$t/restic.log" FAILMARK="$t/fail" \
    HELIX_DATA_DIR="$t/data" HELIX_CONFIG="$t/config.toml" HELIX_OFFSITE_EXTRA="$t/extra/davmail" \
    HELIX_RESTIC_ENV="$1" bash "$src/backup.sh" >"$t/out" 2>&1
}
ok() { echo "ok  $1"; }
fail() { echo "FAIL $1"; cat "$t/out"; exit 1; }
nothing_secret() { ! grep -q "$secret\|$repo" "$t/out" && ! grep -q "$secret" "$t/state/status.json" 2>/dev/null; }

# 1. No restic.env: notice, exit 0, local copy still made, restic not called.
rm -f "$t/restic.log"
backup "$t/absent.env" || fail "absent env: should exit 0"
grep -q "copie hors site non configurée" "$t/out" || fail "absent env: notice missing"
[ ! -e "$t/restic.log" ] || fail "absent env: restic must not run"
ls "$t/data/backups"/helix-*.db >/dev/null || fail "absent env: local copy missing"
nothing_secret || fail "absent env: secret printed"
ok "no restic.env: notice, exit 0, local copy kept"

# 2. restic.env present: backup of the right paths, then forget with the retention.
rm -f "$t/restic.log"
backup "$t/restic.env" || fail "env present: should exit 0"
[ "$(sed -n 1p "$t/restic.log")" = "restic backup $t/data/backups $t/config.toml $t/extra/davmail" ] \
  || fail "env present: wrong backup paths: $(cat "$t/restic.log")"
[ "$(sed -n 2p "$t/restic.log")" = "restic forget --keep-daily 7 --keep-weekly 4 --prune" ] \
  || fail "env present: wrong forget line"
nothing_secret || fail "env present: secret or repository printed"
ok "restic.env: backup of dir + config + davmail, then forget 7d/4w with prune"

# 3. Optional davmail folder absent: not in the backup paths.
rm -f "$t/restic.log"; rmdir "$t/extra/davmail"
backup "$t/restic.env" || fail "no davmail: should exit 0"
grep -q "^restic backup $t/data/backups $t/config.toml$" "$t/restic.log" || fail "no davmail: path list wrong"
mkdir "$t/extra/davmail"; ok "davmail folder included only when present"

# 4. restic fails: non-zero exit, no "done" line, so the unit fails and the alert fires.
touch "$t/fail"
if backup "$t/restic.env"; then fail "restic failure: should exit non-zero"; fi
grep -q "==> done" "$t/out" && fail "restic failure: must not report done"
rm -f "$t/fail"; ok "restic failure: non-zero exit"

# 5. Status file: written in its own dir, root-style mode, no secret, no leftover temp file.
HELIX_BACKUP_STATE="$t/state" HELIX_RESTIC_ENV="$t/restic.env" SERVICE_RESULT=success EXIT_STATUS=0 \
  bash "$src/backup-status.sh"
grep -q '"result":"success"' "$t/state/status.json" || fail "status: result missing"
grep -q '"offsite_configured":true' "$t/state/status.json" || fail "status: offsite flag missing"
[ "$(stat -c %a "$t/state/status.json")" = 644 ] || fail "status: mode must be 644"
[ -z "$(ls -A "$t/state" | grep '^\.status' || true)" ] || fail "status: temp file left behind"
HELIX_BACKUP_STATE="$t/state" HELIX_RESTIC_ENV="$t/absent.env" SERVICE_RESULT=exit-code EXIT_STATUS=1 \
  bash "$src/backup-status.sh"
grep -q '"offsite_configured":false' "$t/state/status.json" || fail "status: absent env must say offsite false"
grep -q '"result":"exit-code"' "$t/state/status.json" || fail "status: failure not recorded"
nothing_secret || fail "status: secret written"
ok "status file: result recorded, offsite flag, no secret, no temp file"
echo "all backup checks passed"
