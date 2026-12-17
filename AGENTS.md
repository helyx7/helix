# AGENTS.md — travailler sur Helvyx

Ce fichier est le point d'entrée pour toute personne (ou agent IA) qui reprend
le dépôt. Il dit quoi faire, où le faire, et ce qu'il ne faut pas casser.

## En 30 secondes

Helvyx est un hub personnel auto-hébergé : il aspire Outlook, Teams, SharePoint,
Moodle et un vault Obsidian, puis expose un tableau de bord web/PWA, un
calendrier, des documents annotables, des notes et des notifications.

- **Backend** : Rust 2024, axum 0.8, SQLite via sqlx (WAL), tokio.
- **Frontend actuel** : shell HTML (`crates/server/src/dashboard.html`), CSS/JS
  séparés dans `crates/server/assets/`, intégrés dans le binaire Rust.
  PWA Android/iOS installable ; APK natif pas encore construit.
- **Cible** : déployé sur Proxmox VE (un portable allumé en continu), conteneur
  LXC Debian 13 (CT `<CT>`), service système (`./scripts/install.sh system`,
  `/usr/local/bin/helvyx`, `helvyx.service`, `/srv/helvyx`). HTTPS par
  `tailscale serve` sur l'hôte Proxmox (`https://<machine>.<tailnet>.ts.net`), pas
  de WireGuard pour l'instant. Le Raspberry Pi 4 reste l'alternative documentée
  (`docs/exploitation/HARDWARE.md`). Mise à jour : snapshot du CT, `git pull`,
  `./scripts/install.sh system`, `systemctl restart helvyx` (voir `MAP.md`).
- **Design** : `.claude/skills/impeccable/` est un skill de design local,
  exclu de Git (`.git/info/exclude`) ; ne pas le committer.
- **Langue** : interface et messages d'erreur en français ; code et identifiants
  en anglais.

## Commandes

```bash
cargo check --workspace --all-targets     # doit rester silencieux
cargo test --workspace                    # tests unitaires
cargo run -p helvyx-cli -- --help
cargo run -p helvyx-cli -- serve           # http://127.0.0.1:8787
cargo run -p helvyx-cli -- doctor          # checklist prêt / à vérifier / manquant
cargo run -p helvyx-cli -- connect         # URL + ntfy + QR code téléphone
cargo run -p helvyx-cli -- source kinds    # kinds supportés
cargo run -p helvyx-cli -- notify test     # notification de test (ntfy + bureau)
cargo run -p helvyx-cli -- notify digest   # envoie le résumé du jour maintenant
cargo run -p helvyx-cli -- notify history  # 20 dernières notifications
./scripts/install.sh                      # installe et démarre le service
./scripts/update.sh                       # pull + build + réinstalle + restart
./scripts/backup.sh                       # snapshot SQLite + blobs

# raccourcis npm (le backend reste Rust, aucune dépendance npm)
npm run helvyx                             # dev sur http://helvyx.localhost:8790
npm start                                 # service installé (port de config.toml)
npm run open                              # alias helvyx.localhost dans le navigateur
npm run doctor                            # ce qui manque
```

Test manuel de bout en bout (sans toucher aux vraies données) :

```bash
export HELVYX_CONFIG=/tmp/helvyx-test/config.toml
export HELVYX_DATA_DIR=/tmp/helvyx-test/data
printf '%s\n' smoke-test-1234 | cargo run -p helvyx-cli -- user add admin --password-stdin
cargo run -p helvyx-cli -- source add-local "Notes" /tmp/helvyx-test/notes
cargo run -p helvyx-cli -- sync
cargo run -p helvyx-cli -- serve --port 8799
# puis : /healthz, POST /api/login, /api/dashboard, /api/documents/1/file
```

## Carte du dépôt

