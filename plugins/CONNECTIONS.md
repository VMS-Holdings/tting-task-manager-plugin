# Connections

What each plugin gives other plugins. Written by `node scripts/connections.mjs` from `provides` and `requires.plugins`
in every `plugin.json`. Do not edit by hand.

| Plugin | Call | What it gives | Used by |
|---|---|---|---|
| `class_timetable` | `state` | The semester. `items`: id, kind (exam, task, prep), course, title, date, time, end_time, place, done. `courses`: id, name. | `calendar` |
| `household_budget` | `share.month_total` | Income and spending of one `month` (YYYY-MM) without sample entries: month, currency, income, expense, in the smallest unit. | `savings_goals` |
| `job_applications` | `share.experiences` | Experiences the person wrote down, without the sample: `experiences`, each with id, title, period (free text), body and from (the plugin and id it was taken from, or null). | `resume` |
| `resume` | `share.careers` | Jobs of the resumes, without the sample: `careers`, each with id, company, role, start, end (YYYY-MM, YYYY, `now` or as typed), did (plain sentences) and from (the plugin and id it was taken from, or null). A job in copies of one resume comes once. | `job_applications` |
| `subscriptions` | `state` | The subscriptions and their payments. `month` (YYYY-MM) picks the month of `due.list`: id, name, date, amount in the smallest unit, currency. | `calendar` |
| `work_notes` | `state` | The notes and to-dos. `tasks.rows`: id, text, due, status. `tasks.all` is how many there are. | `calendar` |
