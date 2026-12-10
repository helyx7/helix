//! État du hub : ce qui ne marche pas, calculé à partir des faits (#28).
//!
//! `gather` lit la base et le disque, `assess` transforme les faits en
//! problèmes (pure fonction, testable sans horloge ni disque). `GET /api/health`
//! et `helix doctor` affichent le même résultat.

use crate::config::Config;
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sqlx::SqlitePool;

/// A source with no successful sync for this long is "muette".
pub const SILENT_HOURS: i64 = 24;
/// Failed ntfy sends counted over this window.
pub const FAILED_WINDOW_HOURS: i64 = 24;
/// Below this free space on the data disk, it is an error.
pub const DISK_MIN_GB: u64 = 2;
/// A local backup older than this is a warning.
pub const BACKUP_MAX_DAYS: f64 = 7.0;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SourceFact {
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub last_sync_at: Option<String>,
    pub last_status: Option<String>,
    pub last_error: Option<String>,
}

/// Raw facts, read from the database and the disk.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Facts {
    pub sources: Vec<SourceFact>,
    pub failed_sends: i64,
    pub last_sent_at: Option<String>,
    pub pending: i64,
    pub integrity_ok: bool,
    pub disk_free_gb: Option<u64>,
    pub backup_age_days: Option<f64>,
    pub db_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Problem {
    pub id: String,
    pub area: &'static str,
    pub level: Level,
    /// Short French title, shown in the summary.
    pub title: String,
    /// What is wrong, in French.
    pub detail: String,
    /// Concrete next step, in French.
    pub action: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Health {
    /// "ok" or "problems".
    pub status: &'static str,
    /// "Tout va bien" or "N problème(s)".
    pub summary: String,
    pub problems: Vec<Problem>,
    pub facts: Facts,
}

/// Pure: the problems implied by the facts at `now`, errors first.
pub fn assess(facts: &Facts, now: DateTime<Utc>) -> Vec<Problem> {
    let mut out = Vec::new();
    let silent_before = now - Duration::hours(SILENT_HOURS);
    for source in facts.sources.iter().filter(|s| s.enabled) {
        let id = format!("source:{}", source.name);
        if source.last_status.as_deref() == Some("error") {
            out.push(Problem {
                id,
                area: "sources",
                level: Level::Error,
                title: format!("Source en erreur : {}", source.name),
                detail: source
                    .last_error
                    .clone()
                    .unwrap_or_else(|| "la dernière synchro a échoué".into()),
                action: "Réglages → Sources : vérifie la source, puis « Synchroniser »".into(),
            });
            continue;
        }
        let last = source
            .last_sync_at
            .as_deref()
            .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.with_timezone(&Utc));
        match last {
            None => out.push(Problem {
                id,
                area: "sources",
                level: Level::Warning,
                title: format!("Source jamais synchronisée : {}", source.name),
                detail: "aucune synchro réussie pour cette source".into(),
                action: "Réglages → Sources : « Synchroniser »".into(),
            }),
            Some(t) if t < silent_before => out.push(Problem {
                id,
                area: "sources",
                level: Level::Warning,
                title: format!("Source muette : {}", source.name),
                detail: format!(
                    "aucune synchro depuis {} h",
                    (now - t).num_hours()
                ),
                action: "Réglages → Sources : « Synchroniser » ; si ça persiste, vérifie le lien".into(),
            }),
            Some(_) => {}
        }
    }
    if facts.failed_sends > 0 {
        out.push(Problem {
            id: "notifications:failed".into(),
            area: "notifications",
            level: Level::Warning,
            title: "Notifications en échec".into(),
            detail: format!(
                "{} envoi(s) ntfy échoué(s) en {FAILED_WINDOW_HOURS} h",
                facts.failed_sends
            ),
            action: "helix notify history, puis helix notify test".into(),
        });
    }
    if !facts.integrity_ok {
        out.push(Problem {
            id: "database:integrity".into(),
            area: "base",
            level: Level::Error,
            title: "Base de données abîmée".into(),
            detail: "la vérification d'intégrité SQLite échoue".into(),
            action: "Ne pas continuer à écrire : sauvegarder le dossier de données, puis vérifier avec helix doctor".into(),
        });
    }
    if let Some(gb) = facts.disk_free_gb.filter(|gb| *gb < DISK_MIN_GB) {
        out.push(Problem {
            id: "server:disk".into(),
            area: "serveur",
            level: Level::Error,
            title: "Disque presque plein".into(),
            detail: format!("{gb} Go libres sur le disque des données"),
            action: "Libérer de l'espace sur le disque des données".into(),
        });
    }
    match facts.backup_age_days {
        None => out.push(Problem {
            id: "server:backup".into(),
            area: "serveur",
            level: Level::Warning,
            title: "Aucune sauvegarde".into(),
            detail: "aucune sauvegarde locale trouvée".into(),
            action: "scripts/backup.sh, puis copie hors site".into(),
        }),
        Some(days) if days > BACKUP_MAX_DAYS => out.push(Problem {
            id: "server:backup".into(),
            area: "serveur",
            level: Level::Warning,
            title: "Sauvegarde ancienne".into(),
            detail: format!("dernière sauvegarde il y a {} jours", days.floor()),
            action: "scripts/backup.sh, puis copie hors site".into(),
        }),
        Some(_) => {}
    }
    out.sort_by_key(|p| p.level);
    out
}

