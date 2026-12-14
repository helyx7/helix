# Helix — serveur unique (Proxmox, CT `<CT>`)

Helix tourne **uniquement** sur le conteneur LXC `<CT>` `helix` du serveur Proxmox
(dépôt privé du serveur). Le PC portable ne fait **plus**
tourner Helix : pas de service, pas de synchro, pas de base locale active.

## Qui fait quoi

| Élément | Où | Rôle |
|---|---|---|
| Base SQLite, blobs, config | CT `<CT>` : `/srv/helix` | source de vérité |
| Service `helix.service` | CT `<CT>` (système) | serveur web, synchro, rappels |
| Synchro ICS (Outlook, Moodle) | CT `<CT>` | tourne sur le serveur, jamais sur le PC |
| Notifications ntfy | CT `<CT>` → ntfy.sh → téléphone | voir [NTFY.md](NTFY.md) |
| Accès HTTPS | `tailscale serve` sur l'hôte `<hôte>` → `<IP du conteneur>:8787` | URL unique : `https://<machine>.<tailnet>.ts.net` |
| Appareils (PC, téléphone) | navigateur / PWA | **clients seulement**, aucune donnée stockée |

Le PC et le téléphone ouvrent `https://<machine>.<tailnet>.ts.net`. Quand le PC est
éteint, les autres appareils fonctionnent quand même, tant que le serveur est
allumé et connecté à Tailscale.

## Ce qui a été arrêté sur le PC portable

```bash
systemctl --user disable --now helix.service   # fait le 2026-12-01
```

L'ancienne base locale reste dans `~/.local/share/helix` (non supprimée).
Ne la lance plus : elle est périmée et deux synchros divergeraient.

## Droits sur /srv/helix

`/srv/helix` appartient à **root** (755). Le hub (`helix`) ne peut écrire que dans
`/srv/helix/data` (base, blobs, sauvegardes) et dans `/srv/helix/config.toml`, qui
reste à son nom parce qu'il le réécrit. Il ne peut donc pas remplacer les autres
fichiers ou dossiers du CT (`secrets/`, `davmail/`) ni y mettre un lien. Les
identifiants restic sont dans `/etc/helix` (root), pas ici.

`scripts/install.sh system` applique ces droits, y compris sur une installation
existante : il remet le propriétaire de `/srv/helix` à root et laisse le contenu en
place. Si `config.toml` manque, il le crée à `helix`, pour que le premier lancement
puisse l'écrire.

## Déplacer les jetons hors de config.toml (#33)

Deux secrets ne doivent plus vivre dans `config.toml` : le jeton ntfy
(`notifications.ntfy_token`) et le jeton de l'URL ICS (`calendar.token`). Helix lit
chacun, par ordre de priorité : variable d'environnement, fichier de
`/srv/helix/secrets/`, puis (ancien mode, toujours accepté) `config.toml`. Tant qu'un
jeton reste dans `config.toml`, Helix l'utilise et écrit un avertissement dans le
journal, sans jamais afficher la valeur ; `helix doctor` montre « Jetons hors de
config.toml : non ».

| Secret | Fichier (root:helix, 640) | Variable | Script |
|---|---|---|---|
| jeton ntfy | `/srv/helix/secrets/ntfy.env` | `HELIX_NTFY_TOKEN` | `scripts/ntfy-token.sh` |
| jeton ICS | `/srv/helix/secrets/calendar.env` | `HELIX_CALENDAR_TOKEN` | `scripts/calendar-token.sh` |

Le service charge les deux fichiers (`EnvironmentFile`), et les commandes lancées à la
main (`helix doctor`, `helix connect`) les lisent aussi. Le service ne les écrit jamais :
seuls les scripts, lancés en root, le font. Aucune valeur n'est affichée.

À faire une fois, dans le CT `<CT>` (`pct enter <CT>` depuis Proxmox), en root :

```bash
cd /root/helix               # le dépôt cloné sur le CT
git pull --ff-only
./scripts/update.sh          # (ou ./scripts/install.sh system) remet les droits (config.toml 640, data/ 750, secrets/ 750)
./scripts/calendar-token.sh status
./scripts/calendar-token.sh migrate   # jeton ICS : config.toml → secrets/calendar.env, restart
./scripts/ntfy-token.sh migrate       # jeton ntfy : config.toml → secrets/ntfy.env, restart
```

