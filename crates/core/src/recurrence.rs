//! Recurrence for tasks (JSON rule) and events (RRULE subset).
//!
//! Everything is computed in local wall-clock time (calendar timezone) so a
//! 08:00 weekly task stays at 08:00 across DST changes.

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc, Weekday};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
}

/// What the next occurrence is counted from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecurFrom {
    /// From the previous due date (fixed schedule: "every Monday").
    #[default]
    Due,
    /// From the day it was completed ("3 days after I last did it").
    Completion,
}

/// Task recurrence, stored as JSON in `tasks.recurrence`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recurrence {
    pub freq: Freq,
    #[serde(default = "one")]
    pub interval: u32,
    /// ISO weekdays, Monday = 1 … Sunday = 7. Weekly only.
    #[serde(default)]
    pub weekdays: Vec<u8>,
    /// Last date (local) an occurrence may fall on.
    #[serde(default)]
    pub until: Option<NaiveDate>,
    /// Monthly only: the day of month to aim for (1–31). Set from the first
    /// due date so the 31st stays the 31st after a short month (no drift).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month_day: Option<u8>,
    #[serde(default)]
    pub from: RecurFrom,
}

fn one() -> u32 {
    1
}

fn weekday_from_iso(n: u8) -> Option<Weekday> {
    match n {
        1 => Some(Weekday::Mon),
        2 => Some(Weekday::Tue),
        3 => Some(Weekday::Wed),
        4 => Some(Weekday::Thu),
        5 => Some(Weekday::Fri),
        6 => Some(Weekday::Sat),
        7 => Some(Weekday::Sun),
        _ => None,
    }
}

impl Recurrence {
    /// French, user-facing validation errors.
    pub fn validate(&mut self) -> Result<(), String> {
        if !(1..=365).contains(&self.interval) {
            return Err("l'intervalle de répétition doit être entre 1 et 365".into());
        }
        if self.weekdays.iter().any(|d| weekday_from_iso(*d).is_none()) {
            return Err("jours de la semaine invalides (1 = lundi … 7 = dimanche)".into());
        }
        if !self.weekdays.is_empty() && self.freq != Freq::Weekly {
            return Err(
                "les jours de la semaine ne s'utilisent qu'avec une répétition hebdomadaire".into(),
            );
        }
        if let Some(d) = self.month_day {
            if !(1..=31).contains(&d) {
                return Err("jour du mois invalide (1 à 31)".into());
            }
            if self.freq != Freq::Monthly {
                return Err("le jour du mois ne s'utilise qu'avec une répétition mensuelle".into());
            }
        }
        self.weekdays.sort_unstable();
        self.weekdays.dedup();
        Ok(())
    }

    fn step(&self, prev: NaiveDateTime) -> NaiveDateTime {
        let n = self.interval.max(1) as i64;
        match self.freq {
            Freq::Daily => prev + Duration::days(n),
            Freq::Weekly if self.weekdays.is_empty() => prev + Duration::weeks(n),
            Freq::Weekly => {
                let days: Vec<Weekday> = self
                    .weekdays
                    .iter()
                    .filter_map(|d| weekday_from_iso(*d))
                    .collect();
                next_weekly_byday(prev, &days, n)
            }
            Freq::Monthly => {
                let anchor = self.month_day.map(u32::from).unwrap_or(prev.day());
                add_months_anchored(prev, n as u32, anchor)
            }
        }
    }

    /// Next due date after completing at `now` a task due `due` (if any).
    ///
    /// `from: due` steps from the old due date (skipping missed ones);
    /// `from: completion` steps from today, keeping the due time of day.
    pub fn next_occurrence(
        &self,
        due: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
        tz: Tz,
    ) -> Option<DateTime<Utc>> {
        match self.from {
            RecurFrom::Due => self.next_after(due.unwrap_or(now), now, tz),
            RecurFrom::Completion => {
                let today = now.with_timezone(&tz).date_naive();
                let base = match due {
                    Some(d) => {
                        to_utc(tz, today.and_time(d.with_timezone(&tz).time())).unwrap_or(now)
                    }
                    None => now,
                };
                // The anchor day belongs to fixed schedules only.
                let rule = Recurrence {
                    month_day: None,
                    ..self.clone()
                };
                let next = rule.step(base.with_timezone(&tz).naive_local());
                if self.until.is_some_and(|u| next.date() > u) {
                    return None;
                }
                to_utc(tz, next)
            }
        }
    }

