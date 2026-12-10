use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;

#[derive(Debug, Clone)]
pub struct IcsEvent {
    pub uid: String,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start: DateTime<Utc>,
    pub end: Option<DateTime<Utc>>,
    pub all_day: bool,
    pub rrule: Option<String>,
    /// `STATUS:CANCELLED`: the organiser cancelled it.
    pub cancelled: bool,
    /// `RECURRENCE-ID`: this VEVENT overrides one occurrence of the series with this UID.
    pub recurrence_id: Option<String>,
}

#[derive(Default)]
struct Raw {
    uid: Option<String>,
    summary: Option<String>,
    description: Option<String>,
    location: Option<String>,
    dtstart: Option<(String, Vec<String>)>,
    dtend: Option<(String, Vec<String>)>,
    rrule: Option<String>,
    status: Option<String>,
    recurrence_id: Option<String>,
}

impl Raw {
    fn set(&mut self, key: &str, value: &str) {
        let mut parts = key.split(';');
        let name = parts.next().unwrap_or("").to_ascii_uppercase();
        let params: Vec<String> = parts.map(|p| p.to_string()).collect();
        match name.as_str() {
            "UID" => self.uid = Some(value.to_string()),
            "SUMMARY" => self.summary = Some(unescape(value)),
            "DESCRIPTION" => self.description = Some(unescape(value)),
            "LOCATION" => self.location = Some(unescape(value)),
            "DTSTART" => self.dtstart = Some((value.to_string(), params)),
            "DTEND" => self.dtend = Some((value.to_string(), params)),
            "RRULE" => self.rrule = Some(value.to_string()),
            "STATUS" => self.status = Some(value.trim().to_ascii_uppercase()),
            "RECURRENCE-ID" => self.recurrence_id = Some(value.trim().to_string()),
            _ => {}
        }
    }

    fn into_event(self, default_tz: Tz) -> Option<IcsEvent> {
        let (raw_start, start_params) = self.dtstart?;
        let (start, all_day) = parse_dt(&raw_start, &start_params, default_tz)?;
        let end = self
            .dtend
            .and_then(|(v, p)| parse_dt(&v, &p, default_tz).map(|(d, _)| d));
        Some(IcsEvent {
            uid: self.uid.unwrap_or_else(|| format!("helix-{}", start.timestamp())),
            title: self.summary.unwrap_or_else(|| "(sans titre)".into()),
            description: self.description,
            location: self.location,
            start,
            end,
            all_day,
            rrule: self.rrule,
            cancelled: self.status.as_deref() == Some("CANCELLED"),
            recurrence_id: self.recurrence_id,
        })
    }
}

/// Result of [`parse`].
pub struct Parsed {
    pub events: Vec<IcsEvent>,
    /// VEVENT blocks that could not be read (bad or unsupported DTSTART…).
    /// Cancelled events and overrides left out on purpose are not counted.
    pub rejected: usize,
}

/// Events of a feed. An occurrence override (`RECURRENCE-ID`) is left out when
/// its series master (same UID, no `RECURRENCE-ID`) is in the same feed: the
/// master's RRULE already shows the series, and the override would duplicate
/// it. Without a master the override is kept as a normal event.
pub fn parse(input: &str, default_tz: Tz) -> Parsed {
    let unfolded = input
        .replace("\r\n ", "")
        .replace("\r\n\t", "")
        .replace('\n', "\n")
        .replace("\n ", "")
        .replace("\n\t", "");

    let mut out = Vec::new();
    let mut masters = std::collections::HashSet::new();
    let mut rejected = 0;
    let mut cur: Option<Raw> = None;
    for line in unfolded.lines() {
        let line = line.trim_end_matches('\r');
        if line.eq_ignore_ascii_case("BEGIN:VEVENT") {
            cur = Some(Raw::default());
        } else if line.eq_ignore_ascii_case("END:VEVENT") {
            if let Some(raw) = cur.take() {
                // Recorded even if the master itself is unreadable: its series still exists.
                if raw.recurrence_id.is_none() {
                    masters.extend(raw.uid.clone());
                }
                match raw.into_event(default_tz) {
                    Some(ev) => out.push(ev),
                    None => rejected += 1,
                }
            }
        } else if let Some(raw) = cur.as_mut() {
            if let Some((k, v)) = line.split_once(':') {
                raw.set(k, v);
            }
        }
    }
    out.retain(|e| e.recurrence_id.is_none() || !masters.contains(&e.uid));
    Parsed { events: out, rejected }
}

