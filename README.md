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
| Serveur HTTP (login, dashboard, items, notes, docs, calendrier, SSE) | fonctionnel |
| Notifications bureau + ntfy | fonctionnel, à configurer |
| Ingestion Microsoft Graph (Outlook/Teams/SharePoint) | à faire |
| Ingestion Moodle (token/ICS) | ICS prêt, à brancher |
| Export Obsidian | à faire |
| PWA SvelteKit | à faire |
| Déploiement (systemd, Caddy, WireGuard, Tailscale) | modèles fournis dans `deploy/` |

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
helix source add-ics "Moodle 1251" "https://…/calendar.ics" --category École
helix sync [--source ID] [--quiet]
```

## Tests

```bash
cargo test --workspace
```

## Documentation

- `docs/HARDWARE.md` — liste d'achat et montage du mini-serveur
- `docs/REMOTE-ACCESS.md` — WireGuard + Tailscale + HTTPS pour la PWA
- `deploy/` — unité systemd, Caddyfile, modèle WireGuard
