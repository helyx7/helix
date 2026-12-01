# Helix — serveur unique (Proxmox CT 101)

Helix tourne **uniquement** sur le conteneur LXC 101 `helix` du serveur Proxmox
(`192.168.1.51`, repo `helyx7/proxmox-homelab`). Le PC portable ne fait **plus**
tourner Helix : pas de service, pas de synchro, pas de base locale active.

## Qui fait quoi

| Élément | Où | Rôle |
|---|---|---|
| Base SQLite, blobs, config | CT 101 : `/srv/helix` | source de vérité |
| Service `helix.service` | CT 101 (système) | serveur web, synchro, rappels |
| Synchro ICS (Outlook, Moodle) | CT 101 | tourne sur le serveur, jamais sur le PC |
| Notifications ntfy | CT 101 → ntfy.sh → téléphone | voir [NTFY.md](NTFY.md) |
| Accès HTTPS | `tailscale serve` sur l'hôte `pve` → `192.168.1.51:8787` | URL unique : `https://pve.<tailnet>.ts.net` |
| Appareils (PC, téléphone) | navigateur / PWA | **clients seulement**, aucune donnée stockée |

Le PC et le téléphone ouvrent `https://pve.<tailnet>.ts.net`. Quand le PC est
éteint, les autres appareils fonctionnent quand même, tant que le serveur est
allumé et connecté à Tailscale.

## Ce qui a été arrêté sur le PC portable

```bash
systemctl --user disable --now helix.service   # fait le 2026-12-01
```

L'ancienne base locale reste dans `~/.local/share/helix` (non supprimée).
Ne la lance plus : elle est périmée et deux synchros divergeraient.

## Configuration attendue sur CT 101 (`/srv/helix/config.toml`)

```toml
[server]
bind = "0.0.0.0"
port = 8787
base_url = "https://pve.<tailnet>.ts.net"   # l'URL publiée par tailscale serve
secure_cookies = true

[sync]
run_on_start = true
interval_hours = 1          # rafraîchissement toutes les heures (à 72 h par défaut)
source_timeout_secs = 180

[notifications]
desktop = false             # pas de bureau sur un serveur
```

`interval_hours` passe de 72 à 1 : la synchro ICS est légère et tu veux des
données fraîches sur tous tes appareils. Changement à faire **sur le serveur**.

## Mise à jour (depuis le serveur, pas le PC)

```bash
pct enter 101                                  # sur l'hôte pve
pct snapshot 101 avant-maj                     # toujours avant une mise à jour
cd /root/helix && git pull && ./scripts/install.sh system
systemctl restart helix
helix doctor
```

## Vérifications

```bash
curl -fsS https://pve.<tailnet>.ts.net/healthz      # {"ok":true,"service":"helix"}
pct exec 101 -- systemctl is-active helix           # active
pct exec 101 -- /usr/local/bin/helix doctor | tail -20
```

## Sources (état attendu)

- Moodle EPSIC et Outlook : ICS (lecture seule, rafraîchies par le serveur).
- Teams, mails, SharePoint : hors périmètre tant que Microsoft Graph n'est pas
  autorisé (voir `docs/OUTLOOK.md`).
- Obsidian : aujourd'hui un dossier local sur le PC. Il ne peut pas être lu
  par le serveur sans synchro (voir `docs/OUTLOOK.md` ou le plan agents).
