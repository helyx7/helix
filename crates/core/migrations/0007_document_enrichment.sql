-- Preserve an event's ICS description and let users snooze an overdue task
-- without replacing its original due date.

ALTER TABLE events ADD COLUMN description TEXT;
ALTER TABLE tasks ADD COLUMN remind_at TEXT;

CREATE INDEX IF NOT EXISTS tasks_remind_at ON tasks(remind_at);
