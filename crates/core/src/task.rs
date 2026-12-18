//! Task status rules: which action is allowed from which status, and where it leads.
//! Pure logic, no SQL and no HTTP. Diagram and invariants: `docs/domain/tasks.md`.

use crate::models::Task;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// `tasks.status`. The trash is not a status: see [`TaskState::trashed_at`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum TaskStatus {
    Open,
    /// Kept overdue on purpose.
    Late,
    Done,
    /// Retired from Helvyx, source untouched.
    Dismissed,
}

/// What [`transition`] needs to know about a task.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TaskState {
    pub status: TaskStatus,
    pub trashed_at: Option<String>,
    pub due_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskAction {
    Complete,
    /// The source ticked the line (`- [x]`) the task comes from.
    CompleteFromSource,
    KeepOverdue,
    /// New due date: `reschedule`, the ntfy postpone button, or a `PATCH` of the date.
    Reschedule,
    Snooze,
    CancelReminder,
    Dismiss,
    Reopen,
    /// Out of the trash, or out of the retired tasks.
    Restore,
    /// Leaves a tombstone. Whether the user may ask for it: `trash::can_delete_for_good`.
    DeleteForGood,
}

/// Why an action is refused; the text is shown to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TaskRefusal {
    #[error("cette tâche est dans la corbeille : restaure-la d'abord")]
    Trashed,
    #[error("cette tâche n'est plus active")]
    Inactive,
    #[error("cette tâche n'est pas encore en retard")]
    NotOverdue,
}

impl Task {
    pub fn state(&self) -> TaskState {
        TaskState {
            status: self.status,
            trashed_at: self.trashed_at.clone(),
            due_at: self.due_at.clone(),
        }
    }
}

impl TaskState {
    pub fn require_not_trashed(&self) -> Result<(), TaskRefusal> {
        if self.trashed_at.is_some() {
            return Err(TaskRefusal::Trashed);
        }
        Ok(())
    }

    pub fn require_active(&self) -> Result<(), TaskRefusal> {
        self.require_not_trashed()?;
        match self.status {
            TaskStatus::Open | TaskStatus::Late => Ok(()),
            TaskStatus::Done | TaskStatus::Dismissed => Err(TaskRefusal::Inactive),
        }
    }

    fn is_overdue(&self, now: DateTime<Utc>) -> bool {
        self.due_at
            .as_deref()
            .and_then(|due| DateTime::parse_from_rfc3339(due).ok())
            .is_some_and(|due| due < now)
    }
}

