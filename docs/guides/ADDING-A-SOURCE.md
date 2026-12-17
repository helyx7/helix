# Ajouter une source

Le moteur de synchro ne connaît que `IncomingItem`. Une source ne fait que
traduire un format externe (API, fichier, flux) vers cette structure. C'est pour
ça qu'ajouter une source ne demande **aucune** modification de la base, de l'API
ou de l'UI.

## Le contrat

```rust
pub trait SourceFetcher: Send + Sync {
    fn kind(&self) -> &'static str;
    async fn fetch(&self) -> Result<Fetched>;
}

pub struct Fetched {
    pub items: Option<Vec<IncomingItem>>, // None = 304 Not Modified
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}
```

`fetch()` doit être :

- **idempotent** : mêmes données → mêmes `external_id` ;
- **conditionnel si possible** : si le serveur répond `304 Not Modified`, renvoyer
  `items: None` (le moteur ne touche à rien et ne supprime rien). Sinon renvoyer
  `ETag` / `Last-Modified` pour la prochaine fois, stockés dans `sources`
  (`http_etag`, `http_last_modified`) seulement si la synchro s'est bien passée.
  Une correction du parseur ne s'applique pas à un flux inchangé (304) : vider
  ces deux champs, sinon elle attend la prochaine modification du flux ;
- **borné** : timeout sur chaque requête réseau ;
- **tolérant** : ignorer un élément invalide plutôt que faire échouer tout le
  lot (logger un `warn`).

## Recette en 5 étapes

### 1. Le fichier de la source

`crates/ingest/src/sources/jsonfeed.rs` — exemple complet, sans nouvelle
dépendance :

```rust
use anyhow::{Context, Result};
use serde::Deserialize;

use super::{Fetched, IncomingItem, SourceFetcher};

#[derive(Deserialize)]
pub struct JsonFeedCfg {
    pub url: String,
    #[serde(default)]
    pub category: Option<String>,
}

pub struct JsonFeed {
    cfg: JsonFeedCfg,
}

#[derive(Deserialize)]
struct Feed {
    #[serde(default)]
    items: Vec<FeedItem>,
}

#[derive(Deserialize)]
struct FeedItem {
    id: String,
    title: String,
    #[serde(default)]
    content_text: Option<String>,
    #[serde(default)]
    url: Option<String>,
}

impl JsonFeed {
    pub fn from_config(raw: &str) -> Result<Self> {
        Ok(Self {
            cfg: serde_json::from_str(raw).context("parsing jsonfeed source config")?,
        })
    }
}

#[async_trait::async_trait]
impl SourceFetcher for JsonFeed {
    fn kind(&self) -> &'static str {
        "jsonfeed"
    }

    async fn fetch(&self) -> Result<Fetched> {
        let resp = reqwest::Client::new()
            .get(&self.cfg.url)
            .timeout(std::time::Duration::from_secs(30))
            .send()
            .await
            .context("fetching jsonfeed")?
            .error_for_status()?;
        let feed: Feed = resp.json().await.context("decoding jsonfeed")?;

        let items = feed
            .items
            .into_iter()
            .map(|it| {
                let mut item = IncomingItem::new(it.id, "feed", it.title);
                item.body_md = it.content_text;
                item.url = it.url;
                item.category = self.cfg.category.clone();
                item
            })
            .collect();
        Ok(Fetched { items: Some(items), etag: None, last_modified: None })
    }
}
```

Conventions :

- `kind()` retourne exactement la chaîne stockée en base et utilisée dans le
  registre.
- Le struct de config est désérialisé depuis la colonne `sources.config`
  (JSON). Ajouter un champ = ajouter un `#[serde(default)]`.
- Pas de `unwrap()` sur une donnée externe.

### 2. Enregistrer la source

`crates/ingest/src/sources/mod.rs` :

```rust
pub mod ics;
pub mod jsonfeed;   // 1
pub mod local;

pub use ics::IcsFeed;
pub use jsonfeed::JsonFeed;   // 2
pub use local::LocalFolder;

pub const KINDS: &[(&str, &str)] = &[
    ("local", "Dossier local (Markdown, PDF, images…)"),
    ("ics", "Flux iCalendar (Moodle, Outlook, tout agenda)"),
    ("jsonfeed", "Flux JSON Feed"),   // 3
];

pub fn fetcher(cfg: &Config, source: &Source) -> Result<Box<dyn SourceFetcher>> {
    let tz = cfg.calendar.timezone.parse().unwrap_or(chrono_tz::Europe::Zurich);
    match source.kind.as_str() {
        "local" => Ok(Box::new(LocalFolder::from_config(&source.config)?)),
        "ics" => Ok(Box::new(IcsFeed::from_config(&source.config, tz)?)),
        "jsonfeed" => Ok(Box::new(JsonFeed::from_config(&source.config)?)),   // 4
        other => bail!("source kind '{other}' is not implemented yet"),
    }
}
```

