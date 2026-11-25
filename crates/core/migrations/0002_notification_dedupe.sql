-- Notification deduplication.
--
-- Reminders are generated from tasks (7/3/1 days before, plus the day itself).
-- The key makes the generation idempotent: running the worker twice never
-- sends the same reminder twice.

ALTER TABLE notifications ADD COLUMN dedupe_key TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS notifications_dedupe
    ON notifications(dedupe_key)
    WHERE dedupe_key IS NOT NULL;
