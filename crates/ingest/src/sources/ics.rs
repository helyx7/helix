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
        let resp = reqwest::Client::new()
            .get(&self.cfg.url)
            .timeout(std::time::Duration::from_secs(45))
            .send()
            .await
            .context("fetching ICS feed")?
            .error_for_status()
            .context("ICS feed returned an error status")?;
        let body = resp.text().await.context("reading ICS body")?;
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
            item.url = Some(self.cfg.url.clone());
            item.category = self.cfg.category.clone();
            item.raw = Some(serde_json::json!({ "rrule": ev.rrule }).to_string());
            out.push(item);
        }
        Ok(out)
    }
}
