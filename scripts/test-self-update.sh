#!/usr/bin/env bash
# Runs self-update.sh in a sandbox: stubbed systemctl/cargo/curl/sqlite3, real git.
set -euo pipefail
src=$(cd "$(dirname "$0")" && pwd)/self-update.sh
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
mkdir -p "$t/stub" "$t/data" "$t/sys"
for c in systemctl cargo; do printf '#!/bin/sh\nexit 0\n' > "$t/stub/$c"; done
printf '#!/bin/sh\n[ ! -e "%s/unhealthy" ]\n' "$t" > "$t/stub/curl"
printf '#!/bin/sh\nexit 0\n' > "$t/stub/sleep"
printf '#!/bin/sh\ncp "$1" "$(echo "$2" | cut -d"\x27" -f2)"\n' > "$t/stub/sqlite3"
chmod +x "$t/stub/"*
g() { git -C "$1" -c user.name=t -c user.email=t@t "${@:2}"; }
git init -q -b main "$t/origin"; mkdir "$t/origin/scripts"
printf '#!/bin/sh\necho new > %s/bin\necho newunit > %s/sys/helix.service\necho migrated > %s/data/helix.db\n' "$t" "$t" "$t" > "$t/origin/scripts/install.sh"
chmod +x "$t/origin/scripts/install.sh"; g "$t/origin" add -A; g "$t/origin" commit -qm a
git clone -q "$t/origin" "$t/repo"; git -C "$t/repo" checkout -q -b ops
echo old > "$t/bin"; echo oldunit > "$t/sys/helix.service"; echo olddb > "$t/data/helix.db"
sed -e "s|^repo=.*|repo=$t/repo|; s|^bin=.*|bin=$t/bin|; s|^db=.*|db=$t/data/helix.db|; s|^state=.*|state=$t/state|; s|^unit=.*|unit=$t/sys/helix.service|" \
    -e 's|^export PATH=.*|:|; s|install -o helix -g helix |install |' "$src" > "$t/run.sh"
run() { PATH="$t/stub:$PATH" bash "$t/run.sh" >"$t/log" 2>&1; }
check() { [ "$(cat "$2")" = "$3" ] || { echo "FAIL $1: $(cat "$2")"; cat "$t/log"; exit 1; }; echo "ok  $1"; }

run; check "success installs" "$t/bin" new; check "on main" <(git -C "$t/repo" branch --show-current) main
echo marker > "$t/bin"; run; check "same commit: nothing" "$t/bin" marker

g "$t/origin" commit -qm b --allow-empty; touch "$t/unhealthy"
echo old > "$t/bin"; echo oldunit > "$t/sys/helix.service"; echo olddb > "$t/data/helix.db"
run && { echo "FAIL: should exit non-zero"; exit 1; }
check "rollback binary" "$t/bin" old; check "rollback unit" "$t/sys/helix.service" oldunit
check "rollback db" "$t/data/helix.db" olddb; check "failed db kept" "$t/state/helix.failed.db" migrated
echo marker > "$t/bin"; run; check "bad commit not retried" "$t/bin" marker