`helvyx source kinds` liste automatiquement la nouvelle entrée.

### 3. Une commande CLI (recommandé)

`crates/cli/src/main.rs` :

```rust
enum SourceCmd {
    // …
    AddJsonFeed {
        name: String,
        url: String,
        #[arg(long)]
        category: Option<String>,
    },
}

// dans le match :
SourceCmd::AddJsonFeed { name, url, category } => {
    let config = serde_json::json!({ "url": url, "category": category }).to_string();
    sqlx::query("INSERT INTO sources (kind, name, config) VALUES ('jsonfeed', ?, ?)")
        .bind(&name)
        .bind(config)
        .execute(&pool)
        .await?;
    println!("source jsonfeed ajoutée : {name}");
}
```

Ajouter aussi la variante dans l'aide et dans `docs/comprendre/ARCHITECTURE.md` si le flux
change.

### 4. Tester

Le plus utile est de tester le **parseur**, pas le réseau :

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_feed() {
        let body = r#"{"items":[{"id":"1","title":"Hello","content_text":"Corps"}]}"#;
        let feed: Feed = serde_json::from_str(body).unwrap();
        assert_eq!(feed.items[0].title, "Hello");
    }
}
```

Puis un test manuel contre un faux serveur :

```bash
mkdir -p /tmp/feed && printf '%s' '{"items":[{"id":"1","title":"Test"}]}' > /tmp/feed/feed.json
(cd /tmp/feed && python3 -m http.server 8800 &)

export HELVYX_CONFIG=/tmp/helvyx-test/config.toml HELVYX_DATA_DIR=/tmp/helvyx-test/data
cargo run -p helvyx-cli -- source add-jsonfeed "Feed test" http://127.0.0.1:8800/feed.json
cargo run -p helvyx-cli -- sync
cargo run -p helvyx-cli -- sync    # doit afficher « inchangés »
```

Vérifier dans l'UI (`/api/items`) et dans `helvyx doctor`.

### 5. Documenter

- `docs/guides/ADDING-A-SOURCE.md` : seulement si la recette change.
- `docs/comprendre/ARCHITECTURE.md` : si la source a un comportement particulier
  (pagination, OAuth, delta).
- `README.md` : la ligne d'état.

## Cas Microsoft Graph

C'est la source la plus complexe ; elle mérite son propre module
`crates/ingest/src/sources/graph/` avec :

| Fichier | Rôle |
|---|---|
| `mod.rs` | `GraphSource`, orchestration, `SourceFetcher` |
| `auth.rs` | device-code flow, refresh token, cache |
| `mail.rs` | `/me/messages` (ou `/users/{id}/messages`), `$select`, `$top`, `$skiptoken` |
| `calendar.rs` | `/me/calendarView?startDateTime=&endDateTime=` |
| `teams.rs` | canaux, messages (`/teams/{id}/channels/{id}/messages`) |
| `sharepoint.rs` | drives, delta (`/drives/{id}/root/delta`) |
| `graph.rs` | client HTTP commun : 429/Retry-After, backoff, erreurs |

Points durs à prévoir :

- **Consentement** : le tenant scolaire peut exiger un admin. Si
  `AADSTS65001` ou « Need admin approval », basculer sur ICS + liens de partage.
- **Scopes** : demander le minimum (`Mail.Read`, `Calendars.Read`,
  `Files.Read.All`, `Chat.Read`) et documenter pourquoi.
- **Tokens** : jamais dans les logs. Stockage chiffré dans `secrets`, avec le
  refresh token et l'expiration. Un service worker de rafraîchissement doit
  tourner avant expiration.
- **Pagination** : suivre `@odata.nextLink` jusqu'à épuisement, avec une borne
  (par ex. 50 pages) pour éviter une boucle.
- **Delta** : utiliser `deltaLink` pour ne récupérer que les changements ;
  stocker le lien dans `sources.config`.
- **HTML** : convertir le corps Outlook en Markdown ou texte, jamais l'injecter
  tel quel dans l'UI.
- **Identifiants stables** : `external_id` = `id` Graph (ou
  `internetMessageId`), pas le sujet.

## Cas Moodle

Deux options, dans cet ordre :

1. **Flux ICS** (déjà supporté) : cours, devoirs datés, événements. C'est peu
   de données mais c'est fiable et sans scraping.
2. **API web** : Moodle expose `webservice/rest/server.php` avec un token, mais
   l'école doit l'autoriser. Ne pas scraper la page de login (2FA, CGU).

## Checklist avant commit

- [ ] `cargo check --workspace --all-targets` sans avertissement
- [ ] `cargo test --workspace` vert
- [ ] `helvyx source kinds` affiche la nouvelle source
- [ ] `helvyx source add-…` puis `helvyx sync` fonctionne
- [ ] un second `helvyx sync` affiche `inchangés`
- [ ] aucune donnée sensible dans les logs ni dans le dépôt
- [ ] docs mises à jour si nécessaire
