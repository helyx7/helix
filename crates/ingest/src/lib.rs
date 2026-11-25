use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use helix_core::{config::Config, models::Source};
use helix_notify::{Notice, Notifier};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::broadcast;

pub mod sources;

pub use sources::{fetcher, IncomingDoc, IncomingItem, SourceFetcher, KINDS};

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
        for item in items {
            match self.upsert(source, item).await {
                Ok((created, changed, _title, _due)) => {
                    if created {
                        outcome.new += 1;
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

        if let Err(e) = enqueue_due_reminders(&self.cfg, &self.pool).await {
            tracing::warn!("enqueue reminders failed: {e}");
        }
        match dispatch_notifications(&self.pool, &self.notifier, &self.cfg.server.base_url).await {
            Ok((sent, failed)) if sent + failed > 0 => {
                tracing::info!("notifications: {sent} envoyée(s), {failed} échec(s)");
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("dispatch notifications failed: {e}"),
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

        if item.kind != "event" {
            if let Some(due_at) = &due {
                sqlx::query(
                    "INSERT INTO tasks
                     (item_id, title, due_at, priority, category, labels, managed_by_source)
                     SELECT ?, ?, ?, 0, ?, ?, 1
                     WHERE NOT EXISTS (SELECT 1 FROM tasks WHERE item_id = ?)",
                )
                .bind(id)
                .bind(&item.title)
                .bind(due_at)
                .bind(&category)
                .bind(&labels)
                .bind(id)
                .execute(&self.pool)
                .await?;

                // Source-managed tasks track updated assignment text/dates
                // until the user edits or triages them.
                let managed_task: Option<(i64, Option<String>)> = sqlx::query_as(
                    "SELECT id, due_at FROM tasks
                     WHERE item_id = ? AND managed_by_source = 1 AND status = 'open'
                     LIMIT 1",
                )
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
                if let Some((task_id, old_due)) = managed_task {
                    if old_due.as_deref() != Some(due_at.as_str()) {
                        sqlx::query(
                            "DELETE FROM notifications
                             WHERE status = 'pending' AND dedupe_key LIKE ?",
                        )
                        .bind(format!("task:{task_id}:%"))
                        .execute(&self.pool)
                        .await?;
                    }
                }
                sqlx::query(
                    "UPDATE tasks SET title = ?, due_at = ?, category = ?, labels = ?
                     WHERE item_id = ? AND managed_by_source = 1 AND status = 'open'
                       AND (title IS NOT ? OR due_at IS NOT ? OR category IS NOT ? OR labels IS NOT ?)",
                )
                .bind(&item.title)
                .bind(due_at)
                .bind(&category)
                .bind(&labels)
                .bind(id)
                .bind(&item.title)
                .bind(due_at)
                .bind(&category)
                .bind(&labels)
                .execute(&self.pool)
                .await?;
            } else {
                // A source may remove a deadline; don't leave a stale due date.
                let managed_task: Option<(i64,)> = sqlx::query_as(
                    "SELECT id FROM tasks
                     WHERE item_id = ? AND managed_by_source = 1 AND status = 'open'
                       AND due_at IS NOT NULL
                     LIMIT 1",
                )
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
                if let Some((task_id,)) = managed_task {
                    sqlx::query(
                        "DELETE FROM notifications
                         WHERE status = 'pending' AND dedupe_key LIKE ?",
                    )
                    .bind(format!("task:{task_id}:%"))
                    .execute(&self.pool)
                    .await?;
                }
                sqlx::query(
                    "UPDATE tasks SET due_at = NULL
                     WHERE item_id = ? AND managed_by_source = 1 AND status = 'open'
                       AND due_at IS NOT NULL",
                )
                .bind(id)
                .execute(&self.pool)
                .await?;
            }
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

/// True when a task due in `days_until` days should produce a reminder.
/// Day 0 always reminds, even if the user configured only 7/3/1.
fn reminder_due(days_until: i64, leads: &[i64]) -> bool {
    days_until == 0 || leads.contains(&days_until)
}

/// Create upcoming reminders and one overdue push for open tasks.
///
/// Idempotent: the due-date-specific dedupe key makes a second run a no-op.
/// Overdue tasks receive one high-priority ntfy push so Android can show it on
/// the lock screen even when the PWA is closed.
pub async fn enqueue_due_reminders(cfg: &Config, pool: &SqlitePool) -> Result<usize> {
    let leads = default_lead_days(cfg);
    let horizon = leads.iter().copied().max().unwrap_or(7).max(0);
    let now = Utc::now();

    let rows: Vec<(i64, Option<i64>, String, String)> = sqlx::query_as(
        "SELECT id, item_id, title, due_at FROM tasks
         WHERE status = 'open' AND due_at IS NOT NULL
           AND julianday(due_at) >= julianday(?)
           AND julianday(due_at) <= julianday(?)
         ORDER BY julianday(due_at)",
    )
    .bind((now - Duration::days(7)).to_rfc3339())
    .bind((now + Duration::days(horizon + 1)).to_rfc3339())
    .fetch_all(pool)
    .await?;

    let mut created = 0usize;
    for (task_id, item_id, title, due_at) in rows {
        let Ok(due) = DateTime::parse_from_rfc3339(&due_at) else {
            continue;
        };
        let due_utc = due.with_timezone(&Utc);
        if due_utc < now {
            let result = sqlx::query(
                "INSERT OR IGNORE INTO notifications
                 (item_id, title, body, channel, priority, dedupe_key, status)
                 VALUES (?, ?, ?, 'ntfy', 4, ?, 'pending')",
            )
            .bind(item_id)
            .bind(format!("Échéance dépassée : {title}"))
            .bind("Ouvre Helix pour terminer, garder en retard ou reporter cette tâche.")
            .bind(format!("task:{task_id}:{}:overdue", due_utc.date_naive()))
            .execute(pool)
            .await?;
            created += result.rows_affected() as usize;
            continue;
        }
        let days = (due_utc.date_naive() - now.date_naive()).num_days();
        if !reminder_due(days, &leads) {
            continue;
        }
        let body = format!(
            "Échéance {}",
            due.with_timezone(&chrono::Local).format("%d.%m %H:%M")
        );
        let result = sqlx::query(
            "INSERT OR IGNORE INTO notifications
             (item_id, title, body, channel, priority, dedupe_key, status)
             VALUES (?, ?, ?, 'ntfy', 4, ?, 'pending')",
        )
        .bind(item_id)
        .bind(format!("Rappel : {title}"))
        .bind(body)
        .bind(format!("task:{task_id}:{}:{days}", due.date_naive()))
        .execute(pool)
        .await?;
        created += result.rows_affected() as usize;
    }
    Ok(created)
}

/// Send the pending notifications that are due now.
///
/// A row is claimed with `status = 'sending'` before the network call so two
/// concurrent dispatchers cannot send it twice. Quiet hours leave low-priority
/// rows pending; they go out once the window closes.
pub async fn dispatch_notifications(
    pool: &SqlitePool,
    notifier: &Notifier,
    base_url: &str,
) -> Result<(usize, usize)> {
    let rows: Vec<(i64, String, Option<String>, i64)> = sqlx::query_as(
        "SELECT id, title, body, priority FROM notifications
         WHERE status = 'pending'
           AND (scheduled_at IS NULL OR scheduled_at <= ?)
         ORDER BY id LIMIT 20",
    )
    .bind(Utc::now().to_rfc3339())
    .fetch_all(pool)
    .await?;

    let mut sent = 0usize;
    let mut failed = 0usize;
    for (id, title, body, priority) in rows {
        if priority < 4 && notifier.quiet() {
            continue;
        }
        let claimed = sqlx::query(
            "UPDATE notifications SET status = 'sending' WHERE id = ? AND status = 'pending'",
        )
        .bind(id)
        .execute(pool)
        .await?
        .rows_affected();
        if claimed == 0 {
            continue;
        }

        let mut notice = Notice::new(title, body.unwrap_or_default()).priority(priority as i32);
        notice = notice.click(base_url.trim_end_matches('/').to_string());

        match notifier.send(&notice).await {
            Ok(()) => {
                sqlx::query(
                    "UPDATE notifications SET status = 'sent',
                     sent_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
                )
                .bind(id)
                .execute(pool)
                .await?;
                sent += 1;
            }
            Err(e) => {
                tracing::warn!("notification {id} failed: {e}");
                sqlx::query("UPDATE notifications SET status = 'failed' WHERE id = ?")
                    .bind(id)
                    .execute(pool)
                    .await?;
                failed += 1;
            }
        }
    }
    Ok((sent, failed))
}

pub fn resolve_path(data_dir: &Path, rel: &str) -> PathBuf {
    data_dir.join(rel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    fn fake_ntfy() -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
                request.push_str(&line);
            }
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .unwrap();
            request
        });
        (format!("http://{address}"), server)
    }

    #[test]
    fn reminder_matches_configured_days_and_the_day_itself() {
        let leads = [7, 3, 1];
        assert!(reminder_due(7, &leads));
        assert!(reminder_due(3, &leads));
        assert!(reminder_due(1, &leads));
        assert!(reminder_due(0, &leads));
        assert!(!reminder_due(5, &leads));
        assert!(!reminder_due(-2, &leads));
    }

    #[test]
    fn lead_days_parses_and_ignores_garbage() {
        let mut cfg = Config::default();
        cfg.notifications.lead_days = "7, 3,1, x".into();
        assert_eq!(default_lead_days(&cfg), vec![7, 3, 1]);
    }

    #[tokio::test]
    async fn reminders_are_idempotent_and_dispatched_once() {
        use sqlx::sqlite::SqlitePoolOptions;

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("../core/migrations").run(&pool).await.unwrap();

        let mut cfg = Config::default();
        cfg.notifications.desktop = false;
        let (ntfy_url, server) = fake_ntfy();
        cfg.notifications.ntfy_url = ntfy_url;
        cfg.notifications.ntfy_topic = "helix-test".into();
        cfg.notifications.quiet_start.clear();
        cfg.notifications.quiet_end.clear();

        sqlx::query("INSERT INTO tasks (title, due_at, status) VALUES ('Devoir', ?, 'open')")
            .bind(Utc::now().to_rfc3339())
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(enqueue_due_reminders(&cfg, &pool).await.unwrap(), 1);
        assert_eq!(enqueue_due_reminders(&cfg, &pool).await.unwrap(), 0);

        let notifier = Notifier::new(cfg.notifications.clone());
        let (sent, failed) =
            dispatch_notifications(&pool, &notifier, &cfg.server.base_url).await.unwrap();
        assert_eq!((sent, failed), (1, 0));
        let request = server.join().unwrap().to_ascii_lowercase();
        assert!(request.contains("priority: 4"));
        assert!(request.contains("click: http://127.0.0.1:8787"));

        let (status,): (String,) =
            sqlx::query_as("SELECT status FROM notifications").fetch_one(&pool).await.unwrap();
        assert_eq!(status, "sent");
    }

    #[tokio::test]
    async fn newly_overdue_task_sends_one_push_even_when_the_app_is_closed() {
        use sqlx::sqlite::SqlitePoolOptions;

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("../core/migrations").run(&pool).await.unwrap();

        let mut cfg = Config::default();
        cfg.notifications.desktop = false;
        let (ntfy_url, server) = fake_ntfy();
        cfg.notifications.ntfy_url = ntfy_url;
        cfg.notifications.ntfy_topic = "helix-test".into();
        cfg.notifications.quiet_start.clear();
        cfg.notifications.quiet_end.clear();
        let yesterday_late = Utc::now()
            .date_naive()
            .pred_opt()
            .unwrap()
            .and_hms_opt(23, 59, 0)
            .unwrap()
            .and_utc()
            .to_rfc3339();
        sqlx::query("INSERT INTO tasks (title, due_at, status) VALUES ('Dossier à rendre', ?, 'open')")
            .bind(yesterday_late)
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(enqueue_due_reminders(&cfg, &pool).await.unwrap(), 1);
        assert_eq!(enqueue_due_reminders(&cfg, &pool).await.unwrap(), 0);

        let notifier = Notifier::new(cfg.notifications.clone());
        let (sent, failed) =
            dispatch_notifications(&pool, &notifier, &cfg.server.base_url).await.unwrap();
        assert_eq!((sent, failed), (1, 0));
        let request = server.join().unwrap().to_ascii_lowercase();
        assert!(request.starts_with("post /helix-test "));
        assert!(request.contains("priority: 4"));
        assert!(request.contains("click: http://127.0.0.1:8787"));
    }
}
