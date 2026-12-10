//! Subscribe to an iCalendar feed.
//!
//! Used for Moodle (calendar export URL), Outlook published calendars and any
//! other `.ics` endpoint. The parser lives in `helix_core::ics`.

use anyhow::{Context, Result};

use chrono_tz::Tz;
use reqwest::StatusCode;
use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED};
use serde::Deserialize;
use std::net::{IpAddr, SocketAddr};

use super::{Fetched, IncomingItem, SourceFetcher};

#[derive(Deserialize)]
pub struct IcsCfg {
    pub url: String,
    #[serde(default)]
    pub category: Option<String>,
}

/// Error text without the URL (it carries the token).
fn describe(e: &reqwest::Error) -> String {
    if e.is_redirect() {
        // Our policy's message is the source of the redirect error.
        let mut src: Option<&dyn std::error::Error> = std::error::Error::source(e);
        while let Some(inner) = src {
            if inner.source().is_none() {
                return inner.to_string();
            }
            src = inner.source();
        }
        return "redirection refusée".into();
    }
    if e.is_timeout() {
        return "délai dépassé".into();
    }
    if e.is_connect() {
        // May be our resolver refusing a private address.
        let mut src: Option<&dyn std::error::Error> = std::error::Error::source(e);
        while let Some(inner) = src {
            if inner.to_string().contains("allow_private_ics") {
                return PRIVATE_REFUSED.into();
            }
            src = inner.source();
        }
        return "connexion impossible".into();
    }
    "erreur réseau".into()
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

/// Max redirects followed, always to the same host.
const MAX_REDIRECTS: usize = 3;

/// Private, loopback, link-local, CGNAT (Tailscale), ULA… — targets a
/// server-side fetch must not reach unless `allow_private_ics` is set.
pub fn is_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || a == 0
                || (a == 100 && (64..=127).contains(&b)) // CGNAT 100.64/10
                || (a == 192 && b == 0 && v4.octets()[2] == 0) // 192.0.0/24
                || (a == 198 && (18..=19).contains(&b)) // benchmarking
                || a >= 240 // reserved
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback() || v6.is_unspecified() {
                return true;
            }
            let seg = v6.segments();
            let embedded_v4 = || {
                let o = v6.octets();
                std::net::Ipv4Addr::new(o[12], o[13], o[14], o[15])
            };
            // ::ffff:a.b.c.d (mapped), ::a.b.c.d (deprecated compatible) and
            // NAT64 64:ff9b::/96 all reach an IPv4 target: judge that one.
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_private_ip(IpAddr::V4(v4));
            }
            if seg[..6] == [0, 0, 0, 0, 0, 0] || seg[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                return is_private_ip(IpAddr::V4(embedded_v4()));
            }
            let first = seg[0];
            v6.is_multicast()
                || (first & 0xfe00) == 0xfc00 // ULA fc00::/7
                || (first & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (first == 0x2001 && seg[1] == 0x0db8) // documentation
        }
    }
}

/// Host names that only make sense on a local network.
pub fn is_private_hostname(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || !host.contains('.') {
        return true; // "localhost", "router", "nas"
    }
    [
        "localhost",
        "lan",
        "local",
        "internal",
        "home.arpa",
        "intranet",
        "corp",
    ]
    .iter()
    .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
}

/// Refuse a URL whose host is a private IP literal or a local name.
pub fn check_public_url(url: &reqwest::Url, allow_private: bool) -> Result<(), String> {
    if allow_private {
        return Ok(());
    }
    match url.host() {
        Some(url::Host::Ipv4(ip)) if is_private_ip(IpAddr::V4(ip)) => Err(PRIVATE_REFUSED.into()),
        Some(url::Host::Ipv6(ip)) if is_private_ip(IpAddr::V6(ip)) => Err(PRIVATE_REFUSED.into()),
        Some(url::Host::Domain(d)) if is_private_hostname(d) => Err(PRIVATE_REFUSED.into()),
        None => Err("adresse invalide : nom de domaine manquant".into()),
        _ => Ok(()),
    }
}

pub const PRIVATE_REFUSED: &str =
    "adresse locale ou privée refusée (autoriser avec [sources] allow_private_ics = true)";

/// DNS resolver that drops private addresses, so a public name pointing to
/// 10.x / 127.x (DNS rebinding) cannot be used to reach the local network.
struct PublicOnlyResolver;

impl reqwest::dns::Resolve for PublicOnlyResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let host = name.as_str().to_string();
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await?
                .filter(|a| !is_private_ip(a.ip()))
                .collect();
            if addrs.is_empty() {
                return Err(PRIVATE_REFUSED.into());
            }
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// Redirects: same host only (the token must never be sent elsewhere), no
/// downgrade from https, at most [`MAX_REDIRECTS`] hops.
fn redirect_policy(original: &reqwest::Url) -> reqwest::redirect::Policy {
    let host = original.host_str().unwrap_or_default().to_ascii_lowercase();
    let https = original.scheme() == "https";
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error("trop de redirections");
        }
        let next = attempt.url();
        if next.host_str().unwrap_or_default().to_ascii_lowercase() != host {
            return attempt.error("redirection vers un autre site refusée");
        }
        if https && next.scheme() != "https" {
            return attempt.error("redirection vers http refusée");
        }
        attempt.follow()
    })
}

pub struct IcsFeed {
    cfg: IcsCfg,
    tz: Tz,
    allow_private: bool,
    /// Validators of the last download, sent back for a conditional GET.
    etag: Option<String>,
    last_modified: Option<String>,
}

