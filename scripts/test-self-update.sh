#!/usr/bin/env bash
# Runs self-update.sh in a sandbox: stubbed systemctl/cargo/curl/sqlite3, real git and ssh-keygen.
set -euo pipefail
src=$(cd "$(dirname "$0")" && pwd)/self-update.sh
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
mkdir -p "$t/stub" "$t/data" "$t/sys"
printf '#!/bin/sh\nexit 0\n' > "$t/stub/systemctl"
# runuser: checks the exact account switch the script builds, records it, then runs the command.
printf '#!/bin/sh\necho "$*" >> "%s/argv"\n[ "$1" = -u ] && [ "$2" = helix-build ] && [ "$3" = -- ] || exit 9\nshift 3\nexec "$@"\n' "$t" > "$t/stub/runuser"
# cargo: writes the "binary" into the target dir it was given and records where it ran.
printf '#!/bin/sh\npwd > "$HOME/cwd"; mkdir -p "$CARGO_TARGET_DIR/release"\n[ -e "$HOME/evil" ] && { ln -sfn "$HOME/victim" "$CARGO_TARGET_DIR/release/helix"; exit 0; }\necho built > "$CARGO_TARGET_DIR/release/helix" && chmod +x "$CARGO_TARGET_DIR/release/helix"\n' > "$t/stub/cargo"
printf '#!/bin/sh\n[ ! -e "%s/unhealthy" ]\n' "$t" > "$t/stub/curl"
printf '#!/bin/sh\nexit 0\n' > "$t/stub/sleep"
printf '#!/bin/sh\ncp "$1" "$(echo "$2" | cut -d"\x27" -f2)"\n' > "$t/stub/sqlite3"
chmod +x "$t/stub/"*
ssh-keygen -q -t ed25519 -N '' -C t -f "$t/key"
ssh-keygen -q -t ed25519 -N '' -C t -f "$t/evil"
g() { git -C "$1" -c user.name=t -c user.email=t@t "${@:2}"; }
tag() { g "$t/origin" -c gpg.format=ssh -c user.signingkey="$t/$1" tag -s "$2" -m "$2"; }
untag() { git -C "$t/origin" tag -d "$1" >/dev/null; git -C "$t/repo" tag -d "$1" >/dev/null; }
git init -q -b main "$t/origin"; mkdir "$t/origin/scripts"
printf '#!/bin/sh\n[ -f "$HELIX_PREBUILT_BIN" ] || exit 3\ncat "$HELIX_PREBUILT_BIN" > %s/bin\necho newunit > %s/sys/helix.service\necho migrated > %s/data/helix.db\n' "$t" "$t" "$t" > "$t/origin/scripts/install.sh"
chmod +x "$t/origin/scripts/install.sh"; g "$t/origin" add -A; g "$t/origin" commit -qm a
git clone -q "$t/origin" "$t/repo"
echo old > "$t/bin"; echo oldunit > "$t/sys/helix.service"; echo olddb > "$t/data/helix.db"
sed -e "s|^repo=.*|repo=$t/repo|; s|^bin=.*|bin=$t/bin|; s|^db=.*|db=$t/data/helix.db|; s|^state=.*|state=$t/state|; s|^unit=.*|unit=$t/sys/helix.service|; s|^signers=.*|signers=$t/allowed_signers|" \
    -e "s|^build_home=.*|build_home=$t/builder|; s|^build_path=.*|build_path=$t/stub:/usr/bin:/bin|" \
    -e 's|install -o helix -g helix |install |' "$src" > "$t/run.sh"
run() { PATH="$t/stub:$PATH" bash "$t/run.sh" >"$t/log" 2>&1; }
check() { [ "$(cat "$2")" = "$3" ] || { echo "FAIL $1: $(cat "$2")"; cat "$t/log"; exit 1; }; echo "ok  $1"; }
refused() { if run; then echo "FAIL $1: should exit non-zero"; cat "$t/log"; exit 1; fi; check "$1" "$t/bin" old; }

tag key v0.1.0
refused "no allowed_signers: refused"
echo "t@t $(cat "$t/key.pub")" > "$t/allowed_signers"

