-- Error-level health problems being watched for the ntfy alert (#28).
-- `first_seen` starts the one-hour grace; `last_alert` limits alerts to one per day.
CREATE TABLE IF NOT EXISTS health_alerts (
    problem_id TEXT PRIMARY KEY,
    first_seen TEXT NOT NULL,
    last_alert TEXT
);
