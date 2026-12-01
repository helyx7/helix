use crate::config::Config;
use anyhow::{Context, Result};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;
use std::time::Duration;

pub async fn connect(cfg: &Config) -> Result<SqlitePool> {
    cfg.ensure_dirs()?;
    let opts = SqliteConnectOptions::new()
        .filename(cfg.db_path())
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(10));

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(opts)
        .await
        .with_context(|| format!("opening {}", cfg.db_path().display()))?;

    sqlx::migrate!("./migrations").run(&pool).await.context("running migrations")?;
    seed(&pool).await?;
    Ok(pool)
}

async fn seed(pool: &SqlitePool) -> Result<()> {
    let defaults = [
        ("École", "#5b8def"),
        ("Travail", "#e0a458"),
        ("Administratif", "#9b7ede"),
        ("Projets", "#4fb286"),
        ("Personnel", "#e06c75"),
        ("Urgent", "#d9534f"),
        ("À trier", "#7d8590"),
    ];
    for (i, (name, color)) in defaults.iter().enumerate() {
        sqlx::query(
            "INSERT INTO categories (name, color, rules, sort) VALUES (?, ?, '[]', ?)
             ON CONFLICT(name) DO NOTHING",
        )
        .bind(name)
        .bind(color)
        .bind(i as i64)
        .execute(pool)
        .await?;
    }

    let settings = [
        ("ui.locale", "\"fr\""),
        ("ui.theme", "\"dark\""),
        ("digest.time", "\"07:30\""),
        ("notify.enabled", "true"),
        ("notify.min_priority", "3"),
        ("calendar.token", "\"\""),
    ];
    for (k, v) in settings {
        sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO NOTHING")
            .bind(k)
            .bind(v)
            .execute(pool)
            .await?;
    }
    Ok(())
}

pub async fn get_setting(pool: &SqlitePool, key: &str) -> Result<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| r.0))
}

pub async fn set_setting(pool: &SqlitePool, key: &str, value: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES (?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(key)
    .bind(value)
    .execute(pool)
    .await?;
    Ok(())
}

/// Effective sync cadence in minutes: the `sync_interval_minutes` setting if
/// it is readable, else the config value. Always clamped to 15..=30.
pub async fn effective_sync_interval(pool: &SqlitePool, sync: &crate::config::SyncConfig) -> i64 {
    let stored = get_setting(pool, "sync_interval_minutes")
        .await
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| v.as_i64());
    crate::config::clamp_sync_interval(stored.unwrap_or(sync.interval_minutes))
}
