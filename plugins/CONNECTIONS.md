# Connections

What each plugin gives other plugins. Written by `node scripts/connections.mjs` from `provides` and `requires.plugins`
in every `plugin.json`. Do not edit by hand.

| Plugin | Call | What it gives | Used by |
|---|---|---|---|
| `attendance_leave` | `share.month_work` | What one `month` (YYYY-MM) of attendance came to, without the sample: `until` (last day with a record, or null) and `people`, each with id, name, joined, from (the plugin, id and name this person was matched to, or null), worked (minutes), overtime and day_off_work (lists of day and minutes: past the planned hours of a workday, and all work on a day off or holiday), leave, other_leave and absent (days), nights (days with work between 22:00 and 06:00), leave_worked (days of leave with work that is in neither list) and missing (days left out because a clock time is missing). Approved leave only. | `payroll` |
| `class_timetable` | `state` | The semester. `items`: id, kind (exam, task, prep), course, title, date, time, end_time, place, done. `courses`: id, name. | `calendar` |
| `grocery_list` | `share.bought` | Things bought in one `month` (YYYY-MM), without samples. `rows`: id, name, date. | `household_budget` |
| `household_budget` | `share.month_total` | Income and spending of one `month` (YYYY-MM) without sample entries: month, currency, income, expense, in the smallest unit. | `savings_goals` |
| `household_budget` | `share.period_total` | Income and spending of the days `from` to `to` (YYYY-MM-DD, both counted) without sample entries: from, to, currency, income, expense, in the smallest unit, and entries, how many there are. 0 entries: nothing was written down. | `net_worth` |
| `hr_records` | `share.staff` | Employees without the sample: `people`, each with id, name, dept (the org they are in today, or were on their last day; null without one), joined (YYYY-MM-DD) and left (the last working day, also a planned one, or null). No contacts, notes, leaves or reasons. | `attendance_leave`, `payroll` |
| `inventory` | `share.items` | The person's own items with their current stock, by name. Takes `q` (words that are all in the name, SKU or barcode) and `limit` (1 to 50, 20 without it). `total`: how many fit. `items`: id, name, detail (tells items of one name apart, else empty), sku, stock (may have decimals or be below 0). |  |
| `job_applications` | `share.experiences` | Experiences the person wrote down, without the sample: `experiences`, each with id, title, period (free text), body and from (the plugin and id it was taken from, or null). | `resume` |
| `job_applications` | `share.dates` | Dates of the applications that still go on, without samples. `dates`: id, kind (deadline, test, interview, result, other), company, title (null for a deadline), date, time (HH:MM or null). A deadline is there only until the application is handed in. | `calendar` |
| `quotes_invoices` | `share.due` | Invoices that were sent and not paid in full, without samples. `rows`: id, name of the client (the number of the invoice when there is none), date it is due, amount still to come in the smallest unit, currency. | `calendar` |
| `quotes_invoices` | `share.received` | Money received in one `month` (YYYY-MM) until today, without samples. `rows`: id, name of the client, date, amount after the fee in the smallest unit, currency. | `household_budget` |
| `resume` | `share.careers` | Jobs of the resumes, without the sample: `careers`, each with id, company, role, start, end (YYYY-MM, YYYY, `now` or as typed), did (plain sentences) and from (the plugin and id it was taken from, or null). A job in copies of one resume comes once. | `job_applications` |
| `subscriptions` | `state` | The subscriptions and their payments. `month` (YYYY-MM) picks the month of `due.list`: id, name, date, amount in the smallest unit, currency. | `calendar` |
| `subscriptions` | `share.month_payments` | The payments of one `month` (YYYY-MM), past and coming, without sample subscriptions. `rows`: id, name, date, amount in the smallest unit, currency. | `household_budget` |
| `work_notes` | `state` | The notes and to-dos. `tasks.rows`: id, text, due, status. `tasks.all` is how many there are. | `calendar` |
