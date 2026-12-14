# Journal des modifications

Les versions suivent `X.Y.Z.W` (voir [docs/VERSIONS.md](docs/VERSIONS.md)). Les plus récentes
sont en haut.

## 0.1.0.0 — Nouveau look

Nouvelle interface, en thème noir et rouge.

### Nouveautés

- **Aujourd’hui** repensé : compte à rebours LED jusqu’au prochain événement, progression de
  la journée, graphique des 7 derniers jours.
- **Statistiques** : tâches faites par jour, régularité sur 12 semaines, charge par catégorie.
- **Notes** : Markdown rendu dans le thème (encadrés, cases à cocher, tableaux, rétroliens).
- **Palette `Ctrl K`** et raccourcis `?` ; navigation `g` puis une lettre.
- **Clore la journée** : reporte à demain ce qui reste, avec la liste des tâches en retard.
- **Téléphone** : barre du bas, bouton d’ajout, menu « Plus ».

## 0.0.0.1 — 2026-12-14

Première version publique, sous le nom **Helvyx** (ex-Helix).

### Nouveautés

- **Saisie rapide en français** : `demain 16h30 #cours !2`, avec aperçu avant d'enregistrer.
- **Répétitions** : chaque jour, chaque semaine, du lundi au vendredi, le 1er du mois,
  toutes les N semaines.
- **Jetons agents en lecture seule** (`helvyx agent`) : un agent IA peut lire le hub, pas
  l'modifier.
- **Kit DavMail** pour relier Outlook à Helvyx par ICS (`docs/DAVMAIL.md`).
- **Icône de notification ntfy** sur téléphone.
- **Copie hors site** chiffrée des sauvegardes (`scripts/offsite.sh`, restic).
- **Mise à jour signée** : le serveur n'installe que les tags signés à quatre chiffres.
- **Migration** `helix` → `helvyx` en une commande pour une installation existante
  (`scripts/migrate-to-helvyx.sh`).

### Changements

- Nouveau nom, icônes et bannière. La nouvelle interface suit (branche en cours de revue).

### Corrections

- Répétition mensuelle « le 31 » : ramenée au dernier jour des mois plus courts.
- Mise à jour : le binaire est installé par root, une seule exécution à la fois.
- Interface : le message d'annulation (toast) s'affiche au-dessus de tout ; la touche `n` ignore l'aperçu Markdown.