/// The status after `action`, or why it is refused. The same status back means
/// the action does not move the task.
pub fn transition(
    state: &TaskState,
    action: TaskAction,
    now: DateTime<Utc>,
) -> Result<TaskStatus, TaskRefusal> {
    use TaskStatus::{Dismissed, Done, Late, Open};
    let status = state.status;
    match action {
        // Already there: accepted without effect, even in the trash.
        TaskAction::Complete if status == Done => Ok(Done),
        TaskAction::KeepOverdue if status == Late => Ok(Late),
        TaskAction::Dismiss if status == Dismissed => Ok(Dismissed),

        TaskAction::Complete => state.require_active().map(|()| Done),
        TaskAction::KeepOverdue => {
            state.require_active()?;
            if state.is_overdue(now) {
                Ok(Late)
            } else {
                Err(TaskRefusal::NotOverdue)
            }
        }
        TaskAction::Dismiss => state.require_active().map(|()| Dismissed),
        TaskAction::Reschedule => state.require_active().map(|()| Open),
        // A snoozed overdue task counts as kept, so it leaves « À décider ».
        TaskAction::Snooze => {
            state.require_active()?;
            Ok(if state.is_overdue(now) { Late } else { status })
        }
        TaskAction::CancelReminder => state.require_active().map(|()| status),
        TaskAction::Reopen => {
            state.require_not_trashed()?;
            Ok(match status {
                Done | Dismissed => Open,
                Open | Late => status,
            })
        }

        // The sync and the trash act on trashed tasks too.
        TaskAction::CompleteFromSource => match status {
            Open | Late => Ok(Done),
            Done | Dismissed => Err(TaskRefusal::Inactive),
        },
        TaskAction::Restore => Ok(match status {
            Dismissed => Open,
            Open | Late | Done => status,
        }),
        TaskAction::DeleteForGood => Ok(match status {
            Open | Late => Dismissed,
            Done | Dismissed => status,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TaskRefusal::{Inactive, NotOverdue, Trashed};
    use TaskStatus::{Dismissed, Done, Late, Open};
    use chrono::{Duration, TimeZone};

    const STATUSES: [TaskStatus; 4] = [Open, Late, Done, Dismissed];
    const ACTIONS: [TaskAction; 10] = [
        TaskAction::Complete,
        TaskAction::CompleteFromSource,
        TaskAction::KeepOverdue,
        TaskAction::Reschedule,
        TaskAction::Snooze,
        TaskAction::CancelReminder,
        TaskAction::Dismiss,
        TaskAction::Reopen,
        TaskAction::Restore,
        TaskAction::DeleteForGood,
    ];

    /// No wildcard: a new variant stops the build here. Add it to the list above too.
    #[test]
    fn the_tables_cover_every_status_and_action() {
        for (i, status) in STATUSES.into_iter().enumerate() {
            let position = match status {
                Open => 0,
                Late => 1,
                Done => 2,
                Dismissed => 3,
            };
            assert_eq!(position, i);
        }
        for (i, action) in ACTIONS.into_iter().enumerate() {
            let position = match action {
                TaskAction::Complete => 0,
                TaskAction::CompleteFromSource => 1,
                TaskAction::KeepOverdue => 2,
                TaskAction::Reschedule => 3,
                TaskAction::Snooze => 4,
                TaskAction::CancelReminder => 5,
                TaskAction::Dismiss => 6,
                TaskAction::Reopen => 7,
                TaskAction::Restore => 8,
                TaskAction::DeleteForGood => 9,
            };
            assert_eq!(position, i);
        }
    }

    type Outcome = Result<TaskStatus, TaskRefusal>;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 18, 12, 0, 0).unwrap()
    }

    fn act(status: TaskStatus, action: TaskAction, due: Option<&str>, trashed: bool) -> Outcome {
        let state = TaskState {
            status,
            trashed_at: trashed.then(|| "2026-12-17T00:00:00Z".into()),
            due_at: due.map(Into::into),
        };
        transition(&state, action, now())
    }

    /// Outcomes from open, late, done, dismissed, in that order.
    fn check(action: TaskAction, due: Option<&str>, trashed: bool, expected: [Outcome; 4]) {
        for (from, expected) in STATUSES.into_iter().zip(expected) {
            assert_eq!(
                act(from, action, due, trashed),
                expected,
                "{action:?} from {from:?}, due {due:?}, trashed {trashed}"
            );
        }
    }

    const PAST: Option<&str> = Some("2026-12-18T11:59:59Z");
    const FUTURE: Option<&str> = Some("2026-12-18T12:00:01Z");
    const REFUSED: Outcome = Err(Inactive);
    const IN_TRASH: Outcome = Err(Trashed);

    #[test]
    fn only_an_active_task_can_be_completed() {
        for due in [None, PAST, FUTURE] {
            check(
                TaskAction::Complete,
                due,
                false,
                [Ok(Done), Ok(Done), Ok(Done), REFUSED],
            );
        }
    }

    #[test]
    fn a_ticked_source_line_completes_an_active_task_even_in_the_trash() {
        for trashed in [false, true] {
            check(
                TaskAction::CompleteFromSource,
                FUTURE,
                trashed,
                [Ok(Done), Ok(Done), REFUSED, REFUSED],
            );
        }
    }

    #[test]
    fn only_an_overdue_task_can_be_kept_late() {
        check(
            TaskAction::KeepOverdue,
            PAST,
            false,
            [Ok(Late), Ok(Late), REFUSED, REFUSED],
        );
        for due in [None, FUTURE, Some("pas une date")] {
            check(
                TaskAction::KeepOverdue,
                due,
                false,
                [Err(NotOverdue), Ok(Late), REFUSED, REFUSED],
            );
        }
    }

    #[test]
    fn a_task_due_right_now_is_not_overdue() {
        let due = Some("2026-12-18T13:00:00+01:00");
        assert_eq!(
            act(Open, TaskAction::KeepOverdue, due, false),
            Err(NotOverdue)
        );
        assert_eq!(act(Open, TaskAction::Snooze, due, false), Ok(Open));
        let state = TaskState {
            status: Open,
            trashed_at: None,
            due_at: due.map(Into::into),
        };
        let later = now() + Duration::seconds(1);
        assert_eq!(transition(&state, TaskAction::KeepOverdue, later), Ok(Late));
    }

    #[test]
    fn a_new_due_date_reopens_a_late_task_but_not_a_closed_one() {
        for due in [None, PAST, FUTURE] {
            check(
                TaskAction::Reschedule,
                due,
                false,
                [Ok(Open), Ok(Open), REFUSED, REFUSED],
            );
        }
    }

    #[test]
    fn snoozing_an_overdue_open_task_keeps_it_late() {
        check(
            TaskAction::Snooze,
            PAST,
            false,
            [Ok(Late), Ok(Late), REFUSED, REFUSED],
        );
        for due in [None, FUTURE] {
            check(
                TaskAction::Snooze,
                due,
                false,
                [Ok(Open), Ok(Late), REFUSED, REFUSED],
            );
        }
    }

    #[test]
    fn cancelling_a_reminder_never_changes_the_status() {
        check(
            TaskAction::CancelReminder,
            PAST,
            false,
            [Ok(Open), Ok(Late), REFUSED, REFUSED],
        );
    }

    #[test]
    fn only_an_active_task_can_be_dismissed() {
        check(
            TaskAction::Dismiss,
            PAST,
            false,
            [Ok(Dismissed), Ok(Dismissed), REFUSED, Ok(Dismissed)],
        );
    }

    #[test]
    fn reopening_brings_a_closed_task_back_and_leaves_an_active_one_alone() {
        check(
            TaskAction::Reopen,
            PAST,
            false,
            [Ok(Open), Ok(Late), Ok(Open), Ok(Open)],
        );
    }

    #[test]
    fn in_the_trash_user_actions_are_refused_unless_already_done() {
        let t = IN_TRASH;
        check(TaskAction::Complete, PAST, true, [t, t, Ok(Done), t]);
        check(TaskAction::KeepOverdue, PAST, true, [t, Ok(Late), t, t]);
        check(TaskAction::Dismiss, PAST, true, [t, t, t, Ok(Dismissed)]);
        for action in [
            TaskAction::Reschedule,
            TaskAction::Snooze,
            TaskAction::CancelReminder,
            TaskAction::Reopen,
        ] {
            check(action, PAST, true, [t; 4]);
        }
    }

    #[test]
    fn restoring_only_reopens_a_dismissed_task() {
        for trashed in [false, true] {
            check(
                TaskAction::Restore,
                PAST,
                trashed,
                [Ok(Open), Ok(Late), Ok(Done), Ok(Open)],
            );
        }
    }

    #[test]
    fn a_tombstone_is_never_active() {
        for trashed in [false, true] {
            check(
                TaskAction::DeleteForGood,
                PAST,
                trashed,
                [Ok(Dismissed), Ok(Dismissed), Ok(Done), Ok(Dismissed)],
            );
        }
    }

    /// Invariants over every status, action, due date and trash state.
    #[test]
    fn invariants_hold_for_every_transition() {
        for from in STATUSES {
            for action in ACTIONS {
                for due in [None, PAST, FUTURE] {
                    for trashed in [false, true] {
                        let Ok(to) = act(from, action, due, trashed) else {
                            continue;
                        };
                        let context = format!("{action:?} from {from:?}, due {due:?}");
                        if from != Late && to == Late {
                            assert_eq!((from, due), (Open, PAST), "late: {context}");
                        }
                        if from != Done && to == Done {
                            assert!(matches!(from, Open | Late), "done: {context}");
                        }
                        if matches!(from, Done | Dismissed) && matches!(to, Open | Late) {
                            assert_eq!(to, Open, "{context}");
                            assert!(
                                matches!(action, TaskAction::Reopen | TaskAction::Restore),
                                "back to active: {context}"
                            );
                        }
                        assert_ne!((from, to), (Done, Dismissed), "{context}");
                        assert_ne!((from, to), (Dismissed, Done), "{context}");
                    }
                }
            }
        }
    }

    #[tokio::test]
    async fn json_and_sql_values_are_the_ones_already_stored() {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        for (status, text) in [
            (Open, "open"),
            (Late, "late"),
            (Done, "done"),
            (Dismissed, "dismissed"),
        ] {
            assert_eq!(serde_json::to_value(status).unwrap(), text);
            assert_eq!(
                serde_json::from_value::<TaskStatus>(text.into()).unwrap(),
                status
            );
            let (stored, read): (String, TaskStatus) = sqlx::query_as("SELECT ?, ?")
                .bind(status)
                .bind(text)
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!((stored.as_str(), read), (text, status));
        }
    }
}
