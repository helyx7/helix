use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "helix";
pub const DEFAULT_PORT: u16 = 8787;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub paths: PathsConfig,
    pub notifications: NotificationsConfig,
    pub sync: SyncConfig,
    pub calendar: CalendarConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub bind: String,
    pub port: u16,
    /// Public base URL, used in links and calendar feeds.
    pub base_url: String,
    /// Set true when served over HTTPS (WireGuard + Caddy, or a tunnel).
    pub secure_cookies: bool,
    pub session_hours: i64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1".into(),
            port: DEFAULT_PORT,
            base_url: format!("http://127.0.0.1:{DEFAULT_PORT}"),
            secure_cookies: false,
            session_hours: 24 * 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DatabaseConfig {
    /// Optional override; defaults to <data_dir>/helix.db
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PathsConfig {
    pub data_dir: PathBuf,
}

impl Default for PathsConfig {
    fn default() -> Self {
        let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
        Self { data_dir: base.join(APP_NAME) }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationsConfig {
    pub desktop: bool,
    pub ntfy_url: String,
    pub ntfy_topic: String,
    pub ntfy_token: String,
    /// "HH:MM" local time; no notifications inside the quiet window.
    pub quiet_start: String,
    pub quiet_end: String,
    /// Remind this many days before a due date, comma separated.
    pub lead_days: String,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            desktop: true,
            ntfy_url: "https://ntfy.sh".into(),
            ntfy_topic: String::new(),
            ntfy_token: String::new(),
            quiet_start: "22:30".into(),
            quiet_end: "07:00".into(),
            lead_days: "7,3,1".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncConfig {
    /// Full refresh cadence. 72 hours = every 3 days.
    pub interval_hours: i64,
    pub run_on_start: bool,
    /// Hard timeout per source, seconds.
    pub source_timeout_secs: u64,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self { interval_hours: 72, run_on_start: true, source_timeout_secs: 180 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarConfig {
    pub timezone: String,
    /// Secret used in the read-only ICS feed URL.
    pub token: String,
}

impl Default for CalendarConfig {
    fn default() -> Self {
        Self { timezone: "Europe/Zurich".into(), token: String::new() }
    }
}

impl Config {
    pub fn config_path() -> PathBuf {
        if let Ok(p) = std::env::var("HELIX_CONFIG") {
            return PathBuf::from(p);
        }
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join(APP_NAME).join("config.toml")
    }

    pub fn load() -> Result<Self> {
        let path = Self::config_path();
        let exists = path.exists();
        let mut cfg = if exists {
            let text = fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?
        } else {
            Self::default()
        };

        // Persist the file itself (generated token, new defaults) BEFORE
        // applying environment overrides. Environment is runtime-only: a dev
        // server started with HELIX_PORT=8790 must never rewrite the real
        // config and move the systemd service to another port.
        let mut needs_save = !exists;
        if cfg.calendar.token.is_empty() {
            cfg.calendar.token = random_hex(24);
            needs_save = true;
        }
        if needs_save {
            cfg.save(&path)?;
        }

        cfg.apply_env();
        Ok(cfg)
    }

    fn apply_env(&mut self) {
        if let Ok(v) = std::env::var("HELIX_BIND") {
            self.server.bind = v;
        }
        if let Some(v) = std::env::var("HELIX_PORT").ok().and_then(|v| v.parse().ok()) {
            self.server.port = v;
        }
        if let Ok(v) = std::env::var("HELIX_BASE_URL") {
            self.server.base_url = v;
        }
        if let Ok(v) = std::env::var("HELIX_DATA_DIR") {
            self.paths.data_dir = PathBuf::from(v);
        }
        if let Ok(v) = std::env::var("HELIX_NTFY_URL") {
            self.notifications.ntfy_url = v;
        }
        if let Ok(v) = std::env::var("HELIX_NTFY_TOPIC") {
            self.notifications.ntfy_topic = v;
        }
        if let Ok(v) = std::env::var("HELIX_SECURE_COOKIES") {
            self.server.secure_cookies = matches!(v.as_str(), "1" | "true" | "yes");
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn db_path(&self) -> PathBuf {
        self.database
            .path
            .clone()
            .unwrap_or_else(|| self.paths.data_dir.join("helix.db"))
    }

    pub fn documents_dir(&self) -> PathBuf {
        self.paths.data_dir.join("documents")
    }

    pub fn blobs_dir(&self) -> PathBuf {
        self.paths.data_dir.join("blobs")
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [&self.paths.data_dir, &self.documents_dir(), &self.blobs_dir()] {
            fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        Ok(())
    }

    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.server.bind, self.server.port)
    }
}

pub fn random_hex(bytes: usize) -> String {
    use rand::RngCore;
    let mut buf = vec![0u8; bytes];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    hex::encode(buf)
}
