//! Trash bin and "À décider" inbox rules shared by the API and the worker.
//!
//! Synced rows (their source still has them) are never hard-deleted: the next
//! sync would recreate them. "Delete for good" leaves a tombstone
//! (`purged = 1`, plus `hidden = 1` / `status = 'dismissed'`) that no list
//! shows. Manual rows are really deleted. The sync never writes
//! `trashed_at`, `decided_at`, `archived`, `purged` or `hidden`.

use anyhow::Result;
use sqlx::SqlitePool;

/// Trashed rows older than this are deleted for good by the worker.
pub const PURGE_DAYS: i64 = 30;
/// Default window of the past-events inbox.
pub const INBOX_DEFAULT_DAYS: i64 = 14;
/// Maximum window of the past-events inbox.
pub const INBOX_MAX_DAYS: i64 = 60;
/// Done tasks stay in the lists (struck through) for this many hours.
pub const RECENT_DONE_HOURS: i64 = 24;

/// Events that ended in the window and wait for a decision (an all-day event
/// without an end lasts one day). Table alias `e`;
/// two binds: `now`, then the start of the window (RFC 3339).
pub const PAST_EVENT_FILTER: &str = "e.rrule IS NULL AND e.hidden = 0 AND e.purged = 0
    AND e.archived = 0 AND e.trashed_at IS NULL AND e.decided_at IS NULL
    AND (CASE WHEN e.end_at IS NULL AND e.all_day = 1 THEN julianday(e.start_at) + 1
              ELSE julianday(coalesce(e.end_at, e.start_at)) END) < julianday(?)
    AND (CASE WHEN e.end_at IS NULL AND e.all_day = 1 THEN julianday(e.start_at) + 1
              ELSE julianday(coalesce(e.end_at, e.start_at)) END) >= julianday(?)
    AND NOT EXISTS (SELECT 1 FROM tasks t
                    WHERE t.event_id = e.id OR (e.item_id IS NOT NULL AND t.item_id = e.item_id))";

/// `(past events in the default inbox window, trashed tasks + events)`.
pub async fn counts(pool: &SqlitePool) -> Result<(i64, i64)> {
    let now = chrono::Utc::now();
    let since = now - chrono::Duration::days(INBOX_DEFAULT_DAYS);
    let (past,): (i64,) = sqlx::query_as(&format!(
        "SELECT count(*) FROM events e WHERE {PAST_EVENT_FILTER}"
    ))
    .bind(now.to_rfc3339())
    .bind(since.to_rfc3339())
    .fetch_one(pool)
    .await?;
    let (trash,): (i64,) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM tasks WHERE trashed_at IS NOT NULL AND purged = 0)
              + (SELECT count(*) FROM events WHERE trashed_at IS NOT NULL AND purged = 0)",
    )
    .fetch_one(pool)
    .await?;
    Ok((past, trash))
}

async fn cancel_pending(pool: &SqlitePool, prefix: &str, id: i64) -> Result<()> {
    sqlx::query("DELETE FROM notifications WHERE status = 'pending' AND dedupe_key LIKE ?")
        .bind(format!("{prefix}:{id}:%"))
        .execute(pool)
        .await?;
    Ok(())
}

/// May the API delete this row for good? Only what the Corbeille shows: trashed
/// rows, archived events, done and retired tasks. `None` when the row does not
/// exist (or is already a tombstone) or the kind is unknown.
pub async fn can_delete_for_good(pool: &SqlitePool, kind: &str, id: i64) -> Result<Option<bool>> {
    let row: Option<(i64,)> = match kind {
        "task" => sqlx::query_as(
            "SELECT (trashed_at IS NOT NULL OR status IN ('done', 'dismissed')) FROM tasks WHERE id = ? AND purged = 0",
        )
        .bind(id)
        .fetch_optional(pool)
        .await?,
        "event" => sqlx::query_as(
            "SELECT (trashed_at IS NOT NULL OR archived = 1) FROM events WHERE id = ? AND purged = 0",
        )
        .bind(id)
        .fetch_optional(pool)
        .await?,
        _ => None,
    };
    Ok(row.map(|(ok,)| ok != 0))
}

/// Delete a task for good: manual rows disappear, source rows keep a tombstone.
pub async fn delete_task_for_good(pool: &SqlitePool, id: i64) -> Result<bool> {
    let Some((origin,)): Option<(String,)> =
        sqlx::query_as("SELECT origin FROM tasks WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await?
    else {
        return Ok(false);
    };
    cancel_pending(pool, "task", id).await?;
    if origin == "manual" {
        sqlx::query("DELETE FROM tasks WHERE id = ?")
            .bind(id)
            .execute(pool)
            .await?;
    } else {
        sqlx::query(
            "UPDATE tasks SET purged = 1, trashed_at = NULL, remind_at = NULL,
             status = CASE WHEN status IN ('open', 'late') THEN 'dismissed' ELSE status END,
             managed_by_source = 0 WHERE id = ?",
        )
        .bind(id)
        .execute(pool)
        .await?;
    }
    Ok(true)
}

/// Delete an event for good: manual rows disappear, synced rows keep a tombstone.
pub async fn delete_event_for_good(pool: &SqlitePool, id: i64) -> Result<bool> {
    let Some((manual,)): Option<(i64,)> = sqlx::query_as("SELECT manual FROM events WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?
    else {
        return Ok(false);
    };
    cancel_pending(pool, "event", id).await?;
    if manual != 0 {
        sqlx::query("DELETE FROM events WHERE id = ?")
            .bind(id)
            .execute(pool)
            .await?;
    } else {
        sqlx::query("UPDATE events SET purged = 1, hidden = 1, trashed_at = NULL, archived = 0 WHERE id = ?")
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok(true)
}

/// Empty the trash (trashed rows only). Returns how many rows went away.
pub async fn empty(pool: &SqlitePool) -> Result<usize> {
    purge_older_than(pool, "1 = 1").await
}

/// Worker tick: trash older than [`PURGE_DAYS`] goes for good.
pub async fn purge_expired(pool: &SqlitePool) -> Result<usize> {
    purge_older_than(
        pool,
        &format!("julianday(trashed_at) < julianday('now', '-{PURGE_DAYS} days')"),
    )
    .await
}

async fn purge_older_than(pool: &SqlitePool, cond: &str) -> Result<usize> {
    let mut count = 0;
    let tasks: Vec<(i64,)> = sqlx::query_as(&format!(
        "SELECT id FROM tasks WHERE trashed_at IS NOT NULL AND purged = 0 AND {cond}"
    ))
    .fetch_all(pool)
    .await?;
    for (id,) in tasks {
        count += delete_task_for_good(pool, id).await? as usize;
    }
    let events: Vec<(i64,)> = sqlx::query_as(&format!(
        "SELECT id FROM events WHERE trashed_at IS NOT NULL AND purged = 0 AND {cond}"
    ))
    .fetch_all(pool)
    .await?;
    for (id,) in events {
        count += delete_event_for_good(pool, id).await? as usize;
    }
    Ok(count)
}
