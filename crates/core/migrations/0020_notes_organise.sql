-- Notes (#26): tags, pinning and full-text search.
-- tags is a JSON array of strings; pinned notes come first in lists.
ALTER TABLE notes ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';
ALTER TABLE notes ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;

CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
    title, body_md, tags,
    content='notes', content_rowid='id'
);
CREATE TRIGGER IF NOT EXISTS notes_fts_ai AFTER INSERT ON notes BEGIN
    INSERT INTO notes_fts(rowid, title, body_md, tags) VALUES (new.id, new.title, new.body_md, new.tags);
END;
CREATE TRIGGER IF NOT EXISTS notes_fts_ad AFTER DELETE ON notes BEGIN
    INSERT INTO notes_fts(notes_fts, rowid, title, body_md, tags) VALUES ('delete', old.id, old.title, old.body_md, old.tags);
END;
CREATE TRIGGER IF NOT EXISTS notes_fts_au AFTER UPDATE ON notes BEGIN
    INSERT INTO notes_fts(notes_fts, rowid, title, body_md, tags) VALUES ('delete', old.id, old.title, old.body_md, old.tags);
    INSERT INTO notes_fts(rowid, title, body_md, tags) VALUES (new.id, new.title, new.body_md, new.tags);
END;
INSERT INTO notes_fts(notes_fts) VALUES ('rebuild');
CREATE INDEX IF NOT EXISTS notes_pinned ON notes(pinned) WHERE pinned = 1;