Si le jeton ntfy n'est pas encore dans `config.toml` (installation neuve), utilise
`./scripts/ntfy-token.sh set` (saisie masquée) à la place de `migrate`. Les deux
écritures sont atomiques : fichier temporaire à côté de la cible, puis renommage.
Aucun éditeur à la main sur `config.toml`. Vérifie :

```bash
runuser -u helix -- env HELIX_CONFIG=/srv/helix/config.toml HELIX_DATA_DIR=/srv/helix/data helix doctor
# attendu : « Jetons hors de config.toml : oui »
stat -c '%U:%G %a %n' /srv/helix/config.toml /srv/helix/data /srv/helix/secrets /srv/helix/secrets/*
# attendu : helix:helix 640 config.toml, helix:helix 750 data, root:helix 750 secrets, root:helix 640 *.env
```

**Révoquer l'URL ICS** (le lien fuit, ou tu changes d'appareil) :
`./scripts/calendar-token.sh rotate`, puis lis la nouvelle adresse avec `helix connect`
et réabonne les calendriers. L'ancienne adresse répond 404 aussitôt.

L'URL ICS (avec le jeton) n'est affichée que par `helix connect` et par Réglages › Agenda,
pour le propriétaire connecté. Elle n'est jamais écrite dans les journaux : le chemin
`/cal/<jeton>/…` y est masqué (`/cal/***/…`), dans le journal de Helix comme dans
le journal d'accès Caddy (`deploy/Caddyfile`).

Si un fichier de secrets existe mais est illisible ou vide, Helix journalise une erreur
(sans valeur) et **ne génère aucun jeton** : `config.toml` reste inchangé. Corrige les
droits ou le contenu du fichier, puis relance `update.sh`.

Les sauvegardes locales (`backup.sh`) copient `config.toml` mais pas `secrets/`. La copie
hors site (`offsite.sh`, root, chiffrée par restic) inclut `secrets/`. Garde quand même une
copie des deux fichiers `.env` dans ton gestionnaire de mots de passe.

## Configuration attendue sur CT `<CT>` (`/srv/helix/config.toml`)

```toml
[server]
bind = "0.0.0.0"
port = 8787
base_url = "https://<machine>.<tailnet>.ts.net"   # l'URL publiée par tailscale serve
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

La compilation ne tourne pas en root : elle part d'une copie du tag, sous le
compte `helix-build` (sans droits, dossier `/var/lib/helix-build`, créé par
`install.sh system`). Une fois, dans le conteneur, installer la toolchain Rust de ce
compte :

```bash
runuser -u helix-build -- env HOME=/var/lib/helix-build CARGO_HOME=/var/lib/helix-build/cargo RUSTUP_HOME=/var/lib/helix-build/rustup sh -c 'curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal'
```

Root vérifie la signature du tag, copie le binaire compilé et le installe.
Prérequis sur le CT `<CT>` : `fs.protected_hardlinks = 1` (sysctl, par exemple dans
`/etc/sysctl.d/90-helix.conf`). Sans lui, le compte de build pourrait lier un
fichier lisible par root dans son dossier ; le script avertit si la valeur est 0.

Mise en place, une fois :

```bash
# PC : clé SSH de signature (sans la clé privée sur le serveur)
git config --global gpg.format ssh
git config --global user.signingkey ~/.ssh/id_ed25519.pub
# PC : copier la clé publique sur CT `<CT>` (jamais la privée)
scp ~/.ssh/id_ed25519.pub root@<IP du conteneur>:/root/helix_deploy.pub
# CT `<CT>` (root) : la clé publique autorisée, hors du dépôt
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
quotidienne : `helix-backup.timer` lance `helix-backup.service` (copie locale, même
disque : ne protège pas d'une panne). Si elle réussit, elle lance
`helix-offsite.service` : copie chiffrée hors site par restic (voir « Sauvegarde hors site »).
Les paquets Debian restent à mettre à jour à la main. Mise à jour manuelle :

```bash
pct enter <CT>                                  # sur l'hôte `<hôte>`
pct snapshot <CT> avant-maj                     # toujours avant une mise à jour
cd /root/helix && git pull && ./scripts/install.sh system
systemctl restart helix
helix doctor
```

## Sauvegarde hors site (restic)

Deux services, pour que le hub ne puisse pas effacer la copie hors site :

- `helix-backup.service` (utilisateur `helix`, celui du hub) fait la copie locale
  (`scripts/backup.sh`). Il ne voit jamais les identifiants restic.
- `helix-offsite.service` (root) part seulement si la copie locale a réussi
  (`OnSuccess=`). Il est le seul à lire `/etc/helix/restic.env` et lance
  `scripts/offsite.sh`. Cette copie inclut `/srv/helix/secrets` (les jetons, chiffrés
  par restic) ; la copie locale `backup.sh` ne les inclut pas. Le hub (`helix`) ne peut donc ni lire le mot de passe
  restic ni supprimer les snapshots.

Sans configuration, `helix-offsite.service` garde la copie locale et le dit dans
le journal (il ne tombe pas en échec).

### Cibles possibles

| Cible | `RESTIC_REPOSITORY` | Remarque |
|---|---|---|
| Stockage WebDAV | `rclone:<remote>:helix` | rclone configuré dans `/etc/helix/rclone.conf` |
| Disque USB branché sur l'hôte | `/mnt/usb/restic` | à monter dans le conteneur `<CT>` (point de montage) |
| Autre machine | `sftp:utilisateur@hôte:/chemin` | clé SSH dédiée, hors du dépôt |

**Recommandé : dépôt en ajout seul (append-only).** Un dépôt où l'écrivain ne peut
que créer des snapshots limite les dégâts si le CT est compromis : personne ne peut
effacer l'historique depuis le CT. Exemple avec `rest-server --append-only` (cible
`rest:https://…`). Dans ce cas la rétention ne peut pas tourner depuis le CT :
mettre `HELIX_OFFSITE_PRUNE=no` dans `restic.env`, puis faire `restic forget --prune`
depuis une autre machine, avec des identifiants séparés et qui ne sont pas sur le CT.
Sans cette séparation, la rétention `forget --prune` du CT peut effacer les snapshots.