    /// Next due date strictly after `now`, starting from `prev` (the due date
    /// of the occurrence that was just completed). `None` once past `until`.
    pub fn next_after(
        &self,
        prev: DateTime<Utc>,
        now: DateTime<Utc>,
        tz: Tz,
    ) -> Option<DateTime<Utc>> {
        let mut local = prev.with_timezone(&tz).naive_local();
        for _ in 0..10_000 {
            local = self.step(local);
            if self.until.is_some_and(|u| local.date() > u) {
                return None;
            }
            let utc = to_utc(tz, local)?;
            if utc > now {
                return Some(utc);
            }
        }
        None
    }
}

/// Next day after `prev` whose weekday is in `days`, in weeks that are a
/// multiple of `interval` away from `prev`'s week (weeks start on Monday).
fn next_weekly_byday(prev: NaiveDateTime, days: &[Weekday], interval: i64) -> NaiveDateTime {
    let week0 = prev.date() - Duration::days(prev.weekday().num_days_from_monday() as i64);
    for offset in 1..=(7 * interval + 7) {
        let candidate = prev + Duration::days(offset);
        let week =
            candidate.date() - Duration::days(candidate.weekday().num_days_from_monday() as i64);
        let weeks_apart = (week - week0).num_days() / 7;
        if weeks_apart % interval == 0 && days.contains(&candidate.weekday()) {
            return candidate;
        }
    }
    prev + Duration::weeks(interval)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(ny, nm, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(28)
}

fn add_months(year: i32, month: u32, n: u32) -> (i32, u32) {
    let total = year as i64 * 12 + (month as i64 - 1) + n as i64;
    ((total / 12) as i32, (total % 12) as u32 + 1)
}

/// `anchor` day `n` months later, clamped to short months (31 → 28 Feb),
/// without drifting: the anchor, not `prev.day()`, is the target.
fn add_months_anchored(prev: NaiveDateTime, n: u32, anchor: u32) -> NaiveDateTime {
    let (y, m) = add_months(prev.year(), prev.month(), n);
    let day = anchor.clamp(1, 31).min(days_in_month(y, m));
    NaiveDate::from_ymd_opt(y, m, day)
        .map(|d| d.and_time(prev.time()))
        .unwrap_or(prev + Duration::days(30 * n as i64))
}

pub fn to_utc(tz: Tz, local: NaiveDateTime) -> Option<DateTime<Utc>> {
    tz.from_local_datetime(&local)
        .earliest()
        .or_else(|| {
            tz.from_local_datetime(&(local + Duration::hours(1)))
                .earliest()
        })
        .map(|d| d.with_timezone(&Utc))
}

// ---------------------------------------------------------------------------
// RRULE subset for events: FREQ=DAILY|WEEKLY|MONTHLY;INTERVAL;BYDAY;COUNT;UNTIL
// ---------------------------------------------------------------------------

/// Log once per event (per process) that its synced RRULE is outside the
/// supported subset, so the worker does not spam the log every minute.
pub fn warn_unsupported_once(event_id: i64, error: &str) {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static SEEN: OnceLock<Mutex<HashSet<i64>>> = OnceLock::new();
    let seen = SEEN.get_or_init(|| Mutex::new(HashSet::new()));
    if seen.lock().map(|mut s| s.insert(event_id)).unwrap_or(false) {
        tracing::warn!("event #{event_id}: unsupported RRULE, not expanded, no reminder: {error}");
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RRule {
    pub freq: Freq,
    pub interval: u32,
    pub byday: Vec<Weekday>,
    pub count: Option<u32>,
    pub until: Option<DateTime<Utc>>,
}

fn parse_byday(v: &str) -> Option<Vec<Weekday>> {
    v.split(',')
        .map(|d| match d.trim() {
            "MO" => Some(Weekday::Mon),
            "TU" => Some(Weekday::Tue),
            "WE" => Some(Weekday::Wed),
            "TH" => Some(Weekday::Thu),
            "FR" => Some(Weekday::Fri),
            "SA" => Some(Weekday::Sat),
            "SU" => Some(Weekday::Sun),
            _ => None,
        })
        .collect()
}

fn byday_code(d: Weekday) -> &'static str {
    match d {
        Weekday::Mon => "MO",
        Weekday::Tue => "TU",
        Weekday::Wed => "WE",
        Weekday::Thu => "TH",
        Weekday::Fri => "FR",
        Weekday::Sat => "SA",
        Weekday::Sun => "SU",
    }
}

fn parse_until(v: &str, tz: Tz) -> Option<DateTime<Utc>> {
    let v = v.trim();
    if let Ok(d) = NaiveDateTime::parse_from_str(v.trim_end_matches('Z'), "%Y%m%dT%H%M%S") {
        return if v.ends_with('Z') {
            Some(Utc.from_utc_datetime(&d))
        } else {
            to_utc(tz, d)
        };
    }
    // Date only: inclusive, the whole local day.
    NaiveDate::parse_from_str(v, "%Y%m%d")
        .ok()
        .and_then(|d| d.and_hms_opt(23, 59, 59))
        .and_then(|d| to_utc(tz, d))
}

impl RRule {
    /// Parse the supported subset. Any other part (BYMONTHDAY, BYSETPOS,
    /// YEARLY…) is an error: synced events are then shown unexpanded.
    pub fn parse(raw: &str, tz: Tz) -> Result<Self, String> {
        let raw = raw.trim().trim_start_matches("RRULE:");
        let mut freq = None;
        let mut rule = RRule {
            freq: Freq::Daily,
            interval: 1,
            byday: Vec::new(),
            count: None,
            until: None,
        };
        for part in raw.split(';').filter(|p| !p.trim().is_empty()) {
            let (k, v) = part.split_once('=').ok_or("règle de répétition invalide")?;
            match k.trim().to_ascii_uppercase().as_str() {
                "FREQ" => {
                    freq = Some(match v.trim().to_ascii_uppercase().as_str() {
                        "DAILY" => Freq::Daily,
                        "WEEKLY" => Freq::Weekly,
                        "MONTHLY" => Freq::Monthly,
                        _ => {
                            return Err(
                                "répétition : FREQ doit être DAILY, WEEKLY ou MONTHLY".into()
                            );
                        }
                    })
                }
                "INTERVAL" => {
                    rule.interval = v
                        .trim()
                        .parse()
                        .ok()
                        .filter(|n| (1..=365).contains(n))
                        .ok_or("répétition : INTERVAL entre 1 et 365")?
                }
                "BYDAY" => {
                    rule.byday = parse_byday(&v.to_ascii_uppercase())
                        .ok_or("répétition : BYDAY invalide (MO,TU,…)")?
                }
                "COUNT" => {
                    rule.count = Some(
                        v.trim()
                            .parse()
                            .ok()
                            .filter(|n| (1..=1000).contains(n))
                            .ok_or("répétition : COUNT entre 1 et 1000")?,
                    )
                }
                "UNTIL" => {
                    rule.until =
                        Some(parse_until(v, tz).ok_or("répétition : UNTIL invalide (AAAAMMJJ)")?)
                }
                "WKST" => {}
                other => return Err(format!("répétition : « {other} » n'est pas pris en charge")),
            }
        }
        rule.freq = freq.ok_or("répétition : FREQ manquant")?;
        if !rule.byday.is_empty() && rule.freq != Freq::Weekly {
            return Err("répétition : BYDAY seulement avec FREQ=WEEKLY".into());
        }
        if rule.count.is_some() && rule.until.is_some() {
            return Err("répétition : COUNT et UNTIL ne peuvent pas être combinés".into());
        }
        Ok(rule)
    }

    /// Canonical text form stored in `events.rrule`.
    pub fn to_rrule_string(&self) -> String {
        let mut parts = vec![format!(
            "FREQ={}",
            match self.freq {
                Freq::Daily => "DAILY",
                Freq::Weekly => "WEEKLY",
                Freq::Monthly => "MONTHLY",
            }
        )];
        if self.interval != 1 {
            parts.push(format!("INTERVAL={}", self.interval));
        }
        if !self.byday.is_empty() {
            parts.push(format!(
                "BYDAY={}",
                self.byday
                    .iter()
                    .map(|d| byday_code(*d))
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        if let Some(c) = self.count {
            parts.push(format!("COUNT={c}"));
        }
        if let Some(u) = self.until {
            parts.push(format!("UNTIL={}", u.format("%Y%m%dT%H%M%SZ")));
        }
        parts.join(";")
    }

    /// Occurrence starts (UTC) of a series starting at `start`, that overlap
    /// `[from, to)` given the event `duration`. At most `max` results.
    pub fn occurrences(
        &self,
        start: DateTime<Utc>,
        duration: Duration,
        tz: Tz,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        max: usize,
    ) -> Vec<DateTime<Utc>> {
        let mut out = Vec::new();
        let first = start.with_timezone(&tz).naive_local();
        let mut emitted = 0u32;
        let mut push = |local: NaiveDateTime, out: &mut Vec<DateTime<Utc>>| -> bool {
            let Some(utc) = to_utc(tz, local) else {
                return true;
            };
            if self.until.is_some_and(|u| utc > u) || utc >= to {
                return false;
            }
            emitted += 1;
            if self.count.is_some_and(|c| emitted > c) {
                return false;
            }
            if utc + duration > from {
                out.push(utc);
            }
            out.len() < max
        };

        match self.freq {
            Freq::Weekly if !self.byday.is_empty() => {
                // The first instance is DTSTART itself, then every BYDAY day.
                if !push(first, &mut out) {
                    return out;
                }
                let mut cursor = first;
                for _ in 0..20_000 {
                    cursor = next_weekly_byday(cursor, &self.byday, self.interval as i64);
                    if !push(cursor, &mut out) {
                        break;
                    }
                }
            }
            Freq::Monthly => {
                // RFC 5545: months without that day are skipped, not clamped.
                let day = first.day();
                for k in 0..5_000u32 {
                    let (y, m) = add_months(first.year(), first.month(), k * self.interval);
                    let Some(date) = NaiveDate::from_ymd_opt(y, m, day) else {
                        continue;
                    };
                    if !push(date.and_time(first.time()), &mut out) {
                        break;
                    }
                }
            }
            _ => {
                let step = match self.freq {
                    Freq::Daily => Duration::days(self.interval as i64),
                    _ => Duration::weeks(self.interval as i64),
                };
                // Skip ahead cheaply for long-running daily/weekly series
                // (only when COUNT does not need every instance counted).
                let mut cursor = first;
                if self.count.is_none() {
                    let lead = (from - duration - Duration::days(1))
                        .with_timezone(&tz)
                        .naive_local();
                    if lead > cursor {
                        let steps = (lead - cursor).num_seconds() / step.num_seconds().max(1);
                        cursor += step * steps as i32;
                    }
                }
                for _ in 0..20_000 {
                    if !push(cursor, &mut out) {
                        break;
                    }
                    cursor += step;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TZ: Tz = chrono_tz::Europe::Zurich;

    fn local(s: &str) -> DateTime<Utc> {
        to_utc(
            TZ,
            NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap(),
        )
        .unwrap()
    }

    fn fmt(d: DateTime<Utc>) -> String {
        d.with_timezone(&TZ).format("%Y-%m-%d %H:%M %a").to_string()
    }

    fn rule(json: &str) -> Recurrence {
        let mut r: Recurrence = serde_json::from_str(json).unwrap();
        r.validate().unwrap();
        r
    }

    #[test]
    fn daily_task_skips_missed_days_and_keeps_local_time_across_dst() {
        let r = rule(r#"{"freq":"daily"}"#);
        // Due Sat 24.10 08:00 (summer time), completed on Tue 27.10 (winter).
        let next = r
            .next_after(local("2026-10-24 08:00"), local("2026-10-27 09:00"), TZ)
            .unwrap();
        assert_eq!(fmt(next), "2026-10-28 08:00 Wed");
    }

    #[test]
    fn weekly_with_weekdays_and_interval() {
        let r = rule(r#"{"freq":"weekly","weekdays":[1,4]}"#);
        let now = local("2026-11-30 07:00"); // Mon
        let a = r.next_after(local("2026-11-30 06:00"), now, TZ).unwrap();
        assert_eq!(fmt(a), "2026-12-03 06:00 Thu");
        let b = r.next_after(a, a, TZ).unwrap();
        assert_eq!(fmt(b), "2026-12-07 06:00 Mon");

        let every2 = rule(r#"{"freq":"weekly","interval":2,"weekdays":[3]}"#);
        let c = every2
            .next_after(local("2026-12-02 10:00"), local("2026-12-02 11:00"), TZ)
            .unwrap();
        assert_eq!(fmt(c), "2026-12-16 10:00 Wed");
    }

    #[test]
    fn monthly_clamps_short_months_and_until_stops() {
        let r = rule(r#"{"freq":"monthly"}"#);
        let n = r
            .next_after(local("2027-01-31 09:00"), local("2027-01-31 10:00"), TZ)
            .unwrap();
        assert_eq!(fmt(n), "2027-02-28 09:00 Sun");
        let ending = rule(r#"{"freq":"daily","until":"2026-12-01"}"#);
        assert!(
            ending
                .next_after(local("2026-12-01 09:00"), local("2026-12-01 10:00"), TZ)
                .is_none()
        );
    }

    #[test]
    fn monthly_anchor_does_not_drift_after_a_short_month() {
        let r = rule(r#"{"freq":"monthly","month_day":31}"#);
        let feb = r
            .next_after(local("2027-01-31 09:00"), local("2027-01-31 10:00"), TZ)
            .unwrap();
        assert_eq!(fmt(feb), "2027-02-28 09:00 Sun");
        let mar = r.next_after(feb, feb, TZ).unwrap();
        assert_eq!(fmt(mar), "2027-03-31 09:00 Wed");
        let apr = r.next_after(mar, mar, TZ).unwrap();
        assert_eq!(fmt(apr), "2027-04-30 09:00 Fri");
        let mut bad: Recurrence =
            serde_json::from_str(r#"{"freq":"daily","month_day":3}"#).unwrap();
        assert!(bad.validate().is_err());
    }

    #[test]
    fn next_occurrence_table_month_ends_leap_years_and_weekdays() {
        // (rule, due, completed, expected next due) — all local time.
        let cases = [
            // Leap year: the 29th exists in Feb 2028 (Tue), then the anchor is back to 29.
            (
                r#"{"freq":"monthly","month_day":29}"#,
                "2028-01-29 09:00",
                "2028-01-29 10:00",
                "2028-02-29 09:00 Tue",
            ),
            (
                r#"{"freq":"monthly","month_day":29}"#,
                "2028-02-29 09:00",
                "2028-02-29 10:00",
                "2028-03-29 09:00 Wed",
            ),
            // Non-leap year: the 30th falls back to 28 Feb 2027 (Sun).
            (
                r#"{"freq":"monthly","month_day":30}"#,
                "2027-01-30 09:00",
                "2027-01-30 10:00",
                "2027-02-28 09:00 Sun",
            ),
            // Weekday rules: "du lundi au vendredi" from a Friday goes to Monday.
            (
                r#"{"freq":"weekly","weekdays":[1,2,3,4,5]}"#,
                "2026-12-04 08:00",
                "2026-12-04 09:00",
                "2026-12-07 08:00 Mon",
            ),
            // "toutes les 2 semaines le lundi": two weeks on from a Monday.
            (
                r#"{"freq":"weekly","interval":2,"weekdays":[1]}"#,
                "2026-12-07 08:00",
                "2026-12-07 09:00",
                "2026-12-21 08:00 Mon",
            ),
            // Sunday is ISO 7.
            (
                r#"{"freq":"weekly","weekdays":[7]}"#,
                "2026-12-12 08:00",
                "2026-12-12 09:00",
                "2026-12-13 08:00 Sun",
            ),
        ];
        for (json, due, now, expected) in cases {
            let r = rule(json);
            let next = r
                .next_after(local(due), local(now), TZ)
                .unwrap_or_else(|| panic!("no next occurrence for {json} from {due}"));
            assert_eq!(fmt(next), expected, "{json} from {due}");
        }
    }

    #[test]
    fn from_completion_counts_from_today_and_keeps_the_time() {
        let r = rule(r#"{"freq":"daily","interval":3,"from":"completion"}"#);
        // Due Mon 08:00, done late on Thu 19:00 -> Sun 08:00 (3 days after Thu).
        let next = r
            .next_occurrence(
                Some(local("2026-11-30 08:00")),
                local("2026-12-03 19:00"),
                TZ,
            )
            .unwrap();
        assert_eq!(fmt(next), "2026-12-06 08:00 Sun");
        // Counted from the due date instead: Mon + 3 = Thu 08:00, still ahead.
        let due_based = rule(r#"{"freq":"daily","interval":3}"#);
        let n2 = due_based
            .next_occurrence(
                Some(local("2026-11-30 08:00")),
                local("2026-12-03 07:00"),
                TZ,
            )
            .unwrap();
        assert_eq!(fmt(n2), "2026-12-03 08:00 Thu");
        let c2 = r
            .next_occurrence(
                Some(local("2026-11-30 08:00")),
                local("2026-12-03 07:00"),
                TZ,
            )
            .unwrap();
        assert_eq!(fmt(c2), "2026-12-06 08:00 Sun");
        // No due date: from now.
        let n3 = r
            .next_occurrence(None, local("2026-12-03 19:00"), TZ)
            .unwrap();
        assert_eq!(fmt(n3), "2026-12-06 19:00 Sun");
    }

    #[test]
    fn invalid_task_rules_are_refused() {
        for bad in [
            r#"{"freq":"daily","interval":0}"#,
            r#"{"freq":"daily","weekdays":[1]}"#,
            r#"{"freq":"weekly","weekdays":[8]}"#,
        ] {
            let mut r: Recurrence = serde_json::from_str(bad).unwrap();
            assert!(r.validate().is_err(), "{bad}");
        }
        assert!(serde_json::from_str::<Recurrence>(r#"{"freq":"yearly"}"#).is_err());
        assert!(serde_json::from_str::<Recurrence>(r#"{"freq":"daily","x":1}"#).is_err());
    }

    #[test]
    fn rrule_parse_round_trip_and_rejects_unsupported() {
        let r = RRule::parse("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE;COUNT=6", TZ).unwrap();
        assert_eq!(
            r.to_rrule_string(),
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE;COUNT=6"
        );
        assert!(RRule::parse("RRULE:FREQ=DAILY;WKST=MO", TZ).is_ok());
        for bad in [
            "FREQ=YEARLY",
            "FREQ=MONTHLY;BYMONTHDAY=1",
            "INTERVAL=2",
            "FREQ=DAILY;BYDAY=MO",
            "FREQ=DAILY;COUNT=2;UNTIL=20270101",
        ] {
            assert!(RRule::parse(bad, TZ).is_err(), "{bad}");
        }
    }

    #[test]
    fn weekly_byday_occurrences_in_range_with_count() {
        let r = RRule::parse("FREQ=WEEKLY;BYDAY=MO,WE;COUNT=5", TZ).unwrap();
        let start = local("2026-11-30 08:15"); // Monday
        let occ = r.occurrences(
            start,
            Duration::minutes(45),
            TZ,
            local("2026-11-01 00:00"),
            local("2027-01-01 00:00"),
            100,
        );
        let got: Vec<String> = occ.into_iter().map(fmt).collect();
        assert_eq!(
            got,
            [
                "2026-11-30 08:15 Mon",
                "2026-12-02 08:15 Wed",
                "2026-12-07 08:15 Mon",
                "2026-12-09 08:15 Wed",
                "2026-12-14 08:15 Mon"
            ]
        );
    }

    #[test]
    fn daily_occurrences_window_and_until() {
        let r = RRule::parse("FREQ=DAILY;UNTIL=20261205", TZ).unwrap();
        let start = local("2026-11-01 18:00");
        let occ = r.occurrences(
            start,
            Duration::hours(1),
            TZ,
            local("2026-12-03 00:00"),
            local("2026-12-31 00:00"),
            100,
        );
        let got: Vec<String> = occ.into_iter().map(fmt).collect();
        assert_eq!(
            got,
            [
                "2026-12-03 18:00 Thu",
                "2026-12-04 18:00 Fri",
                "2026-12-05 18:00 Sat"
            ]
        );
    }

    #[test]
    fn monthly_occurrences_skip_months_without_the_day() {
        let r = RRule::parse("FREQ=MONTHLY", TZ).unwrap();
        let occ = r.occurrences(
            local("2027-01-31 10:00"),
            Duration::hours(1),
            TZ,
            local("2027-01-01 00:00"),
            local("2027-06-01 00:00"),
            10,
        );
        let got: Vec<String> = occ.into_iter().map(fmt).collect();
        assert_eq!(
            got,
            [
                "2027-01-31 10:00 Sun",
                "2027-03-31 10:00 Wed",
                "2027-05-31 10:00 Mon"
            ]
        );
    }

    #[test]
    fn ongoing_occurrence_overlapping_range_start_is_included() {
        let r = RRule::parse("FREQ=DAILY", TZ).unwrap();
        let occ = r.occurrences(
            local("2026-12-01 23:00"),
            Duration::hours(2),
            TZ,
            local("2026-12-02 00:30"),
            local("2026-12-02 23:30"),
            10,
        );
        let got: Vec<String> = occ.into_iter().map(fmt).collect();
        assert_eq!(got, ["2026-12-01 23:00 Tue", "2026-12-02 23:00 Wed"]);
    }
}

/// Deleted occurrences of a series, as stored in `events.exdates`: RFC3339
/// instants, plus `YYYY-MM-DD` for an EXDATE given as a date.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Excluded {
    pub instants: Vec<DateTime<Utc>>,
    pub days: Vec<NaiveDate>,
}

pub fn parse_exdates(json: Option<&str>) -> Excluded {
    let mut out = Excluded::default();
    let Some(list) = json.and_then(|j| serde_json::from_str::<Vec<String>>(j).ok()) else {
        return out;
    };
    for s in list {
        if let Ok(at) = DateTime::parse_from_rfc3339(&s) {
            out.instants.push(at.with_timezone(&Utc));
        } else if let Ok(day) = NaiveDate::parse_from_str(&s, "%Y-%m-%d") {
            out.days.push(day);
        }
    }
    out
}

/// Is the occurrence starting at `occ` deleted? A date-only EXDATE deletes
/// every occurrence of its local day; an all-day series compares days only.
pub fn is_excluded(occ: DateTime<Utc>, all_day: bool, ex: &Excluded, tz: Tz) -> bool {
    let day = occ.with_timezone(&tz).date_naive();
    if all_day {
        ex.days.contains(&day)
            || ex
                .instants
                .iter()
                .any(|x| x.with_timezone(&tz).date_naive() == day)
    } else {
        ex.instants.contains(&occ) || ex.days.contains(&day)
    }
}

#[cfg(test)]
mod exdate_tests {
    use super::*;

    #[test]
    fn date_only_exdate_excludes_the_whole_local_day_of_a_timed_series() {
        let tz = chrono_tz::Europe::Zurich;
        let ex = parse_exdates(Some(r#"["2026-12-07","2026-12-14T07:00:00Z"]"#));
        let at = |h: u32, d: u32| Utc.with_ymd_and_hms(2026, 12, d, h, 0, 0).unwrap();
        assert!(is_excluded(at(7, 7), false, &ex, tz), "the whole day goes");
        assert!(is_excluded(at(16, 7), false, &ex, tz));
        assert!(!is_excluded(at(7, 8), false, &ex, tz));
        assert!(
            is_excluded(at(7, 14), false, &ex, tz),
            "instant match still works"
        );
        assert!(!is_excluded(at(8, 14), false, &ex, tz));
    }
}
