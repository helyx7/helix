#!/usr/bin/env bash
# Shared by the npm scripts: repo root, .env.local, config port, binary path.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

# Port stored in config.toml (the service's port).
helvyx_port() {
  local conf="${HELVYX_CONFIG:-$HOME/.config/helvyx/config.toml}"
  local port
  port=$(grep -E '^port *= *[0-9]+' "$conf" 2>/dev/null | head -1 | tr -dc '0-9')
  echo "${port:-8787}"
}

helvyx_bin() {
  if [ -x "$HOME/.local/bin/helvyx" ]; then
    echo "$HOME/.local/bin/helvyx"
  elif [ -x "$ROOT/target/release/helvyx" ]; then
    echo "$ROOT/target/release/helvyx"
  elif [ -x "$ROOT/target/debug/helvyx" ]; then
    echo "$ROOT/target/debug/helvyx"
  else
    echo ""
  fi
}

# Canonical public URL: base_url from config when set (https://….ts.net),
# otherwise the helvyx.localhost alias on the configured port.
helvyx_base_url() {
  local conf="${HELVYX_CONFIG:-$HOME/.config/helvyx/config.toml}"
  local url
  url=$(grep -E '^base_url *= *"' "$conf" 2>/dev/null | head -1 | sed -E 's/.*"([^"]*)".*/\1/')
  if [ -n "$url" ]; then
    echo "${url%/}"
  else
    echo "http://${HELVYX_HOST_ALIAS:-helvyx.localhost}:$(helvyx_port)"
  fi
}

port_busy() {
  ss -ltn 2>/dev/null | grep -qE "[:.]$1 "
}
