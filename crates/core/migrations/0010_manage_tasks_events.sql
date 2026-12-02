-- Richer task and event management.
--
-- Tasks: description, all-day due dates, recurrence, estimate, manual
-- ordering, a link to an event and an origin. `labels` (JSON array) holds
-- the tags. Tasks created by a source can only be dismissed, never deleted
-- (the engine would otherwise recreate them).

-- tasks.description: added by 0008_task_description.
ALTER TABLE tasks ADD COLUMN due_all_day INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tasks ADD COLUMN recurrence TEXT;
ALTER TABLE tasks ADD COLUMN estimate_minutes INTEGER;
ALTER TABLE tasks ADD COLUMN event_id INTEGER REFERENCES events(id) ON DELETE SET NULL;
ALTER TABLE tasks ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tasks ADD COLUMN origin TEXT NOT NULL DEFAULT 'source';
ALTER TABLE tasks ADD COLUMN updated_at TEXT;

-- Existing tasks without an item were created by hand.
UPDATE tasks SET origin = 'manual' WHERE item_id IS NULL;
UPDATE tasks SET position = id, updated_at = created_at;

CREATE INDEX IF NOT EXISTS tasks_event ON tasks(event_id);

CREATE TABLE IF NOT EXISTS task_checklist (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id    INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    text       TEXT NOT NULL,
    done       INTEGER NOT NULL DEFAULT 0,
    position   INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE INDEX IF NOT EXISTS task_checklist_task ON task_checklist(task_id, position);

-- Events: manual events (editable) and local-only fields on synced ones
-- (hidden, note, reminder, color survive every ICS sync: the upsert does
-- not touch them).
-- events.description: added by 0007_document_enrichment.
ALTER TABLE events ADD COLUMN color TEXT;
ALTER TABLE events ADD COLUMN reminder_minutes INTEGER;
ALTER TABLE events ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;
ALTER TABLE events ADD COLUMN note TEXT;
ALTER TABLE events ADD COLUMN manual INTEGER NOT NULL DEFAULT 0;
ALTER TABLE events ADD COLUMN updated_at TEXT;

CREATE INDEX IF NOT EXISTS events_reminders ON events(reminder_minutes) WHERE reminder_minutes IS NOT NULL;

-- Notification rows for event reminders point at the event.
ALTER TABLE notifications ADD COLUMN event_id INTEGER;
