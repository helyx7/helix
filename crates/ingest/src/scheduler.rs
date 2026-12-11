//! Automatic sync loop. Reads the schedule from the database every tick, so
//! a change made in the UI applies within [`TICK`] without a restart.

use crate::Engine;
use chrono::Utc;
use chrono_tz::Tz;
use helix_core::schedule;
use std::sync::Arc;

const TICK: std::time::Duration = std::time::Duration::from_secs(30);
/// How often the health report is checked for problems that last (#28).
const HEALTH_EVERY: std::time::Duration = std::time::Duration::from_secs(5 * 60);
/// How often the retention rules run.
const CLEANUP_EVERY: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Run forever. `run_on_start` syncs once shortly after boot.
pub async fn run(engine: Arc<Engine>, run_on_start: bool) {
    let tz: Tz = engine
        .cfg
        .calendar
        .timezone
        .parse()
        .unwrap_or(chrono_tz::Europe::Zurich);
    if run_on_start {
        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        full_sync(&engine).await;
    }
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_health: Option<std::time::Instant> = None;
    let mut last_cleanup: Option<std::time::Instant> = None;
    loop {
        tick.tick().await;
        match schedule::status(&engine.pool, &engine.cfg.sync, tz).await {
            Ok((_, _, next)) if Utc::now() >= next => full_sync(&engine).await,
            Ok(_) => {}
            Err(e) => tracing::warn!("sync schedule: {e}"),
        }
        if last_health.is_none_or(|at| at.elapsed() >= HEALTH_EVERY) {
            last_health = Some(std::time::Instant::now());
            health_alerts(&engine).await;
        }
        if last_cleanup.is_none_or(|at| at.elapsed() >= CLEANUP_EVERY) {
            last_cleanup = Some(std::time::Instant::now());
            cleanup_pass(&engine).await;
        }
    }
}

/// Queue the ntfy alert for error problems that last; the notification worker sends it.
async fn health_alerts(engine: &Engine) {
    let now = Utc::now();
    let report = helix_core::health::report(&engine.cfg, &engine.pool, now).await;
    if let Err(e) = crate::reminders::enqueue_health_alerts(
        &engine.pool,
        &engine.cfg.server.base_url,
        &report.problems,
        now,
    )
    .await
    {
        tracing::warn!("health alerts: {e}");
    }
}

/// Retention rules (#22, #23, #54): trash past its days is deleted for good,
/// undecided past events are archived. Both use the saved cleanup settings.
pub async fn cleanup_pass(engine: &Engine) {
    let now = Utc::now();
    let settings = match helix_core::cleanup::load(&engine.pool, &engine.cfg.cleanup).await {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("cleanup settings: {e}");
            return;
        }
    };
    if let Err(e) = helix_core::trash::purge_expired_after(&engine.pool, settings.trash_days).await
    {
        tracing::warn!("trash purge failed: {e}");
    }
    match helix_core::trash::archive_past_events(&engine.pool, now, settings.past_event_days).await
    {
        Ok(0) => {}
        Ok(n) => tracing::info!("{n} événement(s) passé(s) archivé(s)"),
        Err(e) => tracing::warn!("archive past events failed: {e}"),
    }
    match helix_core::inbox::archive_read(&engine.pool, now, settings.read_item_days).await {
        Ok(0) => {}
        Ok(n) => tracing::info!("{n} élément(s) lu(s) archivé(s)"),
        Err(e) => tracing::warn!("archive read items failed: {e}"),
    }
}

/// Sync every enabled source and remember when it started (a slow or failing
/// run is not retried in a tight loop).
pub async fn full_sync(engine: &Engine) {
    let started = Utc::now();
    if let Err(e) = schedule::mark_full_sync(&engine.pool, started).await {
        tracing::warn!("cannot record sync time: {e}");
    }
    let results = engine.sync_all().await;
    let errors = results.iter().filter(|(_, o)| o.error.is_some()).count();
    tracing::info!(
        "scheduled sync: {} source(s), {errors} error(s)",
        results.len()
    );
}
