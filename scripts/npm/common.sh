#!/usr/bin/env bash
# Shared by the npm scripts: repo root, .env.local, config port, binary path.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

# Port stored in config.toml (the service's port).
helix_port() {
  local conf="${HELIX_CONFIG:-$HOME/.config/helix/config.toml}"
  local port
  port=$(grep -E '^port *= *[0-9]+' "$conf" 2>/dev/null | head -1 | tr -dc '0-9')
  echo "${port:-8787}"
}

helix_bin() {
  if [ -x "$HOME/.local/bin/helix" ]; then
    echo "$HOME/.local/bin/helix"
  elif [ -x "$ROOT/target/release/helix" ]; then
    echo "$ROOT/target/release/helix"
  elif [ -x "$ROOT/target/debug/helix" ]; then
    echo "$ROOT/target/debug/helix"
  else
    echo ""
  fi
}

# Canonical public URL: base_url from config when set (https://….ts.net),
# otherwise the helix.localhost alias on the configured port.
helix_base_url() {
  local conf="${HELIX_CONFIG:-$HOME/.config/helix/config.toml}"
  local url
  url=$(grep -E '^base_url *= *"' "$conf" 2>/dev/null | head -1 | sed -E 's/.*"([^"]*)".*/\1/')
  if [ -n "$url" ]; then
    echo "${url%/}"
  else
    echo "http://${HELIX_HOST_ALIAS:-helix.localhost}:$(helix_port)"
  fi
}

port_busy() {
  ss -ltn 2>/dev/null | grep -qE "[:.]$1 "
}