impl IcsFeed {
    pub fn from_config(
        raw: &str,
        tz: Tz,
        allow_private: bool,
        etag: Option<String>,
        last_modified: Option<String>,
    ) -> Result<Self> {
        Ok(Self {
            cfg: serde_json::from_str(raw).context("parsing ics source config")?,
            tz,
            allow_private,
            etag,
            last_modified,
        })
    }
}

#[async_trait::async_trait]
impl SourceFetcher for IcsFeed {
    fn kind(&self) -> &'static str {
        "ics"
    }

    async fn fetch(&self) -> Result<Fetched> {
        // The URL carries an access token: strip it from every error so it
        // never reaches logs, `sources.last_error` or the API.
        let url = reqwest::Url::parse(&fetch_url(&self.cfg.url))
            .map_err(|_| anyhow::anyhow!("adresse du flux ICS invalide"))?;
        check_public_url(&url, self.allow_private).map_err(|e| anyhow::anyhow!(e))?;
        let mut builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(45))
            .connect_timeout(std::time::Duration::from_secs(10))
            .redirect(redirect_policy(&url));
        if !self.allow_private {
            builder = builder.dns_resolver(std::sync::Arc::new(PublicOnlyResolver));
        }
        let mut request = builder
            .build()
            .map_err(|e| anyhow::anyhow!("client HTTP : {}", e.without_url()))?
            .get(url);
        if let Some(etag) = &self.etag {
            request = request.header(IF_NONE_MATCH, etag);
        }
        if let Some(last_modified) = &self.last_modified {
            request = request.header(IF_MODIFIED_SINCE, last_modified);
        }
        let mut resp = request
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("flux ICS injoignable : {}", describe(&e)))?;
        let status = resp.status();
        if status == StatusCode::NOT_MODIFIED {
            return Ok(Fetched::default());
        }
        if !status.is_success() {
            anyhow::bail!("le flux ICS a répondu {status}");
        }
        let header = |name| {
            resp.headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let etag = header(ETAG);
        let last_modified = header(LAST_MODIFIED);
        if resp
            .content_length()
            .is_some_and(|n| n > MAX_ICS_BYTES as u64)
        {
            anyhow::bail!(
                "flux ICS trop volumineux (max {} Mo)",
                MAX_ICS_BYTES / 1_000_000
            );
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| anyhow::anyhow!("lecture du flux ICS : {}", e.without_url()))?
        {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > MAX_ICS_BYTES {
                anyhow::bail!(
                    "flux ICS trop volumineux (max {} Mo)",
                    MAX_ICS_BYTES / 1_000_000
                );
            }
        }
        let body = String::from_utf8_lossy(&bytes);
        let parsed = helix_core::ics::parse(&body, self.tz);
        // Without a UID an unreadable block may hide any event: nothing is removed then.
        let complete = parsed.rejected_without_uid == 0;
        let unreadable = parsed.rejected_uids.len() + parsed.rejected_without_uid;
        let keep = parsed
            .rejected_uids
            .iter()
            .chain(&parsed.protected_uids)
            .cloned()
            .collect();
        let mut out = Vec::with_capacity(parsed.events.len());
        // Cancelled events are left out: the engine then removes them like
        // any future event that vanished from the feed.
        for ev in parsed.events.into_iter().filter(|e| !e.cancelled) {
            let mut item = IncomingItem::new(ev.uid.clone(), "event", ev.title);
            item.body_md = ev.description;
            item.start_at = Some(ev.start);
            item.end_at = ev.end;
            item.all_day = ev.all_day;
            item.location = ev.location;
            item.event_uid = Some(ev.uid);
            // Never copy the feed URL into items: it is a secret.
            item.category = self.cfg.category.clone();
            // Instants as RFC3339, date-only EXDATEs as YYYY-MM-DD (see recurrence::parse_exdates).
            let exdates: Vec<String> = ev
                .exdates
                .iter()
                .map(|d| d.to_rfc3339())
                .chain(
                    ev.exdate_days
                        .iter()
                        .map(|d| d.format("%Y-%m-%d").to_string()),
                )
                .collect();
            item.raw =
                Some(serde_json::json!({ "rrule": ev.rrule, "exdates": exdates }).to_string());
            out.push(item);
        }
        Ok(Fetched {
            items: Some(out),
            etag,
            last_modified,
            complete,
            keep,
            unreadable,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> reqwest::Url {
        reqwest::Url::parse(s).unwrap()
    }

    #[test]
    fn private_targets_are_refused() {
        for bad in [
            "https://127.0.0.1/x.ics",
            "https://10.1.2.3/x.ics",
            "https://172.20.0.1/x.ics",
            "https://192.168.1.50/x.ics",
            "https://169.254.169.254/latest",
            "https://100.100.1.1/x.ics",
            "https://[::1]/x.ics",
            "https://[fd12::1]/x.ics",
            "https://[fe80::1]/x.ics",
            "https://[::ffff:10.0.0.1]/x.ics",
            "https://[::10.0.0.1]/x.ics",
            "https://[64:ff9b::7f00:1]/x.ics",
            "https://[64:ff9b::c0a8:132]/x.ics",
            "https://localhost/x.ics",
            "https://api.localhost/x.ics",
            "https://nas.lan/x.ics",
            "https://printer.local/x.ics",
            "https://pve.home.arpa/x.ics",
            "https://svc.internal/x.ics",
            "https://router/x.ics",
        ] {
            assert!(check_public_url(&url(bad), false).is_err(), "{bad}");
            assert!(
                check_public_url(&url(bad), true).is_ok(),
                "{bad} with allow"
            );
        }
        for good in [
            "https://moodle.example.ch/x",
            "https://8.8.8.8/x",
            "https://[2606:4700::1111]/x",
            "https://[64:ff9b::808:808]/x",
        ] {
            assert!(check_public_url(&url(good), false).is_ok(), "{good}");
        }
    }
}
