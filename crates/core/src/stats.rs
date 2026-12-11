//! Statistiques: read-only aggregates for the Statistiques view.
//!
//! Every number is computed from existing tables at request time. Nothing is
//! stored or cached. Weeks start on Monday, and days follow the calendar
//! timezone from the configuration.

use std::collections::{BTreeMap, HashMap};

use anyhow::{Result, anyhow};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc};
use chrono_tz::Tz;
use serde::Serialize;
use sqlx::SqlitePool;

use crate::recurrence::{RRule, is_excluded, parse_exdates, to_utc};

/// Weeks of completed tasks shown, the current week included.
pub const DONE_WEEKS: i64 = 8;
/// Course weeks shown before the current week.
pub const COURSE_WEEKS_BACK: i64 = 4;
/// Course weeks shown after the current week.
pub const COURSE_WEEKS_FORWARD: i64 = 4;
/// Days of import history, the current day included.
pub const IMPORT_DAYS: i64 = 14;
/// Window of the average delay of done tasks.
pub const DELAY_DAYS: i64 = 90;
/// Window of the recent sync errors.
pub const ERROR_DAYS: i64 = 14;
/// Categories listed in the task breakdown.
pub const CATEGORY_LIMIT: usize = 10;
/// Sync errors listed.
pub const ERROR_LIMIT: i64 = 10;
/// Window of the "added in the last 30 days" counters.
pub const LIBRARY_DAYS: i64 = 30;

/// title, start, end, rrule, category, exdates.
type CourseRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

const NO_CATEGORY: &str = "Sans catégorie";
const NO_MODULE: &str = "Sans module";
const NO_SOURCE: &str = "Sans source";
const MAX_OCCURRENCES: usize = 400;
const ERROR_MAX_CHARS: usize = 300;

#[derive(Debug, Serialize)]
pub struct Stats {
    pub generated_at: String,
    pub timezone: String,
    pub tasks: TaskStats,
    pub courses: CourseStats,
    pub imports: ImportStats,
    pub library: LibraryStats,
}

#[derive(Debug, Serialize)]
pub struct TaskStats {
    /// Oldest week first, `DONE_WEEKS` entries (zero weeks included).
    pub done_per_week: Vec<WeekCount>,
    /// Open and late tasks, overdue ones included.
    pub open: i64,
    /// Open tasks whose due date has passed and that are not snoozed.
    pub overdue: i64,
    /// Mean of `done_at - due_at` in days over the last `DELAY_DAYS`.
    /// Positive: finished after the due date. Negative: finished early.
    pub avg_done_delay_days: Option<f64>,
    /// Done tasks with a due date, used for the average.
    pub done_delay_sample: i64,
    pub by_category: Vec<CategoryCount>,
}

