# Connections

What each plugin gives other plugins. Written by `node scripts/connections.mjs` from `provides` and `requires.plugins`
in every `plugin.json`. Do not edit by hand.

| Plugin | Call | What it gives | Used by |
|---|---|---|---|
| `class_timetable` | `state` | The semester. `items`: id, kind (exam, task, prep), course, title, date, time, end_time, place, done. `courses`: id, name. | `calendar` |
| `grocery_list` | `share.bought` | Things bought in one `month` (YYYY-MM), without samples. `rows`: id, name, date. | `household_budget` |
| `household_budget` | `share.month_total` | Income and spending of one `month` (YYYY-MM) without sample entries: month, currency, income, expense, in the smallest unit. | `savings_goals` |
| `quotes_invoices` | `share.received` | Money received in one `month` (YYYY-MM) until today, without samples. `rows`: id, name of the client, date, amount after the fee in the smallest unit, currency. | `household_budget` |
| `subscriptions` | `state` | The subscriptions and their payments. `month` (YYYY-MM) picks the month of `due.list`: id, name, date, amount in the smallest unit, currency. | `calendar` |
| `subscriptions` | `share.month_payments` | The payments of one `month` (YYYY-MM), past and coming, without sample subscriptions. `rows`: id, name, date, amount in the smallest unit, currency. | `household_budget` |
| `work_notes` | `state` | The notes and to-dos. `tasks.rows`: id, text, due, status. `tasks.all` is how many there are. | `calendar` |
