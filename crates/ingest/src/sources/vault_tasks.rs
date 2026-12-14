//! Deadlines written in Obsidian notes become Helvyx tasks.
//!
//! Two shapes are read from every Markdown note of a local source:
//! - a table under a heading that contains « Échéances » (columns
//!   `Quand | Quoi | Où`), as in the vault's `Home.md`;
//! - open checkboxes with a date: `- [ ] Rendre le dossier 📅 2026-12-16`
//!   (Obsidian Tasks syntax) or `@due(2026-12-16)`.
//!
//! Each deadline is one item with a due date, so the engine turns it into a
//! source-managed task (title and date follow the note until the user edits
//! the task). Dates without a time are all-day (end of the local day). Rows
//! far in the past are skipped so an old table does not flood « À décider ».

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use sha2::{Digest, Sha256};

use super::IncomingItem;

/// Deadlines older than this are not imported.
const PAST_DAYS: i64 = 7;
const TITLE_MAX: usize = 240;

/// One deadline found in a note.
#[derive(Debug, Clone, PartialEq)]
pub struct Deadline {
    pub key: String,
    pub title: String,
    pub details: Option<String>,
    pub due: DateTime<Utc>,
    pub all_day: bool,
    /// Ticked in the note (`- [x]`): the task is done in Helvyx too.
    pub done: bool,
}

/// Deadlines of one note, as engine items (`kind = "task"`).
pub fn items(
    rel: &str,
    text: &str,
    tz: Tz,
    now: DateTime<Utc>,
    category: Option<&str>,
) -> Vec<IncomingItem> {
    extract(text, tz, now)
        .into_iter()
        .map(|d| {
            let mut item = IncomingItem::new(format!("{rel}#{}", d.key), "task", d.title);
            item.due_at = Some(d.due);
            item.all_day = d.all_day;
            item.done = d.done;
            item.body_md = Some(match d.details {
                Some(details) => format!("{details}\n\nDepuis la note « {rel} »."),
                None => format!("Depuis la note « {rel} »."),
            });
            item.category = Some(category.unwrap_or("École").to_string());
            item.labels = vec!["obsidian".into(), "échéance".into()];
            item
        })
        .collect()
}

pub fn extract(text: &str, tz: Tz, now: DateTime<Utc>) -> Vec<Deadline> {
    let oldest = now - Duration::days(PAST_DAYS);
    let mut out: Vec<Deadline> = Vec::new();
    let mut in_deadlines = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            in_deadlines = trimmed.to_lowercase().contains("chéances");
            continue;
        }
        if in_deadlines && trimmed.starts_with('|') {
            if let Some(d) = table_row(trimmed, tz) {
                out.push(d);
            }
            continue;
        }
        if let Some(d) = checkbox(trimmed, tz) {
            out.push(d);
        }
    }
    out.retain(|d| d.due >= oldest);
    // Same text twice in one note: keep the first.
    let mut seen = std::collections::HashSet::new();
    out.retain(|d| seen.insert(d.key.clone()));
    out
}

fn table_row(line: &str, tz: Tz) -> Option<Deadline> {
    let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
    if cells.len() < 2
        || cells[0]
            .chars()
            .all(|c| c == '-' || c == ':' || c.is_whitespace())
    {
        return None;
    }
    let (due, all_day) = parse_when(&plain(cells[0]), tz)?;
    let title = clean_title(&plain(cells[1]))?;
    let details = cells
        .get(2)
        .map(|c| c.trim())
        .filter(|c| !c.is_empty())
        .map(|c| format!("Où : {c}"));
    Some(Deadline {
        key: key("table", &title),
        title,
        details,
        due,
        all_day,
        done: false,
    })
}

