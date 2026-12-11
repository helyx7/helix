pub mod auth;
pub mod cleanup;
pub mod config;
pub mod db;
pub mod health;
pub mod ics;
pub mod inbox;
pub mod mask;
pub mod models;
pub mod notifications;
pub mod readiness;
pub mod recurrence;
pub mod schedule;
pub mod stats;
pub mod syncerr;
pub mod trash;

pub use config::Config;

/// Version baked at build time (`git describe`, or « inconnue »): shown in À propos and État du hub.
pub const BUILD_VERSION: &str = env!("HELIX_BUILD_VERSION");
