#!/usr/bin/env bash
# Mise à jour automatique du serveur (root, CT 101) : installe ce qui est fusionné
# dans origin/main, et revient à l'ancienne version si le service ne répond plus.
set -euo pipefail

repo=/root/helix
bin=/usr/local/bin/helix
db=/srv/helix/data/helix.db
state=/var/lib/helix-update
export PATH="$HOME/.cargo/bin:$PATH"

cd "$repo"
git fetch -q origin main
git merge -q --ff-only origin/main   # jamais de retour en arrière ni de fusion
head=$(git rev-parse HEAD)
[ "$(cat "$state/deployed" 2>/dev/null || true)" = "$head" ] && exit 0

# Compiler avant de toucher au service : un échec ici ne change rien.
cargo build --release -p helix-cli

mkdir -p -m 700 "$state"
cp -p "$bin" "$state/helix.previous"
systemctl stop helix
rm -f "$state/helix.db"
sqlite3 "$db" ".backup '$state/helix.db'" || { systemctl start helix; exit 1; }

healthy() {
  for _ in $(seq 30); do
    curl -fsS -m 3 http://127.0.0.1:8787/healthz >/dev/null 2>&1 && return 0
    sleep 2
  done
  return 1
}

if ./scripts/install.sh system && healthy; then
  echo "$head" > "$state/deployed"
  echo "helix mis à jour : $head"
  exit 0
fi

echo "!! mise à jour $head en échec, retour à la version précédente" >&2
systemctl stop helix
install -m755 "$state/helix.previous" "$bin"
# La base revient aussi : l'ancien binaire refuse une migration qu'il ne connaît pas.
rm -f "$db-wal" "$db-shm"
install -o helix -g helix -m 600 "$state/helix.db" "$db"
systemctl start helix
exit 1
