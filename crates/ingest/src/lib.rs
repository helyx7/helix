use anyhow::{bail, Context, Result};
use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use helix_core::{config::Config, models::Source};
use helix_notify::{Notice, Notifier};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::broadcast;
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct IncomingDoc {
    pub filename: String,
    pub mime: Option<String>,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct IncomingItem {
    pub external_id: String,
    pub kind: String,
    pub title: String,
    pub summary: Option<String>,
    pub body_md: Option<String>,
    pub url: Option<String>,
    pub author: Option<String>,
    pub category: Option<String>,
    pub labels: Vec<String>,
    pub due_at: Option<DateTime<Utc>>,
    pub start_at: Option<DateTime<Utc>>,
    pub end_at: Option<DateTime<Utc>>,
    pub all_day: bool,
    pub location: Option<String>,
    pub event_uid: Option<String>,
    pub raw: Option<String>,
    pub docs: Vec<IncomingDoc>,
}

impl IncomingItem {
    pub fn new(external_id: impl Into<String>, kind: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            external_id: external_id.into(),
            kind: kind.into(),
            title: title.into(),
            summary: None,
            body_md: None,
            url: None,
            author: None,
            category: None,
            labels: Vec::new(),
            due_at: None,
            start_at: None,
            end_at: None,
            all_day: false,
            location: None,
            event_uid: None,
            raw: None,
            docs: Vec::new(),
        }
    }
}

#[async_trait]
pub trait SourceFetcher: Send + Sync {
    fn kind(&self) -> &'static str;
    async fn fetch(&self) -> Result<Vec<IncomingItem>>;
}

#[derive(Deserialize)]
struct LocalCfg {
    path: PathBuf,
    #[serde(default)]
    category: Option<String>,
}

struct LocalFolder {
    cfg: LocalCfg,
}

#[async_trait]
impl SourceFetcher for LocalFolder {
    fn kind(&self) -> &'static str {
        "local"
    }

    async fn fetch(&self) -> Result<Vec<IncomingItem>> {
        let root = &self.cfg.path;
        if !root.exists() {
            bail!("local folder does not exist: {}", root.display());
        }
        let mut out = Vec::new();
        for entry in WalkDir::new(root).max_depth(6).into_iter().filter_map(|e| e.ok()) {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if path.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
                continue;
            }
            let meta = entry.metadata().ok();
            if meta.as_ref().is_some_and(|m| m.len() > 50 * 1024 * 1024) {
                continue;
            }
            let rel = path.strip_prefix(root).unwrap_or(path).to_string_lossy().to_string();
            let title = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| rel.clone());
            let mime = mime_guess::from_path(path).first_or_octet_stream().to_string();
            let bytes = match tokio::fs::read(path).await {
                Ok(b) => b,
                Err(e) => {
                    tracing::warn!("skip {}: {e}", path.display());
                    continue;
                }
            };
            let text = if is_text(&mime) {
                Some(String::from_utf8_lossy(&bytes).chars().take(200_000).collect())
            } else {
                None
            };
            let mut item = IncomingItem::new(rel, "document", title);
            item.body_md = text;
            item.category = self.cfg.category.clone();
            item.url = Some(format!("file://{}", path.display()));
            item.docs.push(IncomingDoc { filename: path.file_name().unwrap_or_default().to_string_lossy().to_string(), mime: Some(mime), bytes });
            out.push(item);
        }
        Ok(out)
    }
}

#[derive(Deserialize)]
struct IcsCfg {
    url: String,
    #[serde(default)]
    category: Option<String>,
}

struct IcsFeed {
    cfg: IcsCfg,
    tz: chrono_tz::Tz,
}

#[async_trait]
impl SourceFetcher for IcsFeed {
    fn kind(&self) -> &'static str {
        "ics"
    }

    async fn fetch(&self) -> Result<Vec<IncomingItem>> {
        let resp = reqwest::Client::new()
            .get(&self.cfg.url)
            .timeout(std::time::Duration::from_secs(45))
            .send()
            .await
            .context("fetching ICS feed")?;
        let body = resp.text().await?;
        let events = helix_core::ics::parse(&body, self.tz);
        let mut out = Vec::with_capacity(events.len());
        for ev in events {
            let mut item = IncomingItem::new(ev.uid.clone(), "event", ev.title);
            item.body_md = ev.description;
            item.start_at = Some(ev.start);
            item.end_at = ev.end;
            item.all_day = ev.all_day;
            item.location = ev.location;
            item.event_uid = Some(ev.uid);
            item.url = Some(self.cfg.url.clone());
            item.category = self.cfg.category.clone();
            item.raw = Some(serde_json::json!({ "rrule": ev.rrule }).to_string());
            out.push(item);
        }
        Ok(out)
    }
}

