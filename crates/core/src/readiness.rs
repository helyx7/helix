//! Readiness checklist: what works, what is missing, what to do next.
//!
//! Used by `helix doctor`, `helix connect` and `GET /api/readiness`.
//! Every check is cheap, read-only and safe to run on every page load.

use crate::config::Config;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::SqlitePool;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Warn,
    Missing,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub label: &'static str,
    pub status: Status,
    /// Human-readable state, in French.
    pub detail: String,
    /// Concrete next step, when one is needed.
    pub action: Option<String>,
}

impl Check {
    fn new(
        id: &'static str,
        label: &'static str,
        status: Status,
        detail: impl Into<String>,
        action: Option<&str>,
    ) -> Self {
        Self {
            id,
            label,
            status,
            detail: detail.into(),
            action: action.map(str::to_string),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Readiness {
    pub checks: Vec<Check>,
    pub missing: usize,
    pub warnings: usize,
    pub ok: usize,
    pub android_ready: bool,
}

pub async fn check(cfg: &Config, pool: &SqlitePool) -> Readiness {
    let mut checks = Vec::new();

    checks.push(Check::new(
        "config",
        "Configuration",
        Status::Ok,
        Config::config_path().display().to_string(),
        None,
    ));

    let free = free_gb(&cfg.paths.data_dir);
    let (disk_status, disk_detail) = match free {
        Some(gb) if gb >= 10 => (Status::Ok, format!("{gb} Go libres sur le disque des données")),
        Some(gb) if gb >= 2 => (Status::Warn, format!("{gb} Go libres — surveiller l'espace")),
        Some(gb) => (
            Status::Missing,
            format!("{gb} Go libres seulement — libérer de l'espace"),
        ),
        None => (Status::Warn, "espace disque inconnu".to_string()),
    };
    checks.push(Check::new(
        "disk",
        "Espace disque",
        disk_status,
        disk_detail,
        None,
    ));

    let items = count(pool, "SELECT count(*) FROM items").await;
    let docs = count(pool, "SELECT count(*) FROM documents").await;
    checks.push(Check::new(
        "database",
        "Base de données",
        Status::Ok,
        format!("{} ({items} éléments, {docs} documents)", cfg.db_path().display()),
        None,
    ));

    let users = count(pool, "SELECT count(*) FROM users").await;
    if users == 0 {
        checks.push(Check::new(
            "account",
            "Compte",
            Status::Missing,
            "aucun compte : l'interface est inaccessible",
            Some("helix user add <nom>"),
        ));
    } else {
        checks.push(Check::new(
            "account",
            "Compte",
            Status::Ok,
            format!("{users} compte(s) local(aux)"),
            None,
        ));
    }

    let sources: Vec<(String, String, String)> =
        sqlx::query_as("SELECT kind, name, config FROM sources ORDER BY id")
            .fetch_all(pool)
            .await
            .unwrap_or_default();
    let kinds: Vec<&str> = sources.iter().map(|s| s.0.as_str()).collect();
    if sources.is_empty() {
        checks.push(Check::new(
            "sources",
            "Sources",
            Status::Missing,
            "aucune source configurée : le hub restera vide",
            Some("Réglages → Sources → « Ajouter une source », ou helix source add-ics …"),
        ));
    } else {
        checks.push(Check::new(
            "sources",
            "Sources",
            Status::Ok,
            format!("{} source(s) : {}", sources.len(), summarize(&kinds)),
            None,
        ));
    }

    let last: Option<(String, String)> = sqlx::query_as(
        "SELECT finished_at, status FROM sync_runs
         WHERE finished_at IS NOT NULL ORDER BY id DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .unwrap_or(None);
    match last {
        None => checks.push(Check::new(
            "sync",
            "Dernière synchro",
            Status::Warn,
            "aucune synchro terminée",
            Some("helix sync"),
        )),
        Some((finished, status)) => {
            let age = age_days(&finished);
            let due = cfg.sync.interval_hours * 2;
            let ok = age.is_some_and(|d| d <= due as f64) && status == "ok";
            checks.push(Check::new(
                "sync",
                "Dernière synchro",
                if ok { Status::Ok } else { Status::Warn },
                format!(
                    "{} ({})",
                    age.map(human_age).unwrap_or_else(|| finished.clone()),
                    status
                ),
                if ok { None } else { Some("helix sync") },
            ));
        }
    }

    let https = cfg.server.base_url.starts_with("https://");
    checks.push(Check::new(
        "https",
        "HTTPS / PWA",
        if https { Status::Ok } else { Status::Missing },
        if https {
            format!("{} — installable sur Android et iOS", cfg.server.base_url)
        } else {
            "adresse en http:// : la PWA ne peut pas s'installer".to_string()
        },
        if https {
            None
        } else {
            Some("tailscale serve (gratuit) ou Caddy + domaine — docs/REMOTE-ACCESS.md")
        },
    ));

    let ntfy = cfg.notifications.ntfy_enabled && !cfg.notifications.ntfy_topic.is_empty();
    let token = if cfg.notifications.ntfy_token.trim().is_empty() { "sans jeton" } else { "jeton configuré" };
    checks.push(Check::new(
        "ntfy",
        "Notifications ntfy",
        if ntfy { Status::Ok } else { Status::Missing },
        if ntfy {
            format!(
                "{} — sujet configuré, {token} (tester : helix notify test)",
                cfg.notifications.ntfy_url.trim_end_matches('/')
            )
        } else {
            "aucun sujet : pas de notification sur Android".to_string()
        },
        if ntfy {
            None
        } else {
            Some("choisir un sujet long et aléatoire dans config.toml, puis installer l'app ntfy")
        },
    ));

    // Action buttons carry single-use tokens through the ntfy server. On a
    // public server without an access token, anyone who knows the topic can
    // read them. Runtime settings (saved from the UI) override config.toml.
    let effective = crate::notifications::load_settings(pool, &cfg.notifications)
        .await
        .unwrap_or_else(|_| crate::config::NotificationSettings::from_config(&cfg.notifications));
    if ntfy_actions_exposed(
        effective.ntfy_enabled && ntfy,
        effective.ntfy_actions,
        &cfg.notifications.ntfy_token,
        &cfg.notifications.ntfy_url,
    ) {
        checks.push(Check::new(
            "ntfy_actions",
            "Boutons ntfy",
            Status::Warn,
            "boutons « Terminer / Reporter » actifs sur ntfy.sh public sans jeton : leurs jetons passent par ce serveur public",
            Some(
                "garder le sujet ntfy secret (long et aléatoire) et ne jamais exposer /api/notifications/action \
                 hors du tailnet Tailscale ; sinon ntfy_token ou ntfy_actions = false",
            ),
        ));
    }

    let pending = count(pool, "SELECT count(*) FROM notifications WHERE status = 'pending'").await;
    let failed = count(
        pool,
        "SELECT count(*) FROM notifications WHERE status = 'failed'
         AND julianday(created_at) > julianday('now', '-7 days')",
    )
    .await;
    let settings = crate::notifications::load_settings(pool, &cfg.notifications)
        .await
        .unwrap_or_else(|_| crate::config::NotificationSettings::from_config(&cfg.notifications));
    let leads = settings.lead_days.iter().map(|d| d.to_string()).collect::<Vec<_>>().join("/");
    let digest = if settings.digest_enabled {
        format!("résumé à {}", settings.digest_time)
    } else {
        "pas de résumé quotidien".to_string()
    };
    checks.push(Check::new(
        "scheduler",
        "Rappels planifiés",
        if failed == 0 { Status::Ok } else { Status::Warn },
        {
            let base = format!("rappels {leads} jours, {digest}");
            match (pending, failed) {
                (0, 0) => format!("{base}, rien en attente"),
                (p, 0) => format!("{base} — {p} en attente"),
                (p, f) => format!("{base} — {p} en attente, {f} échec(s) cette semaine"),
            }
        },
        if failed == 0 { None } else { Some("voir : helix notify history") },
    ));

    let wg = on_path("wg");
    checks.push(Check::new(
        "wireguard",
        "WireGuard",
        if wg { Status::Ok } else { Status::Warn },
        if wg {
            "wireguard-tools installé".to_string()
        } else {
            "non installé : accès distant auto-hébergé indisponible".to_string()
        },
        if wg {
            None
        } else {
            Some("sudo apt install wireguard-tools, puis deploy/wg0.conf.example")
        },
    ));

    let tailscale = on_path("tailscale");
    let ts_up = tailscale && cmd_ok("tailscale", &["status"]);
    checks.push(Check::new(
        "tailscale",
        "Tailscale",
        if ts_up { Status::Ok } else { Status::Warn },
        if ts_up {
            "connecté : HTTPS mobile disponible via tailscale serve".to_string()
        } else if tailscale {
            "installé mais non connecté".to_string()
        } else {
            "non installé : pas de solution HTTPS immédiate".to_string()
        },
        if ts_up {
            None
        } else {
            Some("installer Tailscale puis : sudo tailscale up && sudo tailscale serve --bg <port Helix>")
        },
    ));

    let remote_ok = wg || ts_up || https;
    checks.push(Check::new(
        "remote",
        "Accès distant",
        if remote_ok { Status::Ok } else { Status::Missing },
        if remote_ok {
            "au moins un chemin existe (WireGuard, Tailscale ou HTTPS public)".to_string()
        } else {
            "aucun chemin : le hub n'est joignable que sur ce réseau".to_string()
        },
        if remote_ok {
            None
        } else {
            Some(
                "WireGuard + redirection UDP 51820 si IPv4 publique ; sinon Tailscale ; VPS relais (~6 CHF/mois) en dernier recours",
            )
        },
    ));

    checks.push(Check::new(
        "vps",
        "VPS",
        Status::Ok,
        "aucun VPS nécessaire : IPv4 publique Swisscom, redirection UDP 51820 côté routeur. Un relais (~6 CHF/mois) seulement si le routeur refuse la redirection.",
        None,
    ));

    let has_moodle = sources
        .iter()
        .any(|s| s.0 == "ics" && s.2.to_lowercase().contains("moodle"));
    checks.push(Check::new(
        "moodle",
        "Moodle EPSIC",
        if has_moodle { Status::Ok } else { Status::Warn },
        if has_moodle {
            "flux ICS Moodle configuré".to_string()
        } else {
            "aucun flux Moodle : cours et échéances absents".to_string()
        },
        if has_moodle {
            None
        } else {
            Some("moodle.epsic.ch > Calendrier > Exporter > Obtenir l'URL, puis helix source add-ics")
        },
    ));

    let has_graph = sources.iter().any(|s| s.0 == "graph");
    let has_outlook_ics = sources
        .iter()
        .any(|s| s.0 == "ics" && s.2.to_lowercase().contains("outlook"));
    checks.push(Check::new(
        "microsoft",
        "Microsoft 365 / Teams",
        if has_graph || has_outlook_ics {
            Status::Ok
        } else {
            Status::Warn
        },
        if has_graph {
            "source Graph configurée (mails, calendrier, fichiers, Teams)".to_string()
        } else if has_outlook_ics {
            "calendriers Outlook via ICS ; mails, Teams et SharePoint restent hors périmètre".to_string()
        } else {
            "pas encore branché : Outlook/Teams via Graph, plan B ICS".to_string()
        },
        if has_graph || has_outlook_ics {
            None
        } else {
            Some("docs/OUTLOOK.md : ICS immédiat, ou Graph avec consentement Entra")
        },
    ));

    let has_local = sources.iter().any(|s| s.0 == "local");
    checks.push(Check::new(
        "obsidian",
        "Obsidian",
        if has_local { Status::Ok } else { Status::Warn },
        if has_local {
            "dossier local configuré (vault ou notes)".to_string()
        } else {
            "aucun vault branché".to_string()
        },
        if has_local {
            None
        } else {
            Some("helix source add-local \"Obsidian\" ~/chemin/du/vault")
        },
    ));

    let backup_age = newest_backup_age_days(&cfg.paths.data_dir.join("backups"));
    checks.push(Check::new(
        "backup",
        "Sauvegarde",
        match backup_age {
            Some(d) if d <= 7.0 => Status::Ok,
            Some(_) => Status::Warn,
            None => Status::Missing,
        },
        match backup_age {
            Some(d) => format!("dernière sauvegarde locale il y a {}", human_age(d)),
            None => "aucune sauvegarde locale".to_string(),
        },
        if backup_age.is_some_and(|d| d <= 7.0) {
            Some("copier la sauvegarde hors site (Borg/kDrive/disque externe)")
        } else {
            Some("scripts/backup.sh, puis copie hors site")
        },
    ));

    let service = cmd_ok("systemctl", &["--user", "is-active", "--quiet", "helix"])
        || cmd_ok("systemctl", &["is-active", "--quiet", "helix"]);
    checks.push(Check::new(
        "service",
        "Service",
        if service { Status::Ok } else { Status::Warn },
        if service {
            "helix tourne comme service systemd".to_string()
        } else {
            "pas de service actif : le hub s'arrête à la fermeture du terminal".to_string()
        },
        if service {
            None
        } else {
            Some("scripts/install.sh (ou install.sh system sur le Pi)")
        },
    ));

    checks.push(Check::new(
        "android",
        "Téléphone Android",
        if https && ntfy {
            Status::Ok
        } else if https || ntfy {
            Status::Warn
        } else {
            Status::Missing
        },
        if https && ntfy {
            format!("prêt : ouvrir {} dans Chrome puis « Installer l'application »", cfg.server.base_url)
        } else if !https && ntfy {
            "HTTPS manquant : la PWA ne peut pas s'installer (ntfy est prêt)".to_string()
        } else if https {
            "HTTPS prêt, mais pas de notifications (ntfy)".to_string()
        } else {
            "il manque HTTPS et un sujet ntfy".to_string()
        },
        if https && ntfy {
            None
        } else {
            Some("docs/ANDROID.md — 5 minutes, une seule fois")
        },
    ));

    // Missing first, then warnings, then everything that works.
    let rank = |s: Status| match s {
        Status::Missing => 0,
        Status::Warn => 1,
        Status::Ok => 2,
    };
    checks.sort_by_key(|c| rank(c.status));

    let missing = checks.iter().filter(|c| c.status == Status::Missing).count();
    let warnings = checks.iter().filter(|c| c.status == Status::Warn).count();
    let ok = checks.iter().filter(|c| c.status == Status::Ok).count();

    Readiness {
        checks,
        missing,
        warnings,
        ok,
        android_ready: https && ntfy,
    }
}

/// True when ntfy action buttons are on, no ntfy token is set and the ntfy
/// server is the public `ntfy.sh`.
fn ntfy_actions_exposed(ntfy_on: bool, actions: bool, token: &str, url: &str) -> bool {
    let host = url
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split(['/', ':'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let public = host == "ntfy.sh" || host.ends_with(".ntfy.sh");
    ntfy_on && actions && token.trim().is_empty() && public
}

fn summarize(kinds: &[&str]) -> String {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for kind in kinds {
        match counts.iter_mut().find(|(k, _)| k == kind) {
            Some((_, n)) => *n += 1,
            None => counts.push((kind.to_string(), 1)),
        }
    }
    counts
        .into_iter()
        .map(|(k, n)| format!("{k}×{n}"))
        .collect::<Vec<_>>()
        .join(", ")
}

async fn count(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_as::<_, (i64,)>(sql)
        .fetch_one(pool)
        .await
        .map(|r| r.0)
        .unwrap_or(0)
}

fn age_days(rfc3339: &str) -> Option<f64> {
    let then = DateTime::parse_from_rfc3339(rfc3339)
        .ok()?
        .with_timezone(&Utc);
    Some((Utc::now() - then).num_minutes() as f64 / 1440.0)
}

fn human_age(days: f64) -> String {
    if days < 1.0 / 24.0 {
        "quelques minutes".into()
    } else if days < 1.0 {
        format!("{:.0} h", days * 24.0)
    } else {
        format!("{days:.0} j")
    }
}

fn on_path(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|p| p.join(bin).is_file()))
        .unwrap_or(false)
}

fn cmd_ok(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn free_gb(path: &Path) -> Option<u64> {
    let out = Command::new("df")
        .arg("-Pk")
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().nth(1)?;
    let kb: u64 = line.split_whitespace().nth(3)?.parse().ok()?;
    Some(kb / 1024 / 1024)
}

fn newest_backup_age_days(dir: &Path) -> Option<f64> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut newest: Option<std::time::SystemTime> = None;
    for entry in entries.flatten() {
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                let modified = meta.modified().ok()?;
                newest = Some(match newest {
                    Some(current) if current > modified => current,
                    _ => modified,
                });
            }
        }
    }
    let modified = newest?;
    let age = std::time::SystemTime::now().duration_since(modified).ok()?;
    Some(age.as_secs_f64() / 86400.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_age_units() {
        assert_eq!(human_age(0.01), "quelques minutes");
        assert_eq!(human_age(0.5), "12 h");
        assert_eq!(human_age(3.2), "3 j");
    }

    #[test]
    fn ntfy_actions_warning_only_for_public_server_without_token() {
        assert!(ntfy_actions_exposed(true, true, "", "https://ntfy.sh"));
        assert!(ntfy_actions_exposed(true, true, " ", "https://NTFY.sh/"));
        assert!(!ntfy_actions_exposed(true, true, "tk_x", "https://ntfy.sh"));
        assert!(!ntfy_actions_exposed(true, false, "", "https://ntfy.sh"));
        assert!(!ntfy_actions_exposed(false, true, "", "https://ntfy.sh"));
        assert!(!ntfy_actions_exposed(true, true, "", "https://ntfy.example.org"));
        assert!(!ntfy_actions_exposed(true, true, "", "http://pi.tailnet.ts.net:8080"));
    }

    #[test]
    fn summarize_counts() {
        assert_eq!(summarize(&["ics", "ics", "local"]), "ics×2, local×1");
    }

    #[test]
    fn age_parses_rfc3339() {
        assert!(age_days("2026-11-25T12:00:00Z").is_some());
        assert!(age_days("nope").is_none());
    }
}