| Chemin | Rôle |
|---|---|
| `crates/core` | config TOML + env, pool SQLite + migrations, modèles, auth argon2, parseur ICS |
| `crates/core/migrations/` | schéma versionné. **Jamais modifier un fichier déjà appliqué.** |
| `crates/ingest` | moteur de synchro (dédup, blobs, catégories, runs) |
| `crates/ingest/src/sources/` | **un fichier par type de source** + registre |
| `crates/notify` | envoi ntfy (JSON, boutons, jeton) + bureau + heures calmes |
| `crates/ingest/src/reminders.rs` | rappels, digest, rappels d'événements, dispatcher, dédup, réessais |
| `crates/ingest/src/scheduler.rs` | boucle de synchro automatique (lit le réglage `sync` toutes les 30 s) |
| `crates/core/src/recurrence.rs` | répétition des tâches (JSON) et sous-ensemble RRULE des événements |
| `crates/server/src/tasks.rs`, `events.rs` | API tâches et événements |
| `crates/server` | API axum, auth de session, SSE, export ICS, shell PWA |
| `crates/server/assets` | CSS, JavaScript, manifeste, service worker et icônes PWA |
| `crates/cli` | binaire `helvyx` (serve, user, source, sync, doctor) |
| `deploy/` | unité systemd, Caddyfile, modèle WireGuard |
| `docs/` | architecture, ajout de source, décisions, matériel, accès distant |
| `web/` | réservé à la future PWA SvelteKit |

## Invariants

1. **Aucun secret dans Git, dans le chat ou dans un fichier non ignoré.** Les
   tokens Microsoft iront dans la table `secrets` ou un fichier `chmod 600`.
2. **Migrations append-only** : on ajoute `0002_*.sql`, on ne réécrit pas
   `0001_init.sql` (sqlx vérifie les checksums).
3. **Une source ne touche jamais SQL.** Elle produit des `IncomingItem` ;
   seul `Engine` écrit en base. C'est ce qui rend l'ajout de source sûr.
4. **Dédup** : `(source_id, external_id)` identifie un élément ;
   `content_hash` décide s'il faut le mettre à jour. Un fetch idempotent doit
   produire `inchangés=N`, pas `mis à jour=N`.
5. **Tout ce qui vient d'Internet est non fiable** : timeouts sur les requêtes,
   taille de fichier bornée, pas d'exécution de contenu téléchargé.
6. **L'API reste derrière l'auth** sauf `/`, `/healthz`, `/api/login`, le flux
   ICS à token et `POST /api/notifications/action` (jeton à usage unique,
   limité à 30 requêtes/min). Ne pas exposer `8787` publiquement.
7. **Les erreurs utilisateur sont en français**, les erreurs internes sont
   loguées et renvoyées génériquement (`AppError::internal`).
8. **L'environnement est éphémère** : `HELVYX_PORT`, `HELVYX_BASE_URL` et
   `HELVYX_DATA_DIR` ne sont jamais réécrits dans `config.toml`. Un serveur de
   dev (`npm run helvyx`, port 8790) ne doit pas déplacer le service (8788).

## Ajouter une source

La procédure complète, avec exemple compilable, est dans
[`docs/guides/ADDING-A-SOURCE.md`](docs/guides/ADDING-A-SOURCE.md). Résumé :

1. `crates/ingest/src/sources/<kind>.rs` : un struct de config + une impl de
   `SourceFetcher`.
2. `crates/ingest/src/sources/mod.rs` : `mod`, `pub use`, une ligne dans
   `KINDS`, un bras dans `fetcher()`.
3. `crates/cli/src/main.rs` : une sous-commande `source add-<kind>` (optionnel
   mais recommandé).
4. Un test (parseur ou fixture), puis `cargo test --workspace`.
5. `docs/comprendre/ARCHITECTURE.md` si le flux change, `docs/guides/ADDING-A-SOURCE.md` si la
   recette change.

## État réel (à tenir à jour)

Fait : config, schéma, auth, ICS, ingestion dossier local + ICS, dédup, blobs,
catégories par règles, API complète, export ICS, PWA Today-first
(desktop/Android, shell fixe, thème rouge/noir), cycle de tâches (créer,
décider en retard, reporter, terminer, retirer sans effacer la source), ntfy,
rappel push au verrouillage pour les échéances dépassées, écran hors ligne,
tests,
checklist de préparation (`helvyx doctor`, `/api/readiness`), scripts
install/update/backup/first-run, guide Android, PWA installable (manifeste,
icônes, service worker), rappels 7/3/1 avec heures calmes, notifications
ntfy enrichies (JSON, priorité 3→5 selon l'urgence, tags, lien `?task=<id>`,
boutons « Terminer / +1 h / Demain 8h » à jeton unique), jeton
ntfy optionnel, digest quotidien groupé, dédup qui survit aux redémarrages,
réessais, historique (`GET /api/notifications`), réglages à chaud
(`/api/notifications/settings`), `helvyx notify test|digest|history`.

