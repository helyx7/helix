#!/usr/bin/env bash
# Publie une version : scripts/release.sh fix|feature|big
# Bump du fichier VERSION (voir docs/guides/VERSIONS.md), commit « release: vX.Y.Z.W », tag
# annoté signé « vX.Y.Z.W ». Ne pousse jamais : affiche la commande à lancer.
set -euo pipefail

kind=${1:-}
case "$kind" in
  fix|feature|big) ;;
  *) echo "usage: $0 fix|feature|big" >&2; exit 2 ;;
esac

cd "$(dirname "$0")/.."

[ -z "$(git status --porcelain)" ] || { echo "!! arbre de travail non propre : commit ou stash d'abord" >&2; exit 1; }
git config --get user.signingkey >/dev/null || { echo "!! pas de clé de signature : git config user.signingkey" >&2; exit 1; }

current=$(tr -d '[:space:]' < VERSION)
IFS=. read -r major big feature fix <<< "$current"
[[ "$major.$big.$feature.$fix" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]] \
  || { echo "!! VERSION invalide : $current" >&2; exit 1; }

# Un bump remet à zéro les chiffres de droite.
case "$kind" in
  fix)     fix=$((fix + 1)) ;;
  feature) feature=$((feature + 1)); fix=0 ;;
  big)     big=$((big + 1)); feature=0; fix=0 ;;
esac
next="$major.$big.$feature.$fix"
tag="v$next"

git rev-parse -q --verify "refs/tags/$tag" >/dev/null && { echo "!! le tag $tag existe déjà" >&2; exit 1; }

printf '%s\n' "$next" > VERSION
git add VERSION
git commit -q -m "release: $tag"
git tag -s -m "Helvyx $tag" "$tag"

echo "Version $current -> $next, commit et tag $tag créés (rien n'est poussé)."
echo "Pour publier :  git push origin HEAD $tag"