### Mise en place (une fois, sur le CT `<CT>`, root)

Si la cible est le disque USB branché sur l'hôte Proxmox : le monter dans le CT
(point de montage `mp0` sur `/mnt/usb` côté Proxmox), puis donner l'écriture au
service — `ProtectSystem=strict` le rend lecture seule dans le namespace de
l'unité. Le drop-in `deploy/helix-offsite.service.d/usb-readwrite.conf`
(`ReadWritePaths=-/mnt/usb`) est installé par `scripts/install.sh` (mode system) ;
après une modification, refaire `scripts/install.sh` puis `systemctl daemon-reload`.

```bash
apt install restic rclone                       # CT Debian 13
install -m 600 -o root -g root /dev/null /etc/helix/restic.env
nano /etc/helix/restic.env              # remplir le modèle ci-dessous
```

Modèle (valeurs à remplir à la main, jamais dans Git ni dans le chat) :

```bash
# /etc/helix/restic.env : root 600 (jamais dans /srv/helix : le hub en est propriétaire)
RESTIC_REPOSITORY=<cible, voir le tableau>
RESTIC_PASSWORD=<mot de passe du dépôt, gardé aussi dans un gestionnaire de mots de passe>
# RCLONE_CONFIG=/etc/helix/rclone.conf   # seulement pour une cible rclone
# HELIX_OFFSITE_PRUNE=no                          # dépôt en ajout seul : pas de rétention ici
```

Créer le dépôt une seule fois (sans cela, la première sauvegarde échoue) :

```bash
set -a; . /etc/helix/restic.env; set +a
restic init
systemctl start helix-backup.service           # sauvegarde locale puis copie hors site
journalctl -u helix-backup -u helix-offsite -n 40 --no-pager
cat /var/lib/helix-backup/status.json          # résultat de la sauvegarde locale
cat /var/lib/helix-backup/offsite.json         # résultat de la copie hors site
```

Contenu sauvegardé : `data/backups` (copies SQLite et blobs), `config.toml`,
`/srv/helix/davmail` s'il existe (config et jeton DavMail), `/srv/helix/vault`
(cours et notes du PC) et `/srv/helix/data/documents` (documents uploadés) s'ils
existent — ces deux derniers n'ont pas de copie locale, la copie hors site est la
seule. Rétention : 7 jours
quotidiens, 4 semaines hebdomadaires (`restic forget --prune`), sauf avec
`HELIX_OFFSITE_PRUNE=no` (voir la recommandation ci-dessus). Si restic échoue,
`helix-offsite.service` échoue et l'alerte ntfy part.

