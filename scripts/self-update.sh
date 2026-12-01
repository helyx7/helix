#!/usr/bin/env bash
# Mise à jour automatique du serveur (root, CT 101) : installe ce qui est fusionné
# dans origin/main, et revient à l'ancienne version si le service ne répond plus.
set -euo pipefail

repo=/root/helix
bin=/usr/local/bin/helix
db=/srv/helix/data/helix.db
state=/var/lib/helix-update
unit=/etc/systemd/system/helix.service
export PATH="$HOME/.cargo/bin:$PATH"

cd "$repo"
git fetch -q origin main
git checkout -q main                 # le serveur ne suit que main
git merge -q --ff-only origin/main   # jamais de retour en arrière ni de fusion
head=$(git rev-parse HEAD)
[ "$head" = "$(git rev-parse origin/main)" ] || { echo "!! main local diffère de origin/main" >&2; exit 1; }
[ "$(cat "$state/deployed" 2>/dev/null || true)" = "$head" ] && exit 0
# Une version qui a déjà échoué n'est pas retentée ; supprimer $state/failed pour forcer.
[ "$(cat "$state/failed" 2>/dev/null || true)" = "$head" ] && exit 0

# Compiler avant de toucher au service : un échec ici ne change rien.
cargo build --release -p helix-cli

mkdir -p -m 700 "$state"
cp -p "$bin" "$state/helix.previous"
cp -p "$unit" "$state/helix.service.previous"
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
echo "$head" > "$state/failed"
systemctl stop helix
install -m755 "$state/helix.previous" "$bin"
install -m644 "$state/helix.service.previous" "$unit"
systemctl daemon-reload
# Garder la base en échec : elle peut contenir des saisies faites entre-temps.
cp -p "$db" "$state/helix.failed.db"
[ -f "$db-wal" ] && cp -p "$db-wal" "$state/helix.failed.db-wal"
# La base revient aussi : l'ancien binaire refuse une migration qu'il ne connaît pas.
rm -f "$db-wal" "$db-shm"
install -o helix -g helix -m 600 "$state/helix.db" "$db"
systemctl start helix
exit 1
