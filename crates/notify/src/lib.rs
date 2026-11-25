use anyhow::Result;
use chrono::{Local, NaiveTime, Timelike};
use helix_core::config::NotificationsConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notice {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default = "default_priority")]
    pub priority: i32,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub click: Option<String>,
    #[serde(default)]
    pub actions: Option<String>,
}

fn default_priority() -> i32 {
    3
}

impl Notice {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            priority: 3,
            tags: Vec::new(),
            click: None,
            actions: None,
        }
    }

    pub fn priority(mut self, p: i32) -> Self {
        self.priority = p;
        self
    }

    pub fn tag(mut self, t: impl Into<String>) -> Self {
        self.tags.push(t.into());
        self
    }

    pub fn click(mut self, url: impl Into<String>) -> Self {
        self.click = Some(url.into());
        self
    }
}

#[derive(Clone)]
pub struct Notifier {
    cfg: NotificationsConfig,
    client: reqwest::Client,
}

impl Notifier {
    pub fn new(cfg: NotificationsConfig) -> Self {
        Self { cfg, client: reqwest::Client::new() }
    }

    pub fn ntfy_configured(&self) -> bool {
        !self.cfg.ntfy_topic.is_empty()
    }

    /// True inside the configured quiet window. The scheduler leaves
    /// low-priority notifications pending instead of dropping them.
    pub fn quiet(&self) -> bool {
        self.is_quiet()
    }

    pub async fn send(&self, n: &Notice) -> Result<()> {
        if self.is_quiet() && n.priority < 4 {
            tracing::debug!("quiet hours, skipping notification: {}", n.title);
            return Ok(());
        }
        let mut attempted = false;
        let mut delivered = false;
        let mut errors = Vec::new();
        if self.cfg.desktop {
            attempted = true;
            match self.desktop(n).await {
                Ok(()) => delivered = true,
                Err(e) => {
                    tracing::warn!("desktop notification failed: {e}");
                    errors.push(format!("bureau: {e}"));
                }
            }
        }
        if self.ntfy_configured() {
            attempted = true;
            match self.ntfy(n).await {
                Ok(()) => delivered = true,
                Err(e) => {
                    tracing::warn!("ntfy notification failed: {e}");
                    errors.push(format!("ntfy: {e}"));
                }
            }
        }
        if delivered {
            return Ok(());
        }
        if !attempted {
            anyhow::bail!("aucun canal de notification n'est configuré");
        }
        anyhow::bail!("échec de tous les canaux de notification : {}", errors.join(", "))
    }

    async fn desktop(&self, n: &Notice) -> Result<()> {
        let urgency = match n.priority {
            1 | 2 => "low",
            4 => "critical",
            5 => "critical",
            _ => "normal",
        };
        let status = tokio::process::Command::new("notify-send")
            .arg("-a")
            .arg("helix")
            .arg("-u")
            .arg(urgency)
            .arg(&n.title)
            .arg(&n.body)
            .status()
            .await?;
        if !status.success() {
            anyhow::bail!("notify-send exited with {status}");
        }
        Ok(())
    }

    async fn ntfy(&self, n: &Notice) -> Result<()> {
        let url = format!(
            "{}/{}",
            self.cfg.ntfy_url.trim_end_matches('/'),
            self.cfg.ntfy_topic
        );
        let mut req = self
            .client
            .post(&url)
            .header("Title", header_safe(&n.title))
            .header("Priority", n.priority.to_string())
            .header("Tags", n.tags.join(","));
        if let Some(click) = &n.click {
            req = req.header("Click", click);
        }
        if let Some(actions) = &n.actions {
            req = req.header("Actions", actions);
        }
        if !self.cfg.ntfy_token.is_empty() {
            req = req.bearer_auth(&self.cfg.ntfy_token);
        }
        let resp = req.body(n.body.clone()).send().await?;
        if !resp.status().is_success() {
            anyhow::bail!("ntfy returned {}", resp.status());
        }
        Ok(())
    }

    fn is_quiet(&self) -> bool {
        in_quiet_window(Local::now(), &self.cfg.quiet_start, &self.cfg.quiet_end)
    }
}

fn in_quiet_window(now: chrono::DateTime<Local>, start: &str, end: &str) -> bool {
    let Some(start) = parse_hhmm(start) else {
        return false;
    };
    let Some(end) = parse_hhmm(end) else {
        return false;
    };
    let t = NaiveTime::from_hms_opt(now.hour(), now.minute(), 0).unwrap_or_default();
    if start <= end {
        t >= start && t < end
    } else {
        t >= start || t < end
    }
}

fn parse_hhmm(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

fn header_safe(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .chars()
        .take(200)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    fn at(h: u32, m: u32) -> chrono::DateTime<Local> {
        Local.with_ymd_and_hms(2026, 11, 25, h, m, 0).unwrap()
    }

    #[test]
    fn parses_hh_mm() {
        assert!(parse_hhmm("22:00").is_some());
        assert!(parse_hhmm("07:00").is_some());
        assert!(parse_hhmm("7:00").is_some());
        assert!(parse_hhmm("25:00").is_none());
        assert!(parse_hhmm("").is_none());
    }

    #[test]
    fn quiet_window_wraps_midnight() {
        assert!(in_quiet_window(at(23, 0), "22:00", "07:00"));
        assert!(in_quiet_window(at(3, 0), "22:00", "07:00"));
        assert!(!in_quiet_window(at(12, 0), "22:00", "07:00"));
        assert!(!in_quiet_window(at(7, 0), "22:00", "07:00"));
    }

    #[test]
    fn quiet_window_same_day() {
        assert!(in_quiet_window(at(9, 0), "08:00", "17:00"));
        assert!(!in_quiet_window(at(18, 0), "08:00", "17:00"));
    }

    #[test]
    fn bad_times_never_mute() {
        assert!(!in_quiet_window(at(3, 0), "", ""));
        assert!(!in_quiet_window(at(3, 0), "nope", "07:00"));
    }

    #[tokio::test]
    async fn ntfy_push_includes_priority_and_open_app_link() {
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

        let mut cfg = NotificationsConfig::default();
        cfg.desktop = false;
        cfg.ntfy_url = format!("http://{address}");
        cfg.ntfy_topic = "helix-test-topic".into();
        cfg.quiet_start.clear();
        cfg.quiet_end.clear();

        let notice = Notice::new("Échéance dépassée", "À traiter dans Helix.")
            .priority(4)
            .click("https://helix.example.test");
        Notifier::new(cfg).send(&notice).await.unwrap();

        let request = server.join().unwrap().to_ascii_lowercase();
        assert!(request.starts_with("post /helix-test-topic "));
        assert!(request.contains("priority: 4"));
        assert!(request.contains("click: https://helix.example.test"));
    }

    #[tokio::test]
    async fn sending_fails_when_no_notification_channel_is_configured() {
        let mut cfg = NotificationsConfig::default();
        cfg.desktop = false;
        cfg.ntfy_topic.clear();
        cfg.quiet_start.clear();
        cfg.quiet_end.clear();
        let result = Notifier::new(cfg)
            .send(&Notice::new("Test", "Message"))
            .await;
        assert!(result.is_err());
    }
}