Lancer la copie hors site seule (après une sauvegarde locale récente) :
`systemctl start helix-offsite.service`.

### Restauration complète

À faire sur un CT vide ou après une panne. Vérifier d'abord la sauvegarde
(`restic snapshots`, `restic check`).

```bash
systemctl stop helix                                       # 1. arrêter le service
set -a; . /etc/helix/restic.env; set +a
mkdir -p /var/tmp/helix-restore
restic restore latest --target /var/tmp/helix-restore      # 2. récupérer le dernier snapshot
R=/var/tmp/helix-restore/srv/helix
ls -1t $R/data/backups/helix-*.db | head -1                # le plus récent

# 3. remettre la base, les blobs et la config à leur place (garder l'existant)
# La base tourne en WAL : les fichiers -wal et -shm de l'ancienne base ne doivent
# pas être rejoués sur la base restaurée. Les mettre de côté avec la base.
for f in helix.db helix.db-wal helix.db-shm; do
  mv /srv/helix/data/$f /srv/helix/data/$f.avant-restauration 2>/dev/null || true
done
cp "$(ls -1t $R/data/backups/helix-*.db | head -1)" /srv/helix/data/helix.db
tar -C /srv/helix/data -xzf "$(ls -1t $R/data/backups/blobs-*.tar.gz | head -1)"
cp $R/config.toml /srv/helix/config.toml
[ -d $R/davmail ] && cp -a $R/davmail /srv/helix/
[ -d $R/vault ] && cp -a $R/vault /srv/helix/
[ -d $R/data/documents ] && cp -a $R/data/documents /srv/helix/data/

chown -R helix:helix /srv/helix/data /srv/helix/vault /srv/helix/config.toml
chmod 600 /srv/helix/config.toml /srv/helix/data/helix.db
systemctl start helix                                      # 4. redémarrer
sudo -u helix env HELIX_CONFIG=/srv/helix/config.toml HELIX_DATA_DIR=/srv/helix/data \
  /usr/local/bin/helix doctor                              # 5. vérifier
rm -rf /var/tmp/helix-restore                              # 6. nettoyer
```

Contrôle attendu : `helix doctor` sans `!` sur la base et les sources, puis
`curl -fsS https://<machine>.<tailnet>.ts.net/healthz`. Après une restauration, les
sources ICS se resynchronisent d'elles-mêmes ; les tâches saisies depuis la
dernière sauvegarde sont perdues (la sauvegarde est quotidienne).


## Vérifications

```bash
curl -fsS https://<machine>.<tailnet>.ts.net/healthz      # {"ok":true,"service":"helix"}
pct exec <CT> -- systemctl is-active helix           # active
pct exec <CT> -- /usr/local/bin/helix doctor | tail -20
```

## Sources (état attendu)

- Moodle école et Outlook : ICS (lecture seule, rafraîchies par le serveur).
- Teams, mails, SharePoint : hors périmètre tant que Microsoft Graph n'est pas
  autorisé (voir `docs/OUTLOOK.md`).
- Obsidian : aujourd'hui un dossier local sur le PC. Il ne peut pas être lu
  par le serveur sans synchro (voir `docs/OUTLOOK.md` ou le plan agents).

## Accès lecture seule pour un agent IA (#6)

Un agent (Claude Code, un outil d'analyse…) peut lire toutes les données de
Helix, mais ne peut rien modifier. Il utilise un jeton dédié, pas ton mot de passe.

1. Sur le serveur, génère le jeton (affiché une seule fois) :
   ```bash
   helix agent token
   ```
2. Donne-le à l'agent sous forme d'en-tête, ou dans une variable d'environnement
   qu'il lit (ne le colle jamais dans Git ni dans une note) :
   ```bash
   curl -H "Authorization: Bearer $HELIX_AGENT_TOKEN" http://127.0.0.1:8787/api/dashboard
   ```
3. Pour couper l'accès : `helix agent revoke`. Le jeton renvoie alors 401.

Règles : GET et HEAD seulement ; toute autre méthode renvoie 403. Un nouveau
`helix agent token` remplace l'ancien. Seul le hachage SHA-256 est stocké, et le
jeton n'est jamais écrit dans les journaux.