Sources depuis l'app web : Réglages → Sources (ajouter un calendrier ICS ou
un dossier, synchroniser, activer/désactiver, retirer avec confirmation) et
état vide sur Aujourd'hui. API `GET/POST /api/sources`, `PATCH/DELETE
/api/sources/{id}`, `POST /api/sources/{id}/sync`, `POST /api/sync`,
`GET /api/sources/folders`. Les URL ICS (qui contiennent un jeton) restent
dans `sources.config` : jamais renvoyées (seulement `hôte/…`), masquées dans
les erreurs et les logs, plus copiées dans `items.url`. Dossiers ajoutables
depuis le web seulement sous `[sources] local_roots` (le CLI n'est pas limité).

Synchro automatique réglable (`GET/PUT /api/sync/settings` : toutes les N
minutes, 15 min à 7 jours, ou chaque jour à HH:MM ; 15 min par défaut, `[sync] interval_minutes`),
`next_sync_at` dans `/api/sources` et `/api/dashboard`. Tâches complètes
(description Markdown, échéance date ou date+heure, priorité 0–3, catégorie,
étiquettes, liste de contrôle ordonnée, répétition quotidienne/hebdo/mensuelle
(depuis l'échéance ou depuis la date de fin, jour du mois ancré) avec
création de l'occurrence suivante, reports rapides (`snooze` : 1 h, ce soir
18:00, demain 08:00, lundi 08:00), réouverture (`reopen`), durée estimée, lien vers un
événement, filtres/tri/recherche, suppression des tâches manuelles
seulement). Événements manuels (CRUD, journée entière, RRULE simple
FREQ/INTERVAL/BYDAY/COUNT/UNTIL, couleur, rappel N min avant → notification
`event`), événements synchronisés en lecture seule avec masquage, note,
rappel et couleur locaux ; séries développées dans `GET /api/events` ;
événements manuels inclus dans le flux ICS exporté (masqués exclus).

Pas encore fait : ingestion Microsoft Graph, kind `obsidian` dédié (frontmatter,
wikilinks, tâches), export Obsidian, APK Android natif, PWA SvelteKit,
sauvegardes hors site automatiques, préférences de notification par
catégorie.

## Pièges connus

- `notify-send` ne marche pas depuis un service système (pas de bus de session).
  Sur le Pi / LXC : `desktop = false`, ntfy uniquement ; le PC reçoit via un
  abonné ntfy (champs JSON `title`, `message`, `priority`, `click`).
- Heures calmes et digest suivent `calendar.timezone`, pas l'horloge du
  conteneur (souvent UTC).
- Les liens de notification `/?task=<id>` et `/?view=today` doivent rester
  gérés par le front.
- Boutons ntfy (`ntfy_actions`, actifs par défaut) : leurs jetons passent par
  le serveur ntfy. Sur `ntfy.sh` public sans `ntfy_token`, quiconque connaît
  le sujet peut les lire ; `helvyx doctor` l'affiche en `!`. Le sujet doit rester
  secret et `/api/notifications/action` ne doit jamais être public (tailnet
  Tailscale uniquement, pas de Funnel).
- Une notification restée `sending` après un crash est marquée `failed`
  (« interrompu avant envoi ») au démarrage, jamais renvoyée automatiquement.
- SQLite sur microSD = usure et corruption. Base + blobs sur le disque USB.
- Une PWA ne s'installe qu'en HTTPS : `tailscale serve` ou Caddy, jamais
  `http://192.168.x.x`.
- Le tenant scolaire peut refuser l'enregistrement d'app Microsoft Graph et le
  consentement admin. Le plan B est le flux ICS + liens de synchronisation
  SharePoint, déjà supporté pour ICS.