fn parse_dt(value: &str, params: &[String], default_tz: Tz) -> Option<(DateTime<Utc>, bool)> {
    let value = value.trim();
    let is_date = params.iter().any(|p| p.eq_ignore_ascii_case("VALUE=DATE")) || value.len() == 8;
    if is_date {
        let d = NaiveDate::parse_from_str(value, "%Y%m%d").ok()?;
        let naive = d.and_hms_opt(0, 0, 0)?;
        let local = default_tz.from_local_datetime(&naive).earliest()?;
        return Some((local.with_timezone(&Utc), true));
    }
    if let Some(stripped) = value.strip_suffix('Z') {
        let naive = NaiveDateTime::parse_from_str(stripped, "%Y%m%dT%H%M%S").ok()?;
        return Some((Utc.from_utc_datetime(&naive), false));
    }
    let naive = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S")
        .or_else(|_| NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M"))
        .ok()?;
    let tz = params
        .iter()
        .find_map(|p| p.strip_prefix("TZID="))
        .and_then(|name| name.parse::<Tz>().ok())
        .unwrap_or(default_tz);
    let local = tz.from_local_datetime(&naive).earliest()?;
    Some((local.with_timezone(&Utc), false))
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// TEXT value escaping (RFC 5545 §3.3.11). CRLF/CR become `\n`; other
/// control characters are dropped so a title cannot inject a property line.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("\\n");
            }
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// UID and RRULE are not TEXT values: keep a safe character set only.
fn sanitize_token(s: &str, allowed: impl Fn(char) -> bool) -> String {
    s.chars().filter(|c| !c.is_control() && allowed(*c)).take(500).collect()
}

fn fold(line: &str) -> String {
    if line.chars().count() <= 73 {
        return format!("{line}\r\n");
    }
    let mut out = String::new();
    let mut count = 0;
    for c in line.chars() {
        if count == 73 {
            out.push_str("\r\n ");
            count = 1;
        } else {
            count += 1;
        }
        out.push(c);
    }
    out.push_str("\r\n");
    out
}

/// Write a calendar. All-day dates are written in `tz` (they are stored as
/// local midnight in UTC, which is the previous day east of Greenwich).
pub fn calendar(name: &str, events: &[IcsEvent], tz: Tz) -> String {
    let mut s = String::new();
    s.push_str("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//helix//hub//FR\r\nCALSCALE:GREGORIAN\r\nMETHOD:PUBLISH\r\n");
    s.push_str(&fold(&format!("X-WR-CALNAME:{}", escape(name))));
    for e in events {
        s.push_str("BEGIN:VEVENT\r\n");
        let uid = sanitize_token(&e.uid, |c| c.is_ascii_graphic() && !matches!(c, ';' | ',' | ':' | '"'));
        s.push_str(&fold(&format!("UID:{}", if uid.is_empty() { "helix-event".into() } else { uid })));
        s.push_str(&fold(&format!(
            "DTSTAMP:{}",
            Utc::now().format("%Y%m%dT%H%M%SZ")
        )));
        if e.all_day {
            let start = e.start.with_timezone(&tz);
            s.push_str(&fold(&format!("DTSTART;VALUE=DATE:{}", start.format("%Y%m%d"))));
            let end = e.end.map(|d| d.with_timezone(&tz)).unwrap_or(start + chrono::Duration::days(1));
            s.push_str(&fold(&format!("DTEND;VALUE=DATE:{}", end.format("%Y%m%d"))));
        } else {
            s.push_str(&fold(&format!("DTSTART:{}", e.start.format("%Y%m%dT%H%M%SZ"))));
            if let Some(end) = e.end {
                s.push_str(&fold(&format!("DTEND:{}", end.format("%Y%m%dT%H%M%SZ"))));
            }
        }
        s.push_str(&fold(&format!("SUMMARY:{}", escape(&e.title))));
        if let Some(d) = &e.description {
            s.push_str(&fold(&format!("DESCRIPTION:{}", escape(d))));
        }
        if let Some(l) = &e.location {
            s.push_str(&fold(&format!("LOCATION:{}", escape(l))));
        }
        if let Some(r) = &e.rrule {
            let r = sanitize_token(r.trim_start_matches("RRULE:"), |c| c.is_ascii_alphanumeric() || matches!(c, '=' | ';' | ',' | '-' | '+'));
            if !r.is_empty() {
                s.push_str(&fold(&format!("RRULE:{r}")));
            }
        }
        s.push_str("END:VEVENT\r\n");
    }
    s.push_str("END:VCALENDAR\r\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_cannot_inject_properties_and_all_day_uses_local_date() {
        let tz = chrono_tz::Europe::Zurich;
        let start = tz.with_ymd_and_hms(2026, 12, 24, 0, 0, 0).unwrap().with_timezone(&Utc);
        let ev = IcsEvent {
            uid: "x\r\nATTENDEE:evil@x;y".into(),
            title: "Noël\r\nATTENDEE:mailto:evil@example.com\u{7}".into(),
            description: Some("ligne 1\rligne 2".into()),
            location: None,
            start,
            end: None,
            all_day: true,
            rrule: Some("FREQ=DAILY\r\nATTENDEE:x".into()),
            cancelled: false,
            recurrence_id: None,
        };
        let out = calendar("Test", &[ev], tz);
        assert!(!out.lines().any(|l| l.starts_with("ATTENDEE")), "{out}");
        assert!(out.contains("SUMMARY:Noël\\nATTENDEE:mailto:evil@example.com\r\n"), "{out}");
        assert!(out.contains("DESCRIPTION:ligne 1\\nligne 2"));
        assert!(out.contains("DTSTART;VALUE=DATE:20261224"), "{out}");
        assert!(out.contains("DTEND;VALUE=DATE:20261225"));
        assert!(out.contains("UID:xATTENDEEevil@xy"), "{out}");
        assert!(out.contains("RRULE:FREQ=DAILYATTENDEEx"));
    }

    #[test]
    fn parses_tzid_and_all_day() {
        let input = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Test\r\nDTSTART;TZID=Europe/Zurich:20261125T080000\r\nDTEND;TZID=Europe/Zurich:20261125T090000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b\r\nSUMMARY:Jour\r\nDTSTART;VALUE=DATE:20261126\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let evs = parse(input, chrono_tz::Europe::Zurich).events;
        assert_eq!(evs.len(), 2);
        assert!(!evs[0].all_day);
        assert_eq!(evs[0].start.format("%H:%M").to_string(), "07:00");
        assert!(evs[1].all_day);
    }

    #[test]
    fn reads_cancelled_status() {
        let input = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nSTATUS:CANCELLED\r\nDTSTART:20261125T080000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b\r\nSTATUS:CONFIRMED\r\nDTSTART:20261125T080000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let evs = parse(input, chrono_tz::UTC).events;
        assert_eq!(evs.iter().map(|e| e.cancelled).collect::<Vec<_>>(), [true, false]);
    }

    #[test]
    fn reads_recurrence_override_apart_from_master() {
        let input = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:s\r\nRRULE:FREQ=WEEKLY\r\nDTSTART:20261125T080000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:s\r\nRECURRENCE-ID;TZID=Europe/Zurich:20261202T090000\r\nDTSTART:20261202T100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let evs = parse(input, chrono_tz::UTC).events;
        assert_eq!(evs.len(), 1, "the override is dropped, the master keeps its RRULE");
        assert_eq!(evs[0].rrule.as_deref(), Some("FREQ=WEEKLY"));
        assert_eq!(evs[0].recurrence_id, None);
    }

    #[test]
    fn override_without_master_is_kept_as_an_event() {
        let input = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:s\r\nRECURRENCE-ID;TZID=Europe/Zurich:20261202T090000\r\nDTSTART:20261202T100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let evs = parse(input, chrono_tz::UTC).events;
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].recurrence_id.as_deref(), Some("20261202T090000"));
    }

    #[test]
    fn counts_unreadable_blocks_but_not_dropped_overrides() {
        let input = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART:nope\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:s\r\nRRULE:FREQ=WEEKLY\r\nDTSTART:20261125T080000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:s\r\nRECURRENCE-ID:20261202T090000Z\r\nDTSTART:20261202T100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let parsed = parse(input, chrono_tz::UTC);
        assert_eq!(parsed.rejected, 1);
        assert_eq!(parsed.events.len(), 1);
    }

    #[test]
    fn roundtrip() {
        let ev = IcsEvent {
            uid: "x".into(),
            title: "Cours; test".into(),
            description: Some("ligne\nsuite".into()),
            location: None,
            start: Utc.with_ymd_and_hms(2026, 11, 25, 8, 0, 0).unwrap(),
            end: None,
            all_day: false,
            rrule: None,
            cancelled: false,
            recurrence_id: None,
        };
        let out = calendar("Test", &[ev], chrono_tz::Europe::Zurich);
        assert!(out.contains("SUMMARY:Cours\\; test"));
        assert!(out.contains("DTSTART:20261125T080000Z"));
    }
}
