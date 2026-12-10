//! Automatic sync loop. Reads the schedule from the database every tick, so
//! a change made in the UI applies within [`TICK`] without a restart.

use crate::Engine;
use chrono::Utc;
use chrono_tz::Tz;
use helix_core::schedule;
use std::sync::Arc;

const TICK: std::time::Duration = std::time::Duration::from_secs(30);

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
    loop {
        tick.tick().await;
        match schedule::status(&engine.pool, &engine.cfg.sync, tz).await {
            Ok((_, _, next)) if Utc::now() >= next => full_sync(&engine).await,
            Ok(_) => {}
            Err(e) => tracing::warn!("sync schedule: {e}"),
        }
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
