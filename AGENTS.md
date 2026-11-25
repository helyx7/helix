# AGENTS.md — travailler sur Helix

Ce fichier est le point d'entrée pour toute personne (ou agent IA) qui reprend
le dépôt. Il dit quoi faire, où le faire, et ce qu'il ne faut pas casser.

## En 30 secondes

Helix est un hub personnel auto-hébergé : il aspire Outlook, Teams, SharePoint,
Moodle et un vault Obsidian, puis expose un tableau de bord web/PWA, un
calendrier, des documents annotables, des notes et des notifications.

- **Backend** : Rust 2024, axum 0.8, SQLite via sqlx (WAL), tokio.
- **Frontend actuel** : shell HTML (`crates/server/src/dashboard.html`), CSS/JS
  séparés dans `crates/server/assets/`, intégrés dans le binaire Rust.
  PWA Android/iOS installable ; APK natif pas encore construit.
- **Cible** : Raspberry Pi 4 8 Go, Debian, WireGuard + Tailscale, Caddy.
- **Langue** : interface et messages d'erreur en français ; code et identifiants
  en anglais.

## Commandes

```bash
cargo check --workspace --all-targets     # doit rester silencieux
cargo test --workspace                    # tests unitaires
cargo run -p helix-cli -- --help
cargo run -p helix-cli -- serve           # http://127.0.0.1:8787
cargo run -p helix-cli -- doctor          # checklist prêt / à vérifier / manquant
cargo run -p helix-cli -- connect         # URL + ntfy + QR code téléphone
cargo run -p helix-cli -- source kinds    # kinds supportés
./scripts/install.sh                      # installe et démarre le service
./scripts/update.sh                       # pull + build + réinstalle + restart
./scripts/backup.sh                       # snapshot SQLite + blobs

# raccourcis npm (le backend reste Rust, aucune dépendance npm)
npm run helix                             # dev sur http://helix.localhost:8790
npm start                                 # service installé (port de config.toml)
npm run open                              # alias helix.localhost dans le navigateur
npm run doctor                            # ce qui manque
```

Test manuel de bout en bout (sans toucher aux vraies données) :

```bash
export HELIX_CONFIG=/tmp/helix-test/config.toml
export HELIX_DATA_DIR=/tmp/helix-test/data
export HELIX_PASSWORD=smoke-test-1234
cargo run -p helix-cli -- user add aidan
cargo run -p helix-cli -- source add-local "Notes" /tmp/helix-test/notes
cargo run -p helix-cli -- sync
cargo run -p helix-cli -- serve --port 8799
# puis : /healthz, POST /api/login, /api/dashboard, /api/documents/1/file
```

## Carte du dépôt

| Chemin | Rôle |
|---|---|
| `crates/core` | config TOML + env, pool SQLite + migrations, modèles, auth argon2, parseur ICS |
| `crates/core/migrations/` | schéma versionné. **Jamais modifier un fichier déjà appliqué.** |
| `crates/ingest` | moteur de synchro (dédup, blobs, catégories, runs) |
| `crates/ingest/src/sources/` | **un fichier par type de source** + registre |
| `crates/notify` | ntfy + notifications bureau + heures calmes |
| `crates/server` | API axum, auth de session, SSE, export ICS, shell PWA |
| `crates/server/assets` | CSS, JavaScript, manifeste, service worker et icônes PWA |
| `crates/cli` | binaire `helix` (serve, user, source, sync, doctor) |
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
6. **L'API reste derrière l'auth** sauf `/`, `/healthz`, `/api/login` et le flux
   ICS à token. Ne pas exposer `8787` publiquement.
7. **Les erreurs utilisateur sont en français**, les erreurs internes sont
   loguées et renvoyées génériquement (`AppError::internal`).
8. **L'environnement est éphémère** : `HELIX_PORT`, `HELIX_BASE_URL` et
   `HELIX_DATA_DIR` ne sont jamais réécrits dans `config.toml`. Un serveur de
   dev (`npm run helix`, port 8790) ne doit pas déplacer le service (8788).

## Ajouter une source

La procédure complète, avec exemple compilable, est dans
[`docs/ADDING-A-SOURCE.md`](docs/ADDING-A-SOURCE.md). Résumé :

1. `crates/ingest/src/sources/<kind>.rs` : un struct de config + une impl de
   `SourceFetcher`.
2. `crates/ingest/src/sources/mod.rs` : `mod`, `pub use`, une ligne dans
   `KINDS`, un bras dans `fetcher()`.
3. `crates/cli/src/main.rs` : une sous-commande `source add-<kind>` (optionnel
   mais recommandé).
4. Un test (parseur ou fixture), puis `cargo test --workspace`.
5. `docs/ARCHITECTURE.md` si le flux change, `docs/ADDING-A-SOURCE.md` si la
   recette change.

## État réel (à tenir à jour)

Fait : config, schéma, auth, ICS, ingestion dossier local + ICS, dédup, blobs,
catégories par règles, API complète, export ICS, PWA Today-first
(desktop/Android, shell fixe, thème rouge/noir), cycle de tâches (créer,
décider en retard, reporter, terminer, retirer sans effacer la source), ntfy,
rappel push au verrouillage pour les échéances dépassées, écran hors ligne,
tests,
checklist de préparation (`helix doctor`, `/api/readiness`), scripts
install/update/backup/first-run, guide Android, PWA installable (manifeste,
icônes, service worker), rappels 7/3/1 avec heures calmes.

Pas encore fait : ingestion Microsoft Graph, kind `obsidian` dédié (frontmatter,
wikilinks, tâches), export Obsidian, APK Android natif, PWA SvelteKit,
sauvegardes hors site automatiques, digest quotidien groupé.

## Pièges connus

- `notify-send` ne marche pas depuis un service système (pas de bus de session).
  Sur le Pi : ntfy uniquement.
- SQLite sur microSD = usure et corruption. Base + blobs sur le disque USB.
- Une PWA ne s'installe qu'en HTTPS : `tailscale serve` ou Caddy, jamais
  `http://192.168.x.x`.
- Le tenant scolaire peut refuser l'enregistrement d'app Microsoft Graph et le
  consentement admin. Le plan B est le flux ICS + liens de synchronisation
  SharePoint, déjà supporté pour ICS.
- `gh` doit être authentifié sur **helyx7**, pas sur le compte `kodix75` dont la
  clé SSH est présente sur cette machine.
- Le port 8787 peut déjà être pris par un autre projet (un simple
  `python3 -m http.server`). `scripts/install.sh` le détecte et refuse de
  démarrer ; changer `server.port` et `server.base_url` dans `config.toml`.
- `helix user add` demande le mot de passe en saisie invisible (deux fois). Ne
  jamais le passer en argument ni le mettre dans `HELIX_PASSWORD` sur une
  machine partagée.

## Definition of done

- `cargo check --workspace --all-targets` sans avertissement.
- `cargo test --workspace` vert.
- Test manuel du chemin touché (sync, API ou UI).
- Docs mises à jour si le comportement change.
- Commit en français ou anglais, au présent, une idée par commit.