g "$t/origin" commit -qm unsigned --allow-empty; g "$t/origin" tag v0.2.0
refused "unsigned tag: refused"; untag v0.2.0
tag evil v0.2.0
refused "unknown key: refused"; untag v0.2.0

run; check "signed tag installs the binary built from it" "$t/bin" built
check "built in a copy of the tag, not in the repo" <(cat "$t/builder/cwd") "$t/builder/src"
grep -q '^-u helix-build -- env -i HOME=.* PATH=.* CARGO_HOME=.* RUSTUP_HOME=.* CARGO_TARGET_DIR=.* sh -c cd .*cargo build --release --locked -p helix-cli' "$t/argv" \
  || { echo "FAIL build command line"; cat "$t/argv"; exit 1; }
echo "ok  build runs as helix-build with a clean environment, --locked"
[ "$(stat -c %a "$t/builder/src")" = 755 ] && echo "ok  build copy readable by the build account"
check "at the tag" <(git -C "$t/repo" rev-parse HEAD) "$(git -C "$t/origin" rev-parse 'v0.1.0^{commit}')"
echo marker > "$t/bin"; run; check "same tag: nothing" "$t/bin" marker

# A newer v* tag forged unsigned (force-created in origin) must not be installed.
g "$t/origin" commit -qm forged --allow-empty; g "$t/origin" tag -f v0.2.5
echo marker > "$t/bin"
if run; then echo "FAIL forged tag: should exit non-zero"; cat "$t/log"; exit 1; fi
check "forged newer tag: refused" "$t/bin" marker; untag v0.2.5

# A build that leaves a symlink where the binary goes: refused before the service stops.
g "$t/origin" commit -qm c --allow-empty; tag key v0.4.0
echo marker > "$t/bin"; touch "$t/builder/evil" "$t/victim"; echo planted > "$t/victim"
if run; then echo "FAIL symlink output: should exit non-zero"; cat "$t/log"; exit 1; fi
check "symlink output: refused, binary kept" "$t/bin" marker
rm -f "$t/builder/evil" "$t/victim" "$t/builder/target/release/helix"; untag v0.4.0
# An archive with a symlink in it is refused before anything is built.
ln -s /etc/passwd "$t/origin/evil-link"; g "$t/origin" add -A; g "$t/origin" commit -qm link; tag key v0.4.5
echo marker > "$t/bin"
if run; then echo "FAIL symlink in archive: should exit non-zero"; cat "$t/log"; exit 1; fi
check "symlink in archive: refused" "$t/bin" marker
rm -f "$t/origin/evil-link"; g "$t/origin" add -A; g "$t/origin" commit -qm unlink; untag v0.4.5
g "$t/origin" commit -qm b --allow-empty; tag key v0.3.0; touch "$t/unhealthy"
echo old > "$t/bin"; echo oldunit > "$t/sys/helix.service"; echo olddb > "$t/data/helix.db"
if run; then echo "FAIL: should exit non-zero"; exit 1; fi
check "rollback binary" "$t/bin" old; check "rollback unit" "$t/sys/helix.service" oldunit
check "rollback db" "$t/data/helix.db" olddb; check "failed db kept" "$t/state/helix.failed.db" migrated
echo marker > "$t/bin"; run; check "bad tag not retried" "$t/bin" marker
# Status file for the hub: the last run's outcome, JSON on one line, in the root state dir.
grep -q '"result":"failed"' "$t/state/status.json" && grep -q '"version":"v0.3.0"' "$t/state/status.json"
echo "ok  status file records the last outcome"
[ "$(stat -c %a "$t/state/status.json")" = 644 ] && [ "$(stat -c %a "$t/state")" = 711 ]
echo "ok  state dir 711, status file 644"
# The data dir is never written: a symlink planted there under the old name is not followed.
ln -s "$t/victim" "$t/data/update-status.json.tmp"; echo marker > "$t/bin"; run
[ ! -e "$t/victim" ] && [ "$(cat "$t/bin")" = marker ] && [ -L "$t/data/update-status.json.tmp" ]
echo "ok  data dir never written (planted symlink not followed)"
