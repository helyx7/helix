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
        })
    }
}

pub fn parse(input: &str, default_tz: Tz) -> Vec<IcsEvent> {
    let unfolded = input
        .replace("\r\n ", "")
        .replace("\r\n\t", "")
        .replace('\n', "\n")
        .replace("\n ", "")
        .replace("\n\t", "");

    let mut out = Vec::new();
    let mut cur: Option<Raw> = None;
    for line in unfolded.lines() {
        let line = line.trim_end_matches('\r');
        if line.eq_ignore_ascii_case("BEGIN:VEVENT") {
            cur = Some(Raw::default());
        } else if line.eq_ignore_ascii_case("END:VEVENT") {
            if let Some(raw) = cur.take() {
                if let Some(ev) = raw.into_event(default_tz) {
                    out.push(ev);
                }
            }
        } else if let Some(raw) = cur.as_mut() {
            if let Some((k, v)) = line.split_once(':') {
                raw.set(k, v);
            }
        }
    }
    out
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

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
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

pub fn calendar(name: &str, events: &[IcsEvent]) -> String {
    let mut s = String::new();
    s.push_str("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//helix//hub//FR\r\nCALSCALE:GREGORIAN\r\nMETHOD:PUBLISH\r\n");
    s.push_str(&fold(&format!("X-WR-CALNAME:{}", escape(name))));
    for e in events {
        s.push_str("BEGIN:VEVENT\r\n");
        s.push_str(&fold(&format!("UID:{}", e.uid)));
        s.push_str(&fold(&format!(
            "DTSTAMP:{}",
            Utc::now().format("%Y%m%dT%H%M%SZ")
        )));
        if e.all_day {
            s.push_str(&fold(&format!("DTSTART;VALUE=DATE:{}", e.start.format("%Y%m%d"))));
            let end = e.end.unwrap_or(e.start);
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
            s.push_str(&fold(&format!("RRULE:{}", r)));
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
    fn parses_tzid_and_all_day() {
        let input = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Test\r\nDTSTART;TZID=Europe/Zurich:20261125T080000\r\nDTEND;TZID=Europe/Zurich:20261125T090000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b\r\nSUMMARY:Jour\r\nDTSTART;VALUE=DATE:20261126\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let evs = parse(input, chrono_tz::Europe::Zurich);
        assert_eq!(evs.len(), 2);
        assert!(!evs[0].all_day);
        assert_eq!(evs[0].start.format("%H:%M").to_string(), "07:00");
        assert!(evs[1].all_day);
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
        };
        let out = calendar("Test", &[ev]);
        assert!(out.contains("SUMMARY:Cours\\; test"));
        assert!(out.contains("DTSTART:20261125T080000Z"));
    }
}
