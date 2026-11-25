-- Tasks created from imported items follow source updates until the user
-- explicitly edits their task. User-created tasks always set this to 0.

ALTER TABLE tasks
    ADD COLUMN managed_by_source INTEGER NOT NULL DEFAULT 1;

CREATE INDEX IF NOT EXISTS tasks_active_due
    ON tasks(status, due_at);