fn is_text(mime: &str) -> bool {
    mime.starts_with("text/")
        || mime.contains("json")
        || mime.contains("xml")
        || mime.contains("csv")
        || mime.contains("markdown")
}

pub fn fetcher(cfg: &Config, source: &Source) -> Result<Box<dyn SourceFetcher>> {
    let tz: chrono_tz::Tz = cfg.calendar.timezone.parse().unwrap_or(chrono_tz::Europe::Zurich);
    match source.kind.as_str() {
        "local" => Ok(Box::new(LocalFolder {
            cfg: serde_json::from_str(&source.config).context("parsing local source config")?,
        })),
        "ics" => Ok(Box::new(IcsFeed {
            cfg: serde_json::from_str(&source.config).context("parsing ics source config")?,
            tz,
        })),
        other => bail!("source kind '{other}' is not implemented yet"),
    }
}

#[derive(Debug, Default, Clone)]
pub struct SyncOutcome {
    pub new: i64,
    pub updated: i64,
    pub skipped: i64,
    pub failed: i64,
    pub error: Option<String>,
}

pub struct Engine {
    pub cfg: Arc<Config>,
    pub pool: SqlitePool,
    pub notifier: Notifier,
    pub tx: broadcast::Sender<String>,
}

impl Engine {
    pub fn new(cfg: Arc<Config>, pool: SqlitePool, notifier: Notifier, tx: broadcast::Sender<String>) -> Self {
        Self { cfg, pool, notifier, tx }
    }

