# Spec — À décider, corbeille, tâches terminées (2026-12-02)

> Historical spec, kept for context. Current rules: [trash.md](../domain/trash.md), [tasks.md](../domain/tasks.md), [events.md](../domain/events.md).

User request (French UI, user is not technical):
1. A **decider** for things whose date has passed: an inbox to choose what to do. Once a choice is made the
   item leaves the inbox.
2. A **trash bin** (Corbeille) for deleted tasks/events and for archived past events: everything can be taken
   back (restore) or managed (delete for good, empty).
3. A **done task can be unchecked**. A task checked done stays visible (struck through) for **1 day**, then it
   disappears from the lists (still reachable in Corbeille → Terminées, where it can be reopened).
4. Anything whose **date has passed is shown in red** (overdue tasks, undecided past events).
5. Open issues: #8 (Passés / Manquées), #9 (notify all dated things), #10 (documents limit 300), #11 (Ctrl+R),
   #12 (recurring events, mostly done by the merge: check UI uses `occurrence_start`).

The À décider panel must NOT be a blocking dialog at start-up (issue #8): it is a section on Today plus its own
view; pull-to-refresh must keep working.

## Data (new migration `crates/core/migrations/0012_trash_and_decisions.sql`, append-only)
- `tasks.trashed_at TEXT` — set = in the trash.
- `events.trashed_at TEXT` — set = in the trash.
- `events.decided_at TEXT` — the user decided what to do with this past event (it leaves the inbox).
- `events.archived INTEGER NOT NULL DEFAULT 0` — past event archived (hidden from Agenda/Today, listed in Corbeille → Archivés).
- Synced rows are never hard-deleted while their source still has them (sync would recreate them): "delete
  for good" on a synced event/task keeps a tombstone (`hidden = 1` / `status = 'dismissed'`, `trashed_at` NULL,
  never listed again). Manual rows are really deleted. The ICS upsert and the task engine must not clear
  `trashed_at`, `decided_at`, `archived`, `hidden`.
- Trash auto-purge: rows with `trashed_at` older than 30 days are deleted for good (same rule) by the
  reminder/sync worker tick.

## API contract (backend implements, UI consumes — keep these exact names)
Tasks
- `GET /api/tasks?...` — every list excludes `trashed_at IS NOT NULL`. New param `recent_done=true`: also return
  `status='done'` tasks whose `done_at` is within the last 24 h (so the UI shows them struck through).
- `POST /api/tasks/{id}/action {"action":"complete"}` / `{"action":"reopen"}` — already exist; reopen = uncheck.
- `DELETE /api/tasks/{id}` — now moves to trash (sets `trashed_at`, cancels pending reminders). Source-managed
  tasks may be trashed too. Response `{ "ok": true, "trashed": true }`.

Events
- `GET /api/events` — excludes trashed and archived rows (unless `include_hidden=true`).
- `DELETE /api/events/{id}` — moves to trash (manual or synced).
- `GET /api/events/past?days=14` — the inbox: non-recurring events that ended in the last `days` days (default 14,
  max 60), not decided, not hidden, not trashed, not archived, and without a linked task (`tasks.event_id = id`
  or same `item_id`). Same JSON shape as `/api/events` items.
- `POST /api/events/{id}/decide` body `{"action": "task" | "archive" | "trash", "due_at"?: ISO, "title"?: str}`
  - `task`: create a manual task linked to the event (`event_id`), title = event title unless given, due =
    `due_at` or none; marks `decided_at`. Returns `{ "ok": true, "task": <TaskView> }`.
  - `archive`: `archived = 1`, `decided_at` set. `trash`: `trashed_at` + `decided_at` set.
- `POST /api/events/past/decide-all {"action": "archive"}` — archive every inbox row (bulk). Returns `{ "count": n }`.

Corbeille
- `GET /api/trash` → `{ "tasks": [TaskView + "trashed_at"], "events": [EventView + "trashed_at"],
   "archived": [EventView] (archived past events, newest first, max 200),
   "done": [TaskView] (done more than 24 h ago, newest first, max 200), "purge_days": 30 }`
- `POST /api/trash/{kind}/{id}/restore` (`kind` = `task` | `event`) — task: clears `trashed_at` (done tasks
  also accept `reopen` through the normal action); event: clears `trashed_at`, `archived`, `decided_at`.
- `DELETE /api/trash/{kind}/{id}` — delete for good (tombstone rule above).
- `DELETE /api/trash` — empty the trash (only trashed rows, not archived/done). Returns `{ "count": n }`.
- Every mutation sends `refresh` on the SSE channel like the other handlers.

Dashboard/Today counts (`GET /api/dashboard` or wherever Today gets its numbers): add `past_events` (inbox size)
and `trash` (trashed rows) so the nav can show badges.

## Notifications (#9)
- Tasks with a due time today (`due_all_day = 0`) get one push 30 min before (`task:<id>:<due>:soon`).
- All-day events at 07:00 (done in the merge, keep it).

## Documents (#10)
- `GET /api/documents?limit=&offset=&q=&source=` — default limit 1000, no silent 300 cap; response stays an array.

## UI (designer) — French copy, red/black theme, follow DESIGN.md / PRODUCT.md (impeccable)
- Today: "À décider" section = overdue open tasks (existing review rows) **plus** past events from
  `/api/events/past`, each with buttons: « Créer une tâche » (opens the task composer prefilled, then calls
  decide `task`), « Archiver », « Supprimer » (trash) — undo toast 5 s like other decisions. Header button
  « Tout archiver » for events. Not a modal at start-up.
- Red: `is-overdue` task rows/cards and past undecided events use the danger red (border/left bar + date text),
  in Today, Tâches board, Agenda.
- Done tasks: the round check button toggles: done → `reopen`. Done tasks of the last 24 h stay in lists struck
  through (`recent_done=true`), then vanish.
- New view "Corbeille" (nav entry under "Plus", with badge): sections Supprimés (restore / supprimer
  définitivement / « Vider la corbeille » with confirm), Événements archivés (restore), Terminées (Rouvrir).
  Text: « Les éléments supprimés partent définitivement après 30 jours. »
- Task sheet & event dialog: « Supprimer » now says « Mettre à la corbeille ».
- #11: Ctrl+R (and F5) = sync all + refresh, with a toast; Ctrl+Shift+R keeps the browser reload.
- Keep `node --check crates/server/assets/dashboard.js` green; no new dependencies; no build step.
