-- Notification upgrade: history metadata, retries and ntfy action buttons.
--
-- `kind` separates task reminders, overdue pushes, the daily digest and test
-- sends in the history. `attempts` lets the dispatcher retry a transient ntfy
-- failure a few times without ever re-sending a delivered row.

ALTER TABLE notifications ADD COLUMN kind TEXT NOT NULL DEFAULT 'reminder';
ALTER TABLE notifications ADD COLUMN task_id INTEGER;
ALTER TABLE notifications ADD COLUMN tags TEXT;
ALTER TABLE notifications ADD COLUMN click TEXT;
ALTER TABLE notifications ADD COLUMN error TEXT;
ALTER TABLE notifications ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS notifications_task ON notifications(task_id);
CREATE INDEX IF NOT EXISTS notifications_sent ON notifications(sent_at);

-- Single-use tokens behind the ntfy "Terminer" / "Reporter" buttons.
-- Only the SHA-256 of the token is stored; the raw token lives in the push.
CREATE TABLE IF NOT EXISTS notification_actions (
    token_hash TEXT PRIMARY KEY,
    task_id    INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    action     TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    used_at    TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE INDEX IF NOT EXISTS notification_actions_task ON notification_actions(task_id);

-- Rows still pending from the old notifier (0001-0004) are not sent on
-- upgrade: they may be days old and would arrive as a burst. Their dedupe
-- keys stay, so the same reminders are not generated again either.
UPDATE notifications SET status = 'skipped' WHERE status = 'pending';
