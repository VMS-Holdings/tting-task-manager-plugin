---
name: house-chores
description: Share housework among the people of a home - who does what today, what was done and by whom, who takes over. Use when the user mentions chores, cleaning, a task someone at home did or cannot do, or how clean a room is.
---
# House chores

Members, rooms, tasks, plan rows and records are pointed at by number, never by name. The reading tools give the numbers: read first, then change. When two things share a name, ask which one.

| Question | Tool |
|---|---|
| Who lives here, which rooms and tasks there are, how clean they are, who may do them, whether the week has enough points | `house_chores_home` |
| What is planned for a day, for one person or the whole home, and what is already done; also as text to send | `house_chores_schedule` |
| Who did what in a period, the leaderboard, what waits for a review | `house_chores_history` |
| Any change | `house_chores_edit` |

- **"I" and "me"** are the person now using the plugin, which `house_chores_home` tells. When someone else did it or decides it, give their number in `by`. Do not use `switch_member` for that: it changes whose screen is shown, so call it only when the user asks to switch.
- **Something was done** ("Sam did the dishes yesterday"): `complete` with the task, `by` and the day. The day is today when left out. When the answer says it was already done that day, tell the user, and call again with `again: true` only when they say it was done one more time.
- **A limited member** (usually a child) cannot change the plan, the rooms or the tasks. What they complete waits for a review and gives no points yet. Say that it is waiting. `review` needs `by` to be someone who is not limited.
- **Someone cannot do their tasks** ("Sam is busy until Thursday"): read those days with `house_chores_schedule`, propose who takes what, then `assign` each one. `assign` also moves a task to another day, and pins it. `unassign` takes it off that day only.
- **Less to do for good** is `set_points`: points for each weekday, 0 for a day off. When the home is short of points, say how many are missing.
- **New rooms and tasks**: look for the room with `house_chores_home` first and add to it instead of making a second one. `add_tasks` takes up to 60 tasks in one call. Effort is 1 (easy) to 3 (hard). For `update_task`, send only what changes.
- **Reminders**: `remind` for one task on one day, `set_alarm` for a person every day. They show on this computer while the app is open, so say so. Nothing is sent to a phone; for that, offer the text of `house_chores_schedule` to copy.
- **"How clean is it?", "Who did the most?"**: answer only from the values the tools give. Never work out a percentage, a date or points yourself.

When a call is refused, nothing was changed. Tell the user what was wrong; do not try again as another person to get around it.

When the answer says sample data is in, the home, its people and its records are made up. Say so, and offer `clear_sample`. `load_sample` works only in an empty home.

`review`, `replan`, `delete_task`, `delete_room`, `delete_member`, `delete_record` and `clear_sample` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
