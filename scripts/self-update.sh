#!/usr/bin/env bash
# Mise à jour automatique du serveur (root, CT `<CT>`) : installe le dernier tag v*
# signé par une clé de /etc/helix/allowed_signers, et revient à l'ancienne
# version si le service ne répond plus. Rien n'est compilé ni exécuté avant que
# la signature soit vérifiée. Installé hors du dépôt (/usr/local/lib/helix/).
set -euo pipefail
# Every file this script creates is root-only unless it says otherwise.
umask 077

repo=/root/helix
bin=/usr/local/bin/helix
db=/srv/helix/data/helix.db
state=/var/lib/helix-update
unit=/etc/systemd/system/helix.service
signers=/etc/helix/allowed_signers
# Lu par le hub (« Mise à jour automatique » dans helix doctor et /api/health).
# Dans le dossier root de l'état, jamais dans le dossier des données (écrit par
# le compte helix : un lien symbolique posé là ferait écrire root n'importe où).
status="$state/status.json"
export PATH="$HOME/.cargo/bin:$PATH"

# Résultat de cette exécution : ok, uptodate, no_tag, refused ou failed.
outcome=failed
message="arrêt inattendu"
version=""
write_status() {
  local tmp text
  mkdir -p -m 711 "$state"
  tmp=$(mktemp "$state/status.XXXXXX")
  text=$(printf '%s' "$message" | tr -d '"\\\n')
  printf '{"at":"%s","result":"%s","version":"%s","message":"%s"}\n' \
    "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$outcome" "$version" "$text" > "$tmp"
  chmod 644 "$tmp"
  mv -f "$tmp" "$status"
}
trap 'write_status || true' EXIT

cd "$repo"
[ -s "$signers" ] || {
  outcome=refused; message="aucune clé de confiance (allowed_signers absent)"
  echo "!! $signers absent : aucune mise à jour sans clé de confiance" >&2; exit 1
}
git fetch -q --force --tags origin
tag=$(git tag -l 'v*' --sort=-v:refname | head -1)
[ -n "$tag" ] || { outcome=no_tag; message="aucun tag v* publié"; echo "aucun tag v* : rien à installer" >&2; exit 0; }
version=$tag
git -c gpg.ssh.allowedSignersFile="$signers" verify-tag "$tag" >/dev/null 2>&1 \
  || {
    outcome=refused; message="signature absente ou inconnue pour $tag"
    echo "!! $tag : signature absente ou inconnue, mise à jour refusée" >&2; exit 1
  }
head=$(git rev-parse "$tag^{commit}")
[ "$(cat "$state/deployed" 2>/dev/null || true)" = "$head" ] && { outcome=uptodate; message="déjà à jour"; exit 0; }
# Une version qui a déjà échoué n'est pas retentée ; supprimer $state/failed pour forcer.
[ "$(cat "$state/failed" 2>/dev/null || true)" = "$head" ] && { message="$tag a déjà échoué : non retentée"; exit 0; }

git checkout -q --detach "$head"
# Compiler avant de toucher au service : un échec ici ne change rien.
cargo build --release -p helix-cli

# 711: the hub can open status.json by name, nobody can list the DB copies inside.
mkdir -p -m 711 "$state"
chmod 711 "$state"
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
  outcome=ok; message="mise à jour installée"
  echo "helix mis à jour : $tag ($head)"
  exit 0
fi

outcome=failed; message="$tag en échec, retour à la version précédente"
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
