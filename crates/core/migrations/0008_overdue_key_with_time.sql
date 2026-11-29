-- Overdue pushes are now deduplicated per due *time*:
--   task:<id>:<YYYY-MM-DDTHH:MM:SS+00:00>:overdue   (was task:<id>:<YYYY-MM-DD>:overdue)
--
-- For tasks already pushed under the old key, record the new key as
-- 'skipped' so the upgrade never sends the same overdue push again. The
-- timestamp format must match `overdue_key()` in ingest/src/reminders.rs
-- exactly: UTC, whole seconds, "+00:00" suffix.

INSERT OR IGNORE INTO notifications (task_id, kind, title, status, dedupe_key)
SELECT t.id, 'overdue', 'En retard : ' || t.title, 'skipped',
       'task:' || t.id || ':' || strftime('%Y-%m-%dT%H:%M:%S', t.due_at) || '+00:00:overdue'
FROM tasks t
WHERE t.status IN ('open', 'late')
  AND t.due_at IS NOT NULL
  AND julianday(t.due_at) < julianday('now')
  AND EXISTS (
      SELECT 1 FROM notifications n
      WHERE n.dedupe_key = 'task:' || t.id || ':' || date(t.due_at) || ':overdue'
  );
