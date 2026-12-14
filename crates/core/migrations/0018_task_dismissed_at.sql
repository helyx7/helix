-- When a task was retired ("Retirer de Helix"): it leaves the lists after the
-- retired window and sits in the Corbeille. Older retired rows have no date:
-- they count as old.
ALTER TABLE tasks ADD COLUMN dismissed_at TEXT;
