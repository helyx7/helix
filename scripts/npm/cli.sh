#!/usr/bin/env bash
# npm run doctor|sync|connect|sources — thin wrapper around the Helvyx binary.
set -euo pipefail

# shellcheck disable=SC1091
source "$(dirname "$0")/common.sh"

BIN="$(helvyx_bin)"
if [ -z "$BIN" ]; then
  exec cargo run -q -p helvyx-cli -- "$@"
fi
exec "$BIN" "$@"
