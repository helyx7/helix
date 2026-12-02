-- Trash bin, decisions on past events, archived events.
--
-- trashed_at   set = in the trash (hidden everywhere, restorable, purged after 30 days).
-- decided_at   the user chose what to do with a past event (leaves the inbox).
-- archived     past event archived (hidden from Agenda/Today, listed in the trash view).
-- purged       tombstone of a synced row deleted for good: the source still has it, so
--              the row must stay (the sync would recreate it) but is never listed again.
-- Sync never writes these columns.
ALTER TABLE tasks ADD COLUMN trashed_at TEXT;
ALTER TABLE tasks ADD COLUMN purged INTEGER NOT NULL DEFAULT 0;
ALTER TABLE events ADD COLUMN trashed_at TEXT;
ALTER TABLE events ADD COLUMN decided_at TEXT;
ALTER TABLE events ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;
ALTER TABLE events ADD COLUMN purged INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS tasks_trashed ON tasks(trashed_at) WHERE trashed_at IS NOT NULL;
CREATE INDEX IF NOT EXISTS events_trashed ON events(trashed_at) WHERE trashed_at IS NOT NULL;