    pub async fn sync_all(&self) -> Vec<(String, SyncOutcome)> {
        let sources = match sqlx::query_as::<_, Source>("SELECT * FROM sources WHERE enabled = 1")
            .fetch_all(&self.pool)
            .await
        {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("cannot list sources: {e}");
                return Vec::new();
            }
        };
        let mut out = Vec::new();
        for source in sources {
            let outcome = self.sync_source(&source).await;
            out.push((source.name.clone(), outcome));
        }
        let _ = self.tx.send("refresh".into());
        out
    }

    pub async fn sync_source(&self, source: &Source) -> SyncOutcome {
        let run_id = sqlx::query(
            "INSERT INTO sync_runs (source_id, started_at, status)
             VALUES (?, strftime('%Y-%m-%dT%H:%M:%SZ','now'), 'running')",
        )
        .bind(source.id)
        .execute(&self.pool)
        .await
        .map(|r| r.last_insert_rowid())
        .unwrap_or(0);

        let fetcher = match fetcher(&self.cfg, source) {
            Ok(f) => f,
            Err(e) => return self.fail(run_id, source, e.to_string()).await,
        };

        let items = match fetcher.fetch().await {
            Ok(i) => i,
            Err(e) => return self.fail(run_id, source, e.to_string()).await,
        };

        let mut outcome = SyncOutcome::default();
        let mut notices: Vec<Notice> = Vec::new();
        for item in items {
            match self.upsert(source, item).await {
                Ok((created, changed, title, due)) => {
                    if created {
                        outcome.new += 1;
                        if let Some(due) = due {
                            if due <= Utc::now() + Duration::days(7) {
                                notices.push(
                                    Notice::new(
                                        title,
                                        format!("Échéance {}", due.with_timezone(&chrono::Local).format("%d.%m %H:%M")),
                                    )
                                    .priority(4)
                                    .tag("calendar"),
                                );
                            }
                        }
                    } else if changed {
                        outcome.updated += 1;
                    } else {
                        outcome.skipped += 1;
                    }
                }
                Err(e) => {
                    outcome.failed += 1;
                    tracing::warn!("item failed: {e}");
                }
            }
        }

        if run_id != 0 {
            let _ = sqlx::query(
                "UPDATE sync_runs SET finished_at = strftime('%Y-%m-%dT%H:%M:%SZ','now'),
                 status = 'ok', items_new = ?, items_updated = ? WHERE id = ?",
            )
            .bind(outcome.new)
            .bind(outcome.updated)
            .bind(run_id)
            .execute(&self.pool)
            .await;

            let _ = sqlx::query(
                "UPDATE sources SET last_sync_at = strftime('%Y-%m-%dT%H:%M:%SZ','now'),
                 last_status = 'ok', last_error = NULL WHERE id = ?",
            )
            .bind(source.id)
            .execute(&self.pool)
            .await;
        }

        for notice in notices.into_iter().take(5) {
            let _ = self
                .notifier
                .send(&notice)
                .await;
        }
        outcome
    }

    async fn fail(&self, run_id: i64, source: &Source, error: String) -> SyncOutcome {
        tracing::error!("sync {} failed: {error}", source.name);
        if run_id != 0 {
            let _ = sqlx::query(
                "UPDATE sync_runs SET finished_at = strftime('%Y-%m-%dT%H:%M:%SZ','now'),
                 status = 'error', error = ? WHERE id = ?",
            )
            .bind(&error)
            .bind(run_id)
            .execute(&self.pool)
            .await;
        }
        let _ = sqlx::query(
            "UPDATE sources SET last_sync_at = strftime('%Y-%m-%dT%H:%M:%SZ','now'),
             last_status = 'error', last_error = ? WHERE id = ?",
        )
        .bind(&error)
        .bind(source.id)
        .execute(&self.pool)
        .await;
        SyncOutcome { error: Some(error), ..Default::default() }
    }

    async fn upsert(&self, source: &Source, item: IncomingItem) -> Result<(bool, bool, String, Option<DateTime<Utc>>)> {
        let hash = content_hash(&item);
        let category = match item.category.clone() {
            Some(c) => Some(c),
            None => self.classify(&item.title, item.body_md.as_deref(), item.author.as_deref()).await,
        };
        let labels = serde_json::to_string(&item.labels).unwrap_or_else(|_| "[]".into());
        let due = item.due_at.map(|d| d.to_rfc3339());
        let start = item.start_at.map(|d| d.to_rfc3339());
        let end = item.end_at.map(|d| d.to_rfc3339());

        let existing: Option<(i64, Option<String>)> = sqlx::query_as(
            "SELECT id, content_hash FROM items WHERE source_id = ? AND external_id = ?",
        )
        .bind(source.id)
        .bind(&item.external_id)
        .fetch_optional(&self.pool)
        .await?;

        let (id, created, changed) = if let Some((id, old_hash)) = existing {
            let changed = old_hash.as_deref() != Some(hash.as_str());
            if changed {
                sqlx::query(
                    "UPDATE items SET title = ?, summary = ?, body_md = ?, url = ?, author = ?,
                     category = ?, labels = ?, due_at = ?, start_at = ?, end_at = ?, content_hash = ?,
                     raw = ?, fetched_at = strftime('%Y-%m-%dT%H:%M:%SZ','now'),
                     updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
                )
                .bind(&item.title)
                .bind(&item.summary)
                .bind(&item.body_md)
                .bind(&item.url)
                .bind(&item.author)
                .bind(&category)
                .bind(&labels)
                .bind(&due)
                .bind(&start)
                .bind(&end)
                .bind(&hash)
                .bind(&item.raw)
                .bind(id)
                .execute(&self.pool)
                .await?;
            }
            (id, false, changed)
        } else {
            let r = sqlx::query(
                "INSERT INTO items (source_id, external_id, kind, title, summary, body_md, url, author,
                 category, labels, due_at, start_at, end_at, content_hash, raw)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(source.id)
            .bind(&item.external_id)
            .bind(&item.kind)
            .bind(&item.title)
            .bind(&item.summary)
            .bind(&item.body_md)
            .bind(&item.url)
            .bind(&item.author)
            .bind(&category)
            .bind(&labels)
            .bind(&due)
            .bind(&start)
            .bind(&end)
            .bind(&hash)
            .bind(&item.raw)
            .execute(&self.pool)
            .await?;
            (r.last_insert_rowid(), true, true)
        };

        for doc in item.docs {
            self.store_document(id, doc).await?;
        }

        if let Some(uid) = &item.event_uid {
            if let Some(start_at) = &start {
                sqlx::query(
                    "INSERT INTO events (item_id, uid, title, start_at, end_at, all_day, location, category, labels)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                     ON CONFLICT(uid) DO UPDATE SET title = excluded.title, start_at = excluded.start_at,
                     end_at = excluded.end_at, all_day = excluded.all_day, location = excluded.location,
                     category = excluded.category, labels = excluded.labels",
                )
                .bind(id)
                .bind(uid)
                .bind(&item.title)
                .bind(start_at)
                .bind(&end)
                .bind(item.all_day as i64)
                .bind(&item.location)
                .bind(&category)
                .bind(&labels)
                .execute(&self.pool)
                .await?;
            }
        }

        if let Some(due_at) = &due {
            if item.kind != "event" {
                sqlx::query(
                    "INSERT INTO tasks (item_id, title, due_at, priority, category, labels)
                     SELECT ?, ?, ?, 0, ?, ? WHERE NOT EXISTS (SELECT 1 FROM tasks WHERE item_id = ?)",
                )
                .bind(id)
                .bind(&item.title)
                .bind(due_at)
                .bind(&category)
                .bind(&labels)
                .bind(id)
                .execute(&self.pool)
                .await?;
            }
        }

        if created {
            let _ = sqlx::query(
                "INSERT INTO notifications (item_id, title, body, channel, priority, status)
                 VALUES (?, ?, ?, 'ntfy', 3, 'pending')",
            )
            .bind(id)
            .bind(&item.title)
            .bind(item.summary.clone().or_else(|| item.body_md.clone()))
            .execute(&self.pool)
            .await;
        }

        Ok((created, changed, item.title, item.due_at))
    }

    async fn store_document(&self, item_id: i64, doc: IncomingDoc) -> Result<()> {
        let mut hasher = Sha256::new();
        hasher.update(&doc.bytes);
        let sha = hex::encode(hasher.finalize());
        let path = self.cfg.blobs_dir().join(&sha);
        if !path.exists() {
            tokio::fs::write(&path, &doc.bytes).await?;
        }
        let exists: Option<(i64,)> = sqlx::query_as(
            "SELECT id FROM documents WHERE sha256 = ? AND item_id = ?",
        )
        .bind(&sha)
        .bind(item_id)
        .fetch_optional(&self.pool)
        .await?;
        if exists.is_none() {
            sqlx::query(
                "INSERT INTO documents (item_id, title, path, mime, sha256, size)
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(item_id)
            .bind(&doc.filename)
            .bind(format!("blobs/{sha}"))
            .bind(&doc.mime)
            .bind(&sha)
            .bind(doc.bytes.len() as i64)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    async fn classify(&self, title: &str, body: Option<&str>, author: Option<&str>) -> Option<String> {
        let rows: Vec<(String, String)> = sqlx::query_as("SELECT name, rules FROM categories")
            .fetch_all(&self.pool)
            .await
            .ok()?;
        let haystack = format!(
            "{} {} {}",
            title.to_lowercase(),
            body.unwrap_or("").to_lowercase(),
            author.unwrap_or("").to_lowercase()
        );
        for (name, rules) in rows {
            let Ok(list) = serde_json::from_str::<Vec<String>>(&rules) else {
                continue;
            };
            if list.iter().any(|k| !k.is_empty() && haystack.contains(&k.to_lowercase())) {
                return Some(name);
            }
        }
        None
    }
}

fn content_hash(item: &IncomingItem) -> String {
    let mut h = Sha256::new();
    h.update(item.title.as_bytes());
    h.update(item.summary.as_deref().unwrap_or("").as_bytes());
    h.update(item.body_md.as_deref().unwrap_or("").as_bytes());
    h.update(item.due_at.map(|d| d.to_rfc3339()).unwrap_or_default().as_bytes());
    h.update(item.start_at.map(|d| d.to_rfc3339()).unwrap_or_default().as_bytes());
    hex::encode(h.finalize())
}

pub fn default_lead_days(cfg: &Config) -> Vec<i64> {
    cfg.notifications
        .lead_days
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect()
}

pub fn resolve_path(data_dir: &Path, rel: &str) -> PathBuf {
    data_dir.join(rel)
}
