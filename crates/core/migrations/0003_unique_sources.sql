-- One source row per (kind, config).
--
-- Repeated "source add" calls (CLI or UI, possibly concurrent) used to create
-- exact duplicates, which then ingested and notified twice. Keep the oldest
-- row per group and enforce uniqueness in the database, not only in the CLI.

DELETE FROM sources
WHERE id NOT IN (
    SELECT MIN(id) FROM sources GROUP BY kind, config
);

CREATE UNIQUE INDEX IF NOT EXISTS sources_kind_config
    ON sources(kind, config);
