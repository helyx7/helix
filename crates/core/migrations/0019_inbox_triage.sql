-- Inbox triage (#24). items.status: 'new' (unsorted), 'read' (seen, still in
-- the inbox), 'sorted' (turned into a task), 'archived', 'trashed' (Corbeille,
-- restorable), 'purged' (tombstone: the source still has it, sync must not
-- recreate it). read_at drives the automatic archive of read items;
-- decided_at is set when an action takes the item out of the inbox;
-- trashed_at is when it went to the Corbeille. Sync never writes these.
ALTER TABLE items ADD COLUMN read_at TEXT;
ALTER TABLE items ADD COLUMN decided_at TEXT;
ALTER TABLE items ADD COLUMN trashed_at TEXT;
CREATE INDEX IF NOT EXISTS items_read_at ON items(read_at) WHERE read_at IS NOT NULL;
CREATE INDEX IF NOT EXISTS items_trashed ON items(trashed_at) WHERE trashed_at IS NOT NULL;

-- Items imported before triage existed all carry the default 'new'. Those older
-- than 7 days are history, not an inbox to sort. Documents and notes stay put.
UPDATE items SET status = 'archived', decided_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')
WHERE status = 'new' AND kind NOT IN ('document', 'note')
  AND julianday(fetched_at) < julianday('now', '-7 days');
