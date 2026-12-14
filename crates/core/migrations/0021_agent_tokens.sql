-- Read-only access for AI agents (#6). Only the SHA-256 of the token is stored.
-- One active row at a time: `helvyx agent token` replaces it, `helvyx agent revoke` deletes it.
CREATE TABLE IF NOT EXISTS agent_tokens (
    token_hash TEXT PRIMARY KEY,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
