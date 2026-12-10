-- Notice of a feed that synced but skipped unreadable events, e.g. "2 événement(s) illisible(s) dans le flux".
-- Set by a full read (200), kept by a 304 and by an error: a warning, separate from last_error.
ALTER TABLE sources ADD COLUMN unreadable_note TEXT;