fn checkbox(line: &str, tz: Tz) -> Option<Deadline> {
    let (rest, done) =
        if let Some(rest) = ["- [ ]", "* [ ]"].iter().find_map(|p| line.strip_prefix(p)) {
            (rest, false)
        } else {
            let rest = ["- [x]", "- [X]", "* [x]", "* [X]"]
                .iter()
                .find_map(|p| line.strip_prefix(p))?;
            (rest, true)
        };
    let rest = rest.trim();
    let (date_at, marker_len) = if let Some(i) = rest.find("📅") {
        (i, "📅".len())
    } else {
        (rest.find("@due(")?, "@due(".len())
    };
    let date_text: String = rest[date_at + marker_len..]
        .trim_start()
        .chars()
        .take(10)
        .collect();
    let date = NaiveDate::parse_from_str(&date_text, "%Y-%m-%d").ok()?;
    let title = clean_title(&plain(&rest[..date_at]))?;
    Some(Deadline {
        key: key("todo", &title),
        title,
        details: None,
        due: end_of_day(date, tz)?,
        all_day: true,
        done,
    })
}

/// `22.11.2026 22:00`, `6.12.2026`, `30.11 → 11.12.2026` (due at the end of
/// the range: an exam period is not overdue while it runs).
/// Anything else (« Fin 2026 », « à confirmer ») is not a date: skipped.
fn parse_when(raw: &str, tz: Tz) -> Option<(DateTime<Utc>, bool)> {
    let raw = raw.trim();
    let when = match raw.split_once('→').or_else(|| raw.split_once("->")) {
        Some((_, end)) => end.trim(),
        None => raw,
    };
    let mut words = when.split_whitespace();
    let date_word = words.next()?;
    let parts: Vec<&str> = date_word.trim_end_matches('.').split('.').collect();
    let day: u32 = parts.first()?.parse().ok()?;
    let month: u32 = parts.get(1)?.parse().ok()?;
    let year: i32 = parts.get(2)?.parse().ok()?;
    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    match words
        .next()
        .and_then(|t| NaiveTime::parse_from_str(t, "%H:%M").ok())
    {
        Some(time) => Some((
            tz.from_local_datetime(&date.and_time(time))
                .earliest()?
                .with_timezone(&Utc),
            false,
        )),
        None => Some((end_of_day(date, tz)?, true)),
    }
}

/// All-day deadlines are due at 23:59 local, like tasks created with a date only.
fn end_of_day(date: NaiveDate, tz: Tz) -> Option<DateTime<Utc>> {
    let t = NaiveTime::from_hms_opt(23, 59, 0)?;
    Some(
        tz.from_local_datetime(&date.and_time(t))
            .earliest()?
            .with_timezone(&Utc),
    )
}

/// Markdown to plain text: wikilinks, links, emphasis, code.
fn plain(raw: &str) -> String {
    let mut s = raw.replace("\\|", "|");
    // [[target|label]] -> label, [[target]] -> target
    while let Some(start) = s.find("[[") {
        let Some(len) = s[start..].find("]]") else {
            break;
        };
        let inner = &s[start + 2..start + len];
        let label = inner.rsplit('|').next().unwrap_or(inner).to_string();
        s.replace_range(start..start + len + 2, &label);
    }
    // [text](url) -> text
    while let Some(mid) = s.find("](") {
        let Some(open) = s[..mid].rfind('[') else {
            break;
        };
        let Some(close) = s[mid..].find(')') else {
            break;
        };
        let label = s[open + 1..mid].to_string();
        s.replace_range(open..mid + close + 1, &label);
    }
    s.replace(['*', '`'], "").trim().to_string()
}

/// Leading symbols (⚠️ 🔴 📄) and spaces dropped; empty titles rejected.
fn clean_title(raw: &str) -> Option<String> {
    let t = raw
        .trim_start_matches(|c: char| !c.is_alphanumeric() && c != '«' && c != '(')
        .trim();
    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        return None;
    }
    Some(t.chars().take(TITLE_MAX).collect())
}

