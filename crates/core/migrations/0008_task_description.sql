-- The user's own description of a task. When NULL, the linked item's body is shown.
ALTER TABLE tasks ADD COLUMN description TEXT;
