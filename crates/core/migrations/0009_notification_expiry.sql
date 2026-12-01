-- Event reminders must not go out once their event has started: the dispatcher
-- skips a pending row whose expires_at has passed (quiet hours included).
ALTER TABLE notifications ADD COLUMN expires_at TEXT;