/// Stable id from the text, so a changed date updates the same task.
fn key(kind: &str, title: &str) -> String {
    // SHA-256, not `DefaultHasher`: the std hasher may change between Rust
    // releases, which would re-create every imported task after a rebuild.
    let digest = Sha256::digest(title.to_lowercase().as_bytes());
    format!("{kind}-{}", hex::encode(&digest[..8]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TZ: Tz = chrono_tz::Europe::Zurich;

    fn now() -> DateTime<Utc> {
        TZ.with_ymd_and_hms(2026, 12, 2, 12, 0, 0)
            .unwrap()
            .with_timezone(&Utc)
    }

    const HOME: &str = r"# Home
## ⏰ Échéances

| Quand | Quoi | Où |
|---|---|---|
| **22.11.2026 22:00** | ⚠️ **PDS — projet Exemple (162)** — en retard | [[Échéances projet Exemple\|Détails]] |
| **29.11.2026 22:00** | 🔴 **Rendu final MPD** — `.drawio` sur Moodle | [Moodle](https://moodle.example/x) |
| **30.11 → 11.12.2026** | **Examen oral 162** (semaines 14–15) | |
| **9.12.2026** | 📄 **Brochure sécurité (231)** — PDF imprimable | [[231 related]] |
| **Fin 2026** *(date à confirmer)* | **2 tests ECG** | |

## 🎓 Modules
| **122** | Introduction au scripting | |
- [ ] Rendre le dossier 293 📅 2026-12-16
- [x] Déjà fait 📅 2026-12-03
- [ ] Sans date
";

    #[test]
    fn keys_are_stable_across_builds() {
        assert_eq!(key("todo", "Rendre le dossier"), "todo-98b3adec704742aa");
        assert_eq!(key("todo", "ÉCOLE"), key("todo", "école"));
    }

    #[test]
    fn reads_the_deadline_table_and_dated_checkboxes() {
        let found = extract(HOME, TZ, now());
        let titles: Vec<&str> = found.iter().map(|d| d.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Rendu final MPD — .drawio sur Moodle",
                "Examen oral 162 (semaines 14–15)",
                "Brochure sécurité (231) — PDF imprimable",
                "Rendre le dossier 293",
                "Déjà fait",
            ]
        );
        // A checked box is the same deadline (same key), flagged done.
        assert_eq!(
            found.iter().map(|d| d.done).collect::<Vec<_>>(),
            [false, false, false, false, true]
        );
        assert_eq!(
            found[3].key,
            extract("- [x] Rendre le dossier 293 📅 2026-12-16", TZ, now())[0].key
        );
        // 22.11 is more than 7 days old: skipped. Module table: not a deadline table.
        let mpd = &found[0];
        assert!(!mpd.all_day);
        assert_eq!(
            mpd.due.with_timezone(&TZ).format("%d.%m %H:%M").to_string(),
            "29.11 22:00"
        );
        assert_eq!(
            mpd.details.as_deref(),
            Some("Où : [Moodle](https://moodle.example/x)")
        );
        let oral = &found[1];
        assert!(oral.all_day);
        assert_eq!(
            oral.due
                .with_timezone(&TZ)
                .format("%Y-%m-%d %H:%M")
                .to_string(),
            "2026-12-11 23:59"
        );
        assert_eq!(
            found[3]
                .due
                .with_timezone(&TZ)
                .format("%Y-%m-%d")
                .to_string(),
            "2026-12-16"
        );
    }

    #[test]
    fn keys_follow_the_text_not_the_date() {
        let a = extract("## Échéances\n| 9.12.2026 | Brochure |  |", TZ, now());
        let b = extract("## Échéances\n| 10.12.2026 | Brochure |  |", TZ, now());
        assert_eq!(a[0].key, b[0].key);
        assert_ne!(a[0].due, b[0].due);
    }

    #[test]
    fn items_are_tasks_with_category_and_labels() {
        let items = items("Home.md", HOME, TZ, now(), None);
        assert_eq!(items.len(), 5);
        assert!(items[4].done && !items[3].done);
        assert!(items.iter().all(|i| i.kind == "task" && i.due_at.is_some()));
        assert!(items[0].external_id.starts_with("Home.md#table-"));
        assert_eq!(items[0].category.as_deref(), Some("École"));
        assert!(items[0].body_md.as_deref().unwrap().contains("Home.md"));
    }
}
