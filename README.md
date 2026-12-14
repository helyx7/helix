<p align="center">
  <img src="docs/brand/banner.svg" alt="Helvyx — Tes échéances, tes cours, tes notes" width="100%">
</p>

<p align="center">
  <a href="LICENSE"><img alt="Licence AGPL-3.0-or-later" src="https://img.shields.io/badge/licence-AGPL--3.0--or--later-ff5268"></a>
  <img alt="Version 0.0.0.1" src="https://img.shields.io/badge/version-0.0.0.1-ff5268">
  <a href="https://github.com/helyx7/helix/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/helyx7/helix/actions/workflows/ci.yml/badge.svg"></a>
</p>

**Helvyx** réunit tes échéances, tes cours et tes notes dans un seul tableau de bord,
hébergé sur ton propre serveur.

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/today-desktop.png" alt="Vue Aujourd’hui sur ordinateur"></td>
    <td width="50%"><img src="docs/screenshots/tasks-desktop.png" alt="Vue Tâches en tableau"></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/note-desktop.png" alt="Note Markdown avec liens et tâches"></td>
    <td width="50%"><img src="docs/screenshots/palette.png" alt="Palette de commandes Ctrl K"></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img src="docs/screenshots/today-phone.png" alt="Vue Aujourd’hui sur téléphone" width="300"></td>
  </tr>
</table>

## Ce que fait Helvyx

- **Aujourd’hui d’abord** : ce qui est à décider, ce qui reste à faire, l’agenda du jour.
- **Tâches** en liste ou en tableau, avec une saisie rapide en français : `demain 16h30 #cours !2`.
- **Agenda** alimenté par les fichiers ICS (Outlook, Moodle) et des dossiers locaux.
- **Notes en Markdown** avec `[[liens]]`, encadrés, cases à cocher et rétroliens.
- **Documents** à consulter et annoter dans le navigateur.
- **Rappels** sur ton téléphone via ntfy, avec les boutons « Terminer » et « Reporter ».
- **Application installable** (PWA) sur Chrome, Android, Safari et iOS, avec vue hors ligne.

