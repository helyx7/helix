# Versions

Une version s'écrit en quatre chiffres : `X.Y.Z.W`, lue dans le fichier `VERSION`.
Elle est affichée dans le hub (État, À propos), dans `helvyx --version` et envoyée dans le
user-agent. Le `Cargo.toml` reste en `0.0.1` : Cargo n'accepte que trois chiffres.

| Chiffre | Quand le monter | Exemple |
|---|---|---|
| 1er (`X`) | Réservé : `1.0.0.0` n'est pas défini pour l'instant | — |
| 2e (`Y`) | Gros changement : refonte, migration de données | `0.1.0.0` |
| 3e (`Z`) | Fonctionnalité ou écran nouveau | `0.0.1.0` |
| 4e (`W`) | Correctif ou petit changement | `0.0.0.1` |

Un chiffre monté remet à zéro tous les chiffres de droite (`0.0.3.2` + feature = `0.0.4.0`).

## Publier

```sh
scripts/release.sh fix        # ou feature, ou big
```

Le script refuse si l'arbre de travail n'est pas propre, met à jour `VERSION`, crée le
commit `release: vX.Y.Z.W` et un tag annoté **signé** `vX.Y.Z.W` (`git tag -s`). Il ne
pousse rien : il affiche la commande `git push origin HEAD vX.Y.Z.W` à lancer soi-même.

Le serveur (`scripts/self-update.sh`) ne prend que les tags à quatre chiffres : les anciens
tags `v0.x.y` ne sont jamais installés.
