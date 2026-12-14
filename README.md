# Helix

Hub personnel auto-hébergé : agrège Outlook, Teams, SharePoint, Moodle et un
vault Obsidian, puis expose un tableau de bord web/PWA, un calendrier, des
documents annotables, des notes et des notifications.

Backend Rust (axum + SQLite) ; interface web/PWA sans dépendances npm, embarquée
dans le binaire Rust. L'app s'installe depuis Chrome/Android et Safari/iOS.
Le shell reste fixe comme une application ; les longues listes défilent dans le
contenu, sans défilement global de la page.

## État

| Brique | État |
|---|---|
| Cœur (config, DB, modèles, auth, ICS) | fonctionnel |
| Ingestion dossier local + flux ICS | fonctionnel |
| Registre de sources (`crates/ingest/src/sources/`) | fonctionnel, un fichier par source |
| Serveur HTTP (login, dashboard, items, notes, docs, calendrier, SSE) | fonctionnel |
| Notifications ntfy + bureau | ntfy JSON avec priorité selon l'urgence (3→5), appui = ouvre l'élément, boutons « Terminer » / « Reporter d'un jour », résumé quotidien, aucun doublon (même après redémarrage), heures calmes dans le fuseau `calendar.timezone`, réglages et historique dans Réglages |
| Tâches | créer, filtrer, reporter, terminer, garder en retard ou retirer de Helix |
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
installé avec `./scripts/install.sh system` (binaire `/usr/local/bin/helix`,
service `helix.service`, données + config dans `/srv/helix`). HTTPS par
`tailscale serve` sur l'hôte Proxmox : `https://<machine>.<tailnet>.ts.net`
(tailnet uniquement). Détails : `docs/HARDWARE.md`, `docs/REMOTE-ACCESS.md`
et `MAP.md` (section « Live deployment »).

Le script compile en release, installe le binaire, crée la config et la base,
démarre le service et affiche l'état. Ensuite :

```bash
./scripts/first-run.sh                # compte + première synchro + état
./scripts/first-run.sh admin ~/vault  # idem, avec un dossier local (Obsidian)
# ou, étape par étape :
~/.local/bin/helix user add admin     # crée le compte (mot de passe ≥ 8 caractères)
~/.local/bin/helix doctor             # ce qui marche, ce qui manque, quoi faire
~/.local/bin/helix connect            # URL + sujet ntfy + QR code pour le téléphone
```

Mise à jour : `./scripts/update.sh` (refuse un arbre Git sale, reconstruit,
réinstalle, redémarre).
Sauvegarde locale : `./scripts/backup.sh` (puis copie hors site).

## npm (raccourcis locaux)

Le backend reste Rust : npm ne sert que de lanceur pratique. Aucune dépendance
n'est installée (`npm install` est inutile).

```bash
cp .env.example .env.local     # une fois (déjà fait sur cette machine)
npm run helix                  # dev  → http://helix.localhost:8790
npm start                      # service installé → URL de config.toml (HTTPS)
npm run open                   # ouvre l'URL dans le navigateur
npm run doctor                 # état / ce qui manque
npm run sync                   # synchro immédiate
npm run connect                # téléphone : URL, ntfy, QR code
npm run backup                 # snapshot base + blobs
./scripts/install-alias.sh     # alias shell : helix-run (une fois)
```

`helix-run` ouvre le serveur de développement, `helix` reste la CLI. Pour
l'activer : `source ~/.zshrc`, puis `helix-run`. Si le port dev est déjà pris
par Helix, l'alias ouvre l'instance existante au lieu d'afficher une erreur.

`helix.localhost` est un alias : les navigateurs (Chrome, Firefox) résolvent
tout `*.localhost` vers `127.0.0.1`, sans toucher `/etc/hosts`. Le port vient de
`config.toml` pour le service, de `.env.local` pour le mode dev.

## Démarrage manuel (développement)

```bash
cargo build --release
./target/release/helix user add admin        # mot de passe ≥ 8 caractères
./target/release/helix source add-local "Notes" ~/Notes --category Personnel
./target/release/helix sync
./target/release/helix serve                 # http://127.0.0.1:8787
```

Config : `~/.config/helix/config.toml` (créée au premier lancement, token
calendrier généré automatiquement).
Données : `~/.local/share/helix/` (`helix.db`, `blobs/`).

Variables utiles : `HELIX_CONFIG`, `HELIX_DATA_DIR`, `HELIX_BIND`,
`HELIX_PORT`, `HELIX_BASE_URL`, `HELIX_NTFY_URL`, `HELIX_NTFY_TOPIC`,
`HELIX_SECURE_COOKIES=1`.

## CLI

```bash
helix doctor                 # checklist : prêt / à vérifier / manquant + actions
helix doctor --json          # même rapport en JSON
helix connect                # connexion téléphone : URL, ntfy, QR code
helix user list
helix source list
helix source remove 2        # supprime la source et ses éléments importés
helix source kinds          # types de sources supportés
helix source add-ics "Moodle école" "https://…/calendar.ics" --category École
helix sync [--source ID] [--quiet]
helix notify test            # notification de test (ntfy + bureau)
helix notify digest          # envoie le résumé du jour maintenant
helix notify history         # 20 dernières notifications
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