Démarrage rapide : voir [Installation](#installation).

Rust (axum + SQLite) côté serveur, interface web sans dépendances npm, embarquée dans le binaire.

**Licence** : code sous [GNU AGPL-3.0-or-later](LICENSE). Le nom et le logo Helvyx ne sont pas
couverts par la licence : voir [TRADEMARKS.md](TRADEMARKS.md).

## État

| Brique | État |
|---|---|
| Cœur (config, DB, modèles, auth, ICS) | fonctionnel |
| Ingestion dossier local + flux ICS | fonctionnel |
| Registre de sources (`crates/ingest/src/sources/`) | fonctionnel, un fichier par source |
| Serveur HTTP (login, dashboard, items, notes, docs, calendrier, SSE) | fonctionnel |
| Notifications ntfy + bureau | ntfy JSON avec priorité selon l'urgence (3→5), appui = ouvre l'élément, boutons « Terminer » / « Reporter d'un jour », résumé quotidien, aucun doublon (même après redémarrage), heures calmes dans le fuseau `calendar.timezone`, réglages et historique dans Réglages |
| Tâches | créer, filtrer, reporter, terminer, garder en retard ou retirer de Helvyx |
| Interface PWA responsive | Today-first, thème rouge/noir, shell fixe, vue hors ligne ; interface UHD (jetons de design, icônes SVG nettes, contraste WCAG AA, mises en page larges jusqu'à 4K) |
| Rappel d’échéance dépassée | notification ntfy verrouillage Android (serveur allumé requis) |
| Ingestion Microsoft Graph (Outlook/Teams/SharePoint) | à faire (plan B ICS déjà là) |
| Ingestion Moodle (token/ICS) | ICS prêt, à brancher |
| Export Obsidian | à faire |
| APK Android natif | pas encore ; PWA installable disponible |

## Installation

```bash
./scripts/install.sh          # poste de bureau : binaire + service utilisateur
./scripts/install.sh system   # serveur (Proxmox LXC, Pi) : service système (sudo)
```

Déploiement actuel : conteneur LXC Debian 13 (CT `<CT>`) sur un hôte Proxmox VE,
installé avec `./scripts/install.sh system` (binaire `/usr/local/bin/helvyx`,
service `helvyx.service`, données + config dans `/srv/helvyx`). HTTPS par
`tailscale serve` sur l'hôte Proxmox : `https://<machine>.<tailnet>.ts.net`
(tailnet uniquement). Détails : `docs/HARDWARE.md`, `docs/REMOTE-ACCESS.md`
et `MAP.md` (section « Live deployment »).

Le script compile en release, installe le binaire, crée la config et la base,
démarre le service et affiche l'état. Ensuite :

```bash
./scripts/first-run.sh                # compte + première synchro + état
./scripts/first-run.sh admin ~/vault  # idem, avec un dossier local (Obsidian)
# ou, étape par étape :
~/.local/bin/helvyx user add admin     # crée le compte (mot de passe ≥ 8 caractères)
~/.local/bin/helvyx doctor             # ce qui marche, ce qui manque, quoi faire
~/.local/bin/helvyx connect            # URL + sujet ntfy + QR code pour le téléphone
```

Mise à jour : `./scripts/update.sh` (refuse un arbre Git sale, reconstruit,
réinstalle, redémarre).
Sauvegarde locale : `./scripts/backup.sh` (puis copie hors site).

## npm (raccourcis locaux)

Le backend reste Rust : npm ne sert que de lanceur pratique. Aucune dépendance
n'est installée (`npm install` est inutile).

```bash
cp .env.example .env.local     # une fois (déjà fait sur cette machine)
npm run helvyx                  # dev  → http://helvyx.localhost:8790
npm start                      # service installé → URL de config.toml (HTTPS)
npm run open                   # ouvre l'URL dans le navigateur
npm run doctor                 # état / ce qui manque
npm run sync                   # synchro immédiate
npm run connect                # téléphone : URL, ntfy, QR code
npm run backup                 # snapshot base + blobs
./scripts/install-alias.sh     # alias shell : helvyx-run (une fois)
```

`helvyx-run` ouvre le serveur de développement, `helvyx` reste la CLI. Pour
l'activer : `source ~/.zshrc`, puis `helvyx-run`. Si le port dev est déjà pris
par Helvyx, l'alias ouvre l'instance existante au lieu d'afficher une erreur.

`helvyx.localhost` est un alias : les navigateurs (Chrome, Firefox) résolvent
tout `*.localhost` vers `127.0.0.1`, sans toucher `/etc/hosts`. Le port vient de
`config.toml` pour le service, de `.env.local` pour le mode dev.

## Démarrage manuel (développement)

```bash
cargo build --release
./target/release/helvyx user add admin        # mot de passe ≥ 8 caractères
./target/release/helvyx source add-local "Notes" ~/Notes --category Personnel
./target/release/helvyx sync
./target/release/helvyx serve                 # http://127.0.0.1:8787
```

Config : `~/.config/helvyx/config.toml` (créée au premier lancement, token
calendrier généré automatiquement).
Données : `~/.local/share/helvyx/` (`helvyx.db`, `blobs/`).

Variables utiles : `HELVYX_CONFIG`, `HELVYX_DATA_DIR`, `HELVYX_BIND`,
`HELVYX_PORT`, `HELVYX_BASE_URL`, `HELVYX_NTFY_URL`, `HELVYX_NTFY_TOPIC`,
`HELVYX_SECURE_COOKIES=1`.

## CLI

```bash
helvyx doctor                 # checklist : prêt / à vérifier / manquant + actions
helvyx doctor --json          # même rapport en JSON
helvyx connect                # connexion téléphone : URL, ntfy, QR code
helvyx user list
helvyx source list
helvyx source remove 2        # supprime la source et ses éléments importés
helvyx source kinds          # types de sources supportés
helvyx source add-ics "Moodle école" "https://…/calendar.ics" --category École
helvyx sync [--source ID] [--quiet]
helvyx notify test            # notification de test (ntfy + bureau)
helvyx notify digest          # envoie le résumé du jour maintenant
helvyx notify history         # 20 dernières notifications
```

## Tests

```bash
cargo test --workspace
```

## Documentation

- `MAP.md` — carte courte du dépôt, commandes, déploiement en cours
- `AGENTS.md` — par où commencer (humains et agents IA), invariants, état réel
- `docs/ARCHITECTURE.md` — crates, flux de synchro, schéma, API, sécurité
- `docs/ADDING-A-SOURCE.md` — recette complète pour brancher une nouvelle source
- `docs/ACCOUNTS.md` — quels comptes créer, quoi fournir, ce qui ne se partage jamais
- `docs/OUTLOOK.md` — Outlook : ICS immédiat ou Microsoft Graph (Entra)
- `docs/ANDROID.md` — PWA, ntfy, calendrier : connecter le téléphone
- `docs/DECISIONS.md` — journal des choix (ADR) et alternatives écartées
- `docs/HARDWARE.md` — déploiement actuel (Proxmox) et plan Raspberry Pi
- `docs/REMOTE-ACCESS.md` — Tailscale + HTTPS pour la PWA (WireGuard prévu)
- `deploy/` — unité systemd, Caddyfile, modèle WireGuard

## Licence

Code sous **GNU AGPL-3.0-or-later** (`LICENSE`) : si tu modifies Helvyx et le fais tourner
pour d'autres, même seulement sur un serveur, tu dois publier tes changements.
Le nom et le logo ne sont pas couverts par la licence : voir `TRADEMARKS.md`.