#[derive(Debug, Serialize)]
pub struct WeekCount {
    /// Monday of the week, `YYYY-MM-DD` in the calendar timezone.
    pub week_start: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct CategoryCount {
    pub category: String,
    pub open: i64,
    pub done: i64,
}

#[derive(Debug, Serialize)]
pub struct CourseStats {
    /// Oldest week first: `COURSE_WEEKS_BACK` + 1 + `COURSE_WEEKS_FORWARD` entries.
    pub weeks: Vec<WeekHours>,
    /// Busiest module first. `weeks` is aligned with `CourseStats::weeks`.
    pub modules: Vec<ModuleHours>,
}

#[derive(Debug, Serialize)]
pub struct WeekHours {
    pub week_start: String,
    pub hours: f64,
}

#[derive(Debug, Serialize)]
pub struct ModuleHours {
    pub module: String,
    pub hours: f64,
    pub weeks: Vec<f64>,
}

#[derive(Debug, Serialize)]
pub struct ImportStats {
    /// Oldest day first, `IMPORT_DAYS` entries (zero days included).
    pub days: Vec<DayCount>,
    /// Items created in the window, busiest source first.
    pub by_source: Vec<SourceCount>,
    /// Failed syncs in the last `ERROR_DAYS`, newest first.
    pub errors: Vec<SyncError>,
}

#[derive(Debug, Serialize)]
pub struct DayCount {
    pub day: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct SourceCount {
    pub source: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct SyncError {
    pub source: String,
    pub started_at: String,
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct LibraryStats {
    pub documents: i64,
    pub documents_added: i64,
    pub notes: i64,
    pub notes_added: i64,
    pub added_days: i64,
}

/// Compute every aggregate. `module_of` maps an event title to its school
/// module label, when the server knows one; events without one fall back to
/// their category.
pub async fn compute(
    pool: &SqlitePool,
    tz: Tz,
    now: DateTime<Utc>,
    module_of: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Result<Stats> {
    let today = now.with_timezone(&tz).date_naive();
    let this_monday = monday_of(today);
    Ok(Stats {
        generated_at: now.to_rfc3339(),
        timezone: tz.name().to_string(),
        tasks: tasks(pool, tz, now, this_monday).await?,
        courses: courses(pool, tz, this_monday, module_of).await?,
        imports: imports(pool, tz, now, today).await?,
        library: library(pool, tz, today).await?,
    })
}

async fn tasks(
    pool: &SqlitePool,
    tz: Tz,
    now: DateTime<Utc>,
    this_monday: NaiveDate,
) -> Result<TaskStats> {
    let first_week = this_monday - Duration::weeks(DONE_WEEKS - 1);
    let since = midnight_utc(tz, first_week)?;

    let done_at: Vec<(String,)> = sqlx::query_as(
        "SELECT done_at FROM tasks
         WHERE status = 'done' AND done_at IS NOT NULL AND julianday(done_at) >= julianday(?)
           AND trashed_at IS NULL AND purged = 0",
    )
    .bind(since.to_rfc3339())
    .fetch_all(pool)
    .await?;
    let mut per_week = vec![0i64; DONE_WEEKS as usize];
    for (raw,) in done_at {
        let Some(at) = parse_utc(&raw) else { continue };
        let index = (monday_of(local_date(at, tz)) - first_week).num_days() / 7;
        if let Ok(index) = usize::try_from(index)
            && let Some(slot) = per_week.get_mut(index)
        {
            *slot += 1;
        }
    }
    let done_per_week = per_week
        .into_iter()
        .enumerate()
        .map(|(i, count)| WeekCount {
            week_start: (first_week + Duration::weeks(i as i64)).to_string(),
            count,
        })
        .collect();

    let (open, overdue): (i64, i64) = sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM tasks WHERE status IN ('open', 'late')
             AND trashed_at IS NULL AND purged = 0) AS open,
           (SELECT count(*) FROM tasks WHERE status IN ('open', 'late')
             AND trashed_at IS NULL AND purged = 0
             AND due_at IS NOT NULL AND julianday(due_at) < julianday(?)
             AND (remind_at IS NULL OR julianday(remind_at) <= julianday(?))) AS overdue",
    )
    .bind(now.to_rfc3339())
    .bind(now.to_rfc3339())
    .fetch_one(pool)
    .await?;

    let delay_since = now - Duration::days(DELAY_DAYS);
    let (avg, sample): (Option<f64>, i64) = sqlx::query_as(
        "SELECT avg(julianday(done_at) - julianday(due_at)), count(*) FROM tasks
         WHERE status = 'done' AND due_at IS NOT NULL AND done_at IS NOT NULL
           AND julianday(done_at) >= julianday(?)
           AND trashed_at IS NULL AND purged = 0",
    )
    .bind(delay_since.to_rfc3339())
    .fetch_one(pool)
    .await?;

    let rows: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT coalesce(NULLIF(trim(category), ''), ?) AS category,
                coalesce(sum(status IN ('open', 'late')), 0) AS open,
                coalesce(sum(status = 'done'), 0) AS done
         FROM tasks
         WHERE status IN ('open', 'late', 'done') AND trashed_at IS NULL AND purged = 0
         GROUP BY 1",
    )
    .bind(NO_CATEGORY)
    .fetch_all(pool)
    .await?;
    let mut by_category: Vec<CategoryCount> = rows
        .into_iter()
        .map(|(category, open, done)| CategoryCount {
            category,
            open,
            done,
        })
        .collect();
    by_category.sort_by(|a, b| {
        (b.open + b.done)
            .cmp(&(a.open + a.done))
            .then(a.category.cmp(&b.category))
    });
    by_category.truncate(CATEGORY_LIMIT);

    Ok(TaskStats {
        done_per_week,
        open,
        overdue,
        avg_done_delay_days: avg.map(round1),
        done_delay_sample: sample,
        by_category,
    })
}

async fn courses(
    pool: &SqlitePool,
    tz: Tz,
    this_monday: NaiveDate,
    module_of: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Result<CourseStats> {
    let weeks_total = COURSE_WEEKS_BACK + 1 + COURSE_WEEKS_FORWARD;
    let first_week = this_monday - Duration::weeks(COURSE_WEEKS_BACK);
    let from = midnight_utc(tz, first_week)?;
    let to = midnight_utc(tz, first_week + Duration::weeks(weeks_total))?;
    let total = weeks_total as usize;

    // Recurring series can start long before the window: they are expanded below.
    let rows: Vec<CourseRow> = sqlx::query_as(
        "SELECT title, start_at, end_at, rrule, category, exdates FROM events
             WHERE hidden = 0 AND archived = 0 AND trashed_at IS NULL AND purged = 0 AND all_day = 0
               AND julianday(start_at) < julianday(?)
               AND (rrule IS NOT NULL OR julianday(start_at) >= julianday(?))",
    )
    .bind(to.to_rfc3339())
    .bind(from.to_rfc3339())
    .fetch_all(pool)
    .await?;

    let mut weeks = vec![0f64; total];
    let mut modules: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for (title, start_raw, end_raw, rrule, category, exdates) in rows {
        let Some(start) = parse_utc(&start_raw) else {
            continue;
        };
        let duration = end_raw
            .as_deref()
            .and_then(parse_utc)
            .map(|end| end - start)
            .filter(|d| *d > Duration::zero())
            .unwrap_or_else(Duration::zero);
        let module = module_of(&title)
            .or_else(|| category.filter(|c| !c.trim().is_empty()))
            .unwrap_or_else(|| NO_MODULE.to_string());
        let starts = match rrule.as_deref().map(|r| RRule::parse(r, tz)) {
            Some(Ok(rule)) => rule.occurrences(start, duration, tz, from, to, MAX_OCCURRENCES),
            // An unsupported or absent rule: count the first instance only.
            _ => vec![start],
        };
        let excluded = parse_exdates(exdates.as_deref());
        let hours = duration.num_seconds() as f64 / 3600.0;
        for occurrence in starts {
            if occurrence < from
                || occurrence >= to
                || is_excluded(occurrence, false, &excluded, tz)
            {
                continue;
            }
            let index = (monday_of(local_date(occurrence, tz)) - first_week).num_days() / 7;
            let Ok(index) = usize::try_from(index) else {
                continue;
            };
            if index >= total {
                continue;
            }
            weeks[index] += hours;
            modules
                .entry(module.clone())
                .or_insert_with(|| vec![0.0; total])[index] += hours;
        }
    }

    let week_hours = weeks
        .iter()
        .enumerate()
        .map(|(i, hours)| WeekHours {
            week_start: (first_week + Duration::weeks(i as i64)).to_string(),
            hours: round2(*hours),
        })
        .collect();

    let mut module_list: Vec<ModuleHours> = modules
        .into_iter()
        .map(|(module, weeks)| ModuleHours {
            module,
            hours: round2(weeks.iter().sum()),
            weeks: weeks.into_iter().map(round2).collect(),
        })
        .filter(|m| m.hours > 0.0)
        .collect();
    module_list.sort_by(|a, b| b.hours.total_cmp(&a.hours).then(a.module.cmp(&b.module)));

    Ok(CourseStats {
        weeks: week_hours,
        modules: module_list,
    })
}

async fn imports(
    pool: &SqlitePool,
    tz: Tz,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<ImportStats> {
    let first_day = today - Duration::days(IMPORT_DAYS - 1);
    let since = midnight_utc(tz, first_day)?;

    let created: Vec<(String, Option<i64>)> = sqlx::query_as(
        "SELECT created_at, source_id FROM items WHERE julianday(created_at) >= julianday(?)",
    )
    .bind(since.to_rfc3339())
    .fetch_all(pool)
    .await?;
    let names: HashMap<i64, String> =
        sqlx::query_as::<_, (i64, String)>("SELECT id, name FROM sources")
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect();

    let mut per_day = vec![0i64; IMPORT_DAYS as usize];
    let mut per_source: HashMap<String, i64> = HashMap::new();
    for (raw, source_id) in created {
        let Some(at) = parse_utc(&raw) else { continue };
        let index = (local_date(at, tz) - first_day).num_days();
        let Ok(index) = usize::try_from(index) else {
            continue;
        };
        let Some(slot) = per_day.get_mut(index) else {
            continue;
        };
        *slot += 1;
        let source = source_id
            .and_then(|id| names.get(&id).cloned())
            .unwrap_or_else(|| NO_SOURCE.to_string());
        *per_source.entry(source).or_insert(0) += 1;
    }
    let days = per_day
        .into_iter()
        .enumerate()
        .map(|(i, count)| DayCount {
            day: (first_day + Duration::days(i as i64)).to_string(),
            count,
        })
        .collect();
    let mut by_source: Vec<SourceCount> = per_source
        .into_iter()
        .map(|(source, count)| SourceCount { source, count })
        .collect();
    by_source.sort_by(|a, b| b.count.cmp(&a.count).then(a.source.cmp(&b.source)));

    let error_since = now - Duration::days(ERROR_DAYS);
    let errors: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT s.name, r.started_at, r.error FROM sync_runs r
         JOIN sources s ON s.id = r.source_id
         WHERE r.status = 'error' AND julianday(r.started_at) >= julianday(?)
         ORDER BY r.started_at DESC LIMIT ?",
    )
    .bind(error_since.to_rfc3339())
    .bind(ERROR_LIMIT)
    .fetch_all(pool)
    .await?;
    let errors = errors
        .into_iter()
        .map(|(source, started_at, error)| SyncError {
            source,
            started_at,
            error: error
                .unwrap_or_default()
                .chars()
                .take(ERROR_MAX_CHARS)
                .collect(),
        })
        .collect();

    Ok(ImportStats {
        days,
        by_source,
        errors,
    })
}

async fn library(pool: &SqlitePool, tz: Tz, today: NaiveDate) -> Result<LibraryStats> {
    let since = midnight_utc(tz, today - Duration::days(LIBRARY_DAYS - 1))?;
    let (documents, documents_added, notes, notes_added): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM documents),
           (SELECT count(*) FROM documents WHERE julianday(created_at) >= julianday(?)),
           (SELECT count(*) FROM notes),
           (SELECT count(*) FROM notes WHERE julianday(created_at) >= julianday(?))",
    )
    .bind(since.to_rfc3339())
    .bind(since.to_rfc3339())
    .fetch_one(pool)
    .await?;
    Ok(LibraryStats {
        documents,
        documents_added,
        notes,
        notes_added,
        added_days: LIBRARY_DAYS,
    })
}

/// Monday of the week containing `day`.
fn monday_of(day: NaiveDate) -> NaiveDate {
    day - Duration::days(i64::from(day.weekday().num_days_from_monday()))
}

fn local_date(at: DateTime<Utc>, tz: Tz) -> NaiveDate {
    at.with_timezone(&tz).date_naive()
}

fn midnight_utc(tz: Tz, day: NaiveDate) -> Result<DateTime<Utc>> {
    to_utc(tz, day.and_time(NaiveTime::MIN)).ok_or_else(|| anyhow!("minuit introuvable pour {day}"))
}

/// Stored timestamps are RFC 3339 (`...Z`). Date-only values are not parsed here.
fn parse_utc(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}
