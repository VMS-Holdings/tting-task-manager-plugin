# Connections

What each plugin gives other plugins. Written by `node scripts/connections.mjs` from `provides` and `requires.plugins`
in every `plugin.json`. Do not edit by hand.

| Plugin | Call | What it gives | Used by |
|---|---|---|---|
| `class_timetable` | `state` | The semester. `items`: id, kind (exam, task, prep), course, title, date, time, end_time, place, done. `courses`: id, name. | `calendar` |
| `subscriptions` | `state` | The subscriptions and their payments. `month` (YYYY-MM) picks the month of `due.list`: id, name, date, amount in the smallest unit, currency. | `calendar` |
| `work_notes` | `state` | The notes and to-dos. `tasks.rows`: id, text, due, status. `tasks.all` is how many there are. | `calendar` |
