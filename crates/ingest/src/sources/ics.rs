//! Subscribe to an iCalendar feed.
//!
//! Used for Moodle (calendar export URL), Outlook published calendars and any
//! other `.ics` endpoint. The parser lives in `helix_core::ics`.

use anyhow::{Context, Result};

use chrono_tz::Tz;
use serde::Deserialize;

use super::{IncomingItem, SourceFetcher};

#[derive(Deserialize)]
pub struct IcsCfg {
    pub url: String,
    #[serde(default)]
    pub category: Option<String>,
}

/// Hard cap on a downloaded calendar (invariant: bounded downloads).
pub const MAX_ICS_BYTES: usize = 20_000_000;

/// `webcal://` (Outlook, Apple) is plain HTTPS underneath.
pub fn fetch_url(url: &str) -> String {
    match url.strip_prefix("webcal://") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    }
}

pub struct IcsFeed {
    cfg: IcsCfg,
    tz: Tz,
}

impl IcsFeed {
    pub fn from_config(raw: &str, tz: Tz) -> Result<Self> {
        Ok(Self {
            cfg: serde_json::from_str(raw).context("parsing ics source config")?,
            tz,
        })
    }
}

#[async_trait::async_trait]
impl SourceFetcher for IcsFeed {
    fn kind(&self) -> &'static str {
        "ics"
    }

    async fn fetch(&self) -> Result<Vec<IncomingItem>> {
        // The URL carries an access token: strip it from every error so it
        // never reaches logs, `sources.last_error` or the API.
        let mut resp = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(45))
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|e| anyhow::anyhow!("client HTTP : {}", e.without_url()))?
            .get(fetch_url(&self.cfg.url))
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("flux ICS injoignable : {}", e.without_url()))?;
        let status = resp.status();
        if !status.is_success() {
            anyhow::bail!("le flux ICS a répondu {status}");
        }
        if resp.content_length().is_some_and(|n| n > MAX_ICS_BYTES as u64) {
            anyhow::bail!("flux ICS trop volumineux (max {} Mo)", MAX_ICS_BYTES / 1_000_000);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| anyhow::anyhow!("lecture du flux ICS : {}", e.without_url()))?
        {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > MAX_ICS_BYTES {
                anyhow::bail!("flux ICS trop volumineux (max {} Mo)", MAX_ICS_BYTES / 1_000_000);
            }
        }
        let body = String::from_utf8_lossy(&bytes);
        let events = helix_core::ics::parse(&body, self.tz);
        let mut out = Vec::with_capacity(events.len());
        for ev in events {
            let mut item = IncomingItem::new(ev.uid.clone(), "event", ev.title);
            item.body_md = ev.description;
            item.start_at = Some(ev.start);
            item.end_at = ev.end;
            item.all_day = ev.all_day;
            item.location = ev.location;
            item.event_uid = Some(ev.uid);
            // Never copy the feed URL into items: it is a secret.
            item.category = self.cfg.category.clone();
            item.raw = Some(serde_json::json!({ "rrule": ev.rrule }).to_string());
            out.push(item);
        }
        Ok(out)
    }
}
