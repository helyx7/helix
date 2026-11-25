# Helix

Hub personnel auto-hébergé : agrège Outlook, Teams, SharePoint, Moodle et un
vault Obsidian, puis expose un tableau de bord web/PWA, un calendrier, des
documents annotables, des notes et des notifications.

Tout est en Rust (axum + SQLite) sauf l'interface, volontairement sans
dépendance : un seul fichier HTML servi par le binaire pour l'instant, une PWA
SvelteKit ensuite.

## État

| Brique | État |
|---|---|
| Cœur (config, DB, modèles, auth, ICS) | fonctionnel |
| Ingestion dossier local + flux ICS | fonctionnel |
| Registre de sources (`crates/ingest/src/sources/`) | fonctionnel, un fichier par source |
| Serveur HTTP (login, dashboard, items, notes, docs, calendrier, SSE) | fonctionnel |
| Notifications bureau + ntfy | envoi fonctionnel, planificateur à faire |
| Ingestion Microsoft Graph (Outlook/Teams/SharePoint) | à faire (plan B ICS déjà là) |
| Ingestion Moodle (token/ICS) | ICS prêt, à brancher |
| Export Obsidian | à faire |
| PWA SvelteKit | à faire |

## Démarrage

```bash
cargo build --release
./target/release/helix user add aidan        # mot de passe ≥ 8 caractères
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
helix doctor                 # chemins, compteurs, état ntfy
helix user list
helix source list
helix source kinds          # types de sources supportés
helix source add-ics "Moodle 1251" "https://…/calendar.ics" --category École
helix sync [--source ID] [--quiet]
```

## Tests

```bash
cargo test --workspace
```

## Documentation

- `AGENTS.md` — par où commencer (humains et agents IA), invariants, état réel
- `docs/ARCHITECTURE.md` — crates, flux de synchro, schéma, API, sécurité
- `docs/ADDING-A-SOURCE.md` — recette complète pour brancher une nouvelle source
- `docs/DECISIONS.md` — journal des choix (ADR) et alternatives écartées
- `docs/HARDWARE.md` — liste d'achat et montage du mini-serveur
- `docs/REMOTE-ACCESS.md` — WireGuard + Tailscale + HTTPS pour la PWA
- `deploy/` — unité systemd, Caddyfile, modèle WireGuard