/// Assemble the report: facts, problems and the one-line summary.
pub fn build(facts: Facts, now: DateTime<Utc>) -> Health {
    let problems = assess(&facts, now);
    let (status, summary) = match problems.len() {
        0 => ("ok", "Tout va bien".to_string()),
        1 => ("problems", "1 problème".to_string()),
        n => ("problems", format!("{n} problèmes")),
    };
    Health {
        status,
        summary,
        problems,
        facts,
    }
}

/// Read the facts from the database and the data directory.
pub async fn gather(cfg: &Config, pool: &SqlitePool, now: DateTime<Utc>) -> Facts {
    let rows: Vec<(String, String, bool, Option<String>, Option<String>, Option<String>)> =
        sqlx::query_as(
            "SELECT name, kind, enabled, last_sync_at, last_status, last_error
             FROM sources ORDER BY id",
        )
        .fetch_all(pool)
        .await
        .unwrap_or_default();
    let sources = rows
        .into_iter()
        .map(|(name, kind, enabled, last_sync_at, last_status, last_error)| SourceFact {
            name,
            kind,
            enabled,
            last_sync_at,
            last_status,
            last_error,
        })
        .collect();
    let (failed_sends,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM notifications WHERE status = 'failed'
         AND julianday(created_at) > julianday(?, ?)",
    )
    .bind(now.to_rfc3339())
    .bind(format!("-{FAILED_WINDOW_HOURS} hours"))
    .fetch_one(pool)
    .await
    .unwrap_or((0,));
    let (last_sent_at,): (Option<String>,) =
        sqlx::query_as("SELECT max(sent_at) FROM notifications WHERE status = 'sent'")
            .fetch_one(pool)
            .await
            .unwrap_or((None,));
    let (pending,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM notifications WHERE status = 'pending'")
            .fetch_one(pool)
            .await
            .unwrap_or((0,));
    // quick_check is a full scan but cheap for a personal hub; "ok" is the only good answer.
    let integrity: Vec<(String,)> = sqlx::query_as("PRAGMA quick_check")
        .fetch_all(pool)
        .await
        .unwrap_or_default();
    let integrity_ok = integrity.len() == 1 && integrity[0].0 == "ok";
    let data_dir = &cfg.paths.data_dir;
    Facts {
        sources,
        failed_sends,
        last_sent_at,
        pending,
        integrity_ok,
        disk_free_gb: crate::readiness::free_gb(data_dir),
        backup_age_days: crate::readiness::newest_backup_age_days(&data_dir.join("backups")),
        db_bytes: std::fs::metadata(cfg.db_path()).ok().map(|m| m.len()),
    }
}

/// Gather the facts and build the report.
pub async fn report(cfg: &Config, pool: &SqlitePool, now: DateTime<Utc>) -> Health {
    build(gather(cfg, pool, now).await, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap()
    }

    fn healthy() -> Facts {
        Facts {
            sources: vec![SourceFact {
                name: "Cours".into(),
                kind: "local".into(),
                enabled: true,
                last_sync_at: Some((now() - Duration::hours(1)).to_rfc3339()),
                last_status: Some("ok".into()),
                last_error: None,
            }],
            failed_sends: 0,
            last_sent_at: None,
            pending: 0,
            integrity_ok: true,
            disk_free_gb: Some(40),
            backup_age_days: Some(1.0),
            db_bytes: Some(1024),
        }
    }

    #[test]
    fn healthy_hub_says_all_is_well() {
        let report = build(healthy(), now());
        assert_eq!(report.status, "ok");
        assert_eq!(report.summary, "Tout va bien");
        assert!(report.problems.is_empty());
    }

    #[test]
    fn failing_and_silent_sources_are_reported_errors_first() {
        let mut f = healthy();
        f.sources[0].last_status = Some("error".into());
        f.sources[0].last_error = Some("HTTP 404".into());
        f.sources.push(SourceFact {
            name: "Moodle".into(),
            kind: "ics".into(),
            enabled: true,
            last_sync_at: Some((now() - Duration::hours(30)).to_rfc3339()),
            last_status: Some("ok".into()),
            last_error: None,
        });
        f.sources.push(SourceFact {
            name: "Jamais".into(),
            kind: "ics".into(),
            enabled: true,
            last_sync_at: None,
            last_status: None,
            last_error: None,
        });
        f.sources.push(SourceFact {
            name: "Coupée".into(),
            kind: "ics".into(),
            enabled: false,
            last_sync_at: None,
            last_status: Some("error".into()),
            last_error: Some("x".into()),
        });
        let report = build(f, now());
        let titles: Vec<&str> = report.problems.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Source en erreur : Cours",
                "Source muette : Moodle",
                "Source jamais synchronisée : Jamais",
            ]
        );
        assert_eq!(report.problems[0].detail, "HTTP 404");
        assert_eq!(report.problems[1].detail, "aucune synchro depuis 30 h");
        assert_eq!(report.summary, "3 problèmes");
        assert_eq!(report.status, "problems");
    }

    #[test]
    fn notifications_database_disk_and_backup_problems() {
        let mut f = healthy();
        f.failed_sends = 2;
        f.integrity_ok = false;
        f.disk_free_gb = Some(1);
        f.backup_age_days = Some(10.9);
        let problems = assess(&f, now());
        let ids: Vec<&str> = problems.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "database:integrity",
                "server:disk",
                "notifications:failed",
                "server:backup",
            ]
        );
        assert_eq!(problems[2].detail, "2 envoi(s) ntfy échoué(s) en 24 h");
        assert_eq!(problems[3].detail, "dernière sauvegarde il y a 10 jours");
    }

    #[test]
    fn missing_backup_is_a_warning() {
        let mut f = healthy();
        f.backup_age_days = None;
        let problems = assess(&f, now());
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].level, Level::Warning);
        assert_eq!(problems[0].title, "Aucune sauvegarde");
    }

    #[tokio::test]
    async fn gather_counts_only_recent_failed_sends() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let recent = (now() - Duration::hours(2)).to_rfc3339();
        let old = (now() - Duration::days(3)).to_rfc3339();
        for (status, created) in [("failed", &recent), ("failed", &old), ("sent", &recent)] {
            sqlx::query(
                "INSERT INTO notifications (title, status, created_at, sent_at) VALUES ('t', ?, ?, ?)",
            )
            .bind(status)
            .bind(created)
            .bind(created)
            .execute(&pool)
            .await
            .unwrap();
        }
        let cfg = Config::default();
        let facts = gather(&cfg, &pool, now()).await;
        assert_eq!(facts.failed_sends, 1);
        assert_eq!(facts.last_sent_at.as_deref(), Some(recent.as_str()));
        assert!(facts.integrity_ok);
    }
}
