-- Deleted occurrences (EXDATE) of a synced recurring series: JSON array of
-- RFC3339 instants, NULL when there are none.
ALTER TABLE events ADD COLUMN exdates TEXT;
