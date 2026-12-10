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
interval_minutes = 15       # synchro toutes les 15 min (valeur ramenée entre 15 et 30)
source_timeout_secs = 180

[notifications]
desktop = false             # pas de bureau sur un serveur

[enrichment]                # facultatif : descriptions tirées des notes et cours
# vault_path = "/srv/helix/vault/knowledge/vault"
# school_path = "/srv/helix/vault/knowledge/<dossier cours>"
```

Plus de chemin par défaut : sans ces clés (ou `HELIX_VAULT_PATH` /
`HELIX_SCHOOL_PATH`), les descriptions enrichies sont simplement absentes.
L'ancienne clé du dossier école s'appelle maintenant `school_path` : la renommer
dans `config.toml` avant la mise à jour. La variable d'environnement du dossier
école est maintenant `HELIX_SCHOOL_PATH` : l'ancienne n'est plus lue.
La synchro tourne toutes les 15 à 30 min. L'ancienne clé `interval_hours` est
ignorée (elle ne casse pas le chargement). Le réglage se change à chaud depuis
Réglages, ou par `PUT /api/settings {"sync_interval_minutes": 20}`. Changement à
faire **sur le serveur**.

## Mise à jour (depuis le serveur, pas le PC)

Automatique : chaque nuit à 04:00, `helix-update.timer` installe le dernier
tag `v*` **signé** (`/usr/local/lib/helix/self-update.sh`, copie de
`scripts/self-update.sh`), avec retour en arrière si le service ne répond plus.
Un commit sur `main` ne suffit plus : sans tag signé par une clé de
`/etc/helix/allowed_signers`, rien n'est compilé ni exécuté.
Journal : `journalctl -u helix-update`.

Mise en place, une fois :

```bash
# PC : clé SSH de signature (sans la clé privée sur le serveur)
git config --global gpg.format ssh
git config --global user.signingkey ~/.ssh/id_ed25519.pub
# PC : copier la clé publique sur CT 101 (jamais la privée)
scp ~/.ssh/id_ed25519.pub root@<IP CT 101>:/root/helix_deploy.pub
# CT 101 (root) : la clé publique autorisée, hors du dépôt
install -d -m755 /etc/helix
echo "helix-deploy $(cat /root/helix_deploy.pub)" > /etc/helix/allowed_signers
rm /root/helix_deploy.pub
# puis réinstaller une fois pour copier le script et la nouvelle unité
cd /root/helix && ./scripts/install.sh system
```

Ordre : `allowed_signers` doit être en place. Le premier tag `v*` signé peut être
poussé avant ou après la fusion sur `main` (commande « Publier une version »
ci-dessous). Tant qu'il n'existe pas, la mise à jour de nuit n'installe rien et
écrit un avis dans le journal. Si l'historique est réécrit, poser le tag seulement
après la réécriture : elle fait perdre les signatures des tags.

Publier une version (PC) : `git tag -s v0.4.0 -m v0.4.0 origin/main && git push origin v0.4.0`.

Sauvegarde
quotidienne : `helix-backup.timer` (même disque : ne protège pas d'une panne).
Les paquets Debian restent à mettre à jour à la main. Mise à jour manuelle :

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

- Moodle école et Outlook : ICS (lecture seule, rafraîchies par le serveur).
- Teams, mails, SharePoint : hors périmètre tant que Microsoft Graph n'est pas
  autorisé (voir `docs/OUTLOOK.md`).
- Obsidian : aujourd'hui un dossier local sur le PC. Il ne peut pas être lu
  par le serveur sans synchro (voir `docs/OUTLOOK.md` ou le plan agents).