- `gh` doit être authentifié sur **helyx7**, pas sur un autre compte GitHub dont la
  clé SSH est présente sur cette machine.
- Le port 8787 peut déjà être pris par un autre projet (un simple
  `python3 -m http.server`). `scripts/install.sh` le détecte et refuse de
  démarrer ; changer `server.port` et `server.base_url` dans `config.toml`.
- Ajouter un dossier depuis l'app web exige `[sources] local_roots = ["/srv/helvyx/vault"]`
  dans `config.toml` (chemins résolus, liens symboliques compris : impossible
  d'en sortir). Sans cette ligne, seul le CLI peut ajouter un dossier.
- `source add-ics` refuse maintenant `http://` : seuls `https://` et
  `webcal://` sont acceptés (le jeton du flux ne doit pas circuler en clair).
- Anti-SSRF : un flux ICS vers une adresse privée (127.x, 10.x, 192.168.x,
  Tailscale 100.64/10, IPv6 locales) ou un nom local (`localhost`, `*.lan`,
  `*.local`, `*.internal`, `*.home.arpa`, nom sans point) est refusé, à l'ajout
  comme au téléchargement (résolveur DNS filtrant). Redirections : même hôte
  seulement, 3 au plus, jamais https vers http. Pour un agenda sur le réseau
  local : `[sources] allow_private_ics = true`.
- Une seule synchro à la fois, même entre processus : verrou dans `Engine`
  + verrou fichier `<data_dir>/sync.lock` (libéré par l'OS si le processus
  meurt). `helvyx sync` attend la fin de la synchro du service ; l'API répond
  409 « déjà en cours ». MSRV 1.89 (`File::try_lock`).
- Tâches : `origin = 'source'` (créées par une source) ne se suppriment pas,
  on les « retire » (dismiss), sinon le moteur les recréerait. Les champs
  locaux d'un événement synchronisé (`hidden`, `note`, `reminder_minutes`,
  `color`) ne sont jamais écrasés par la synchro.
- Reporter une tâche (`snooze`, boutons ntfy « +1 h » / « Demain 8h »,
  `reschedule`) la **détache de sa source** (`managed_by_source = 0`) : sinon
  la synchro suivante remettrait la date de la source. Titre et date ne
  suivent plus la source ensuite ; « Rouvrir » une tâche terminée la
  rattache si l'élément source existe encore.
- Clé de dédup « en retard » : `task:<id>:<AAAA-MM-JJTHH:MM:SS+00:00>:overdue`
  (`overdue_key()`), reprise à l'identique en SQL par la migration 0008.
- Événements journée entière : l'API reçoit une date de fin **incluse**,
  la base stocke une fin **exclusive** (minuit suivant), comme iCalendar.
- `helvyx user add` demande le mot de passe en saisie invisible (deux fois). Il
  n'existe aucune variable d'environnement pour le mot de passe. Pour un script :
  `--password-stdin` (lit la première ligne de l'entrée standard). Ne jamais le
  passer en argument sur une machine partagée.

- Corbeille : `DELETE` d'une tâche ou d'un événement les met à la corbeille
  (`trashed_at`), purgée par le planificateur après `trash_days` (30 par défaut,
  réglable via `/api/defaults`). Tâches retirées et terminées sortent des listes
  après leur délai (`retired_task_days` 3 jours, `done_task_days` 1 jour), les événements passés
  non décidés sont archivés après `past_event_days` (jamais supprimés). « Supprimer pour de bon »
  efface les lignes manuelles ; une ligne synchronisée garde une pierre
  tombale (`purged = 1`) sinon la synchro la recréerait. La synchro n'écrit
  jamais `trashed_at`, `decided_at`, `archived`, `purged`, `hidden`. Règles
  dans `crates/core/src/trash.rs`.

## Definition of done

- `cargo check --workspace --all-targets` sans avertissement.
- `cargo test --workspace` vert.
- Test manuel du chemin touché (sync, API ou UI).
- Docs mises à jour si le comportement change.
- Commit en français ou anglais, au présent, une idée par commit.
