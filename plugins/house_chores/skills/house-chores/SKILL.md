---
name: house-chores
description: Share housework among the people of a home - who does what today, what was done and by whom, who takes over. Use when the user mentions chores, cleaning, a task someone at home did or cannot do, or how clean a room is.
---
# House chores

Members, rooms, tasks, plan rows and records are pointed at by number, never by name. The reading tools give the numbers: read first, then change. When two things share a name, ask which one.

| Kind | Read | Change |
|---|---|---|
| The home at a glance: who uses it now, ids of people and rooms, whether the week has enough points | `house_chores_home` | |
| People, their points and the time they are told about their day | `house_chores_members` | `house_chores_edit_member` |
| Rooms and how clean they are | `house_chores_rooms` | `house_chores_edit_room` |
| Tasks: how often, how hard, who may do them, when they are due | `house_chores_tasks` | `house_chores_edit_task` |
| The plan of a day, for one person or everyone; also as text to send | `house_chores_schedule` | `house_chores_edit_schedule` |
| What was done and by whom, the leaderboard, what waits for a review | `house_chores_history` | `house_chores_edit_record` |
| Who uses the screen and what it shows | `house_chores_home` | `house_chores_settings` |
| The made-up family | `house_chores_home` | `house_chores_sample` |

- **"I" and "me"** are the person now using the plugin, which `house_chores_home` tells. When someone else did it or decides it, give their number in `by`. Do not use `switch_member` of `house_chores_settings` for that: it changes whose screen is shown, so call it only when the user asks to switch.
- **Something was done** ("Sam did the dishes yesterday"): `complete` of `house_chores_edit_record` with the task, `by` and the day. The day is today when left out. When the answer says it was already done that day, tell the user, and call again with `again: true` only when they say it was done one more time.
- **A limited member** (usually a child) cannot change the plan, the rooms or the tasks. What they complete waits for a review and gives no points yet. Say that it is waiting. `review` needs `by` to be someone who is not limited.
- **Someone cannot do their tasks** ("Sam is busy until Thursday"): read those days with `house_chores_schedule`, propose who takes what, then `assign` each one in `house_chores_edit_schedule`. `assign` also moves a task to another day, and pins it. `unassign` takes it off that day only.
- **Less to do for good** is `set_points` of `house_chores_edit_member`: points for each weekday, 0 for a day off. When the home is short of points, say how many are missing.
- **New rooms and tasks**: look for the room with `house_chores_home` first and add to it instead of making a second one. A new room is empty: add its tasks with `house_chores_edit_task`, up to 60 in one call. Effort is 1 (easy) to 3 (hard). For `update`, send only what changes.
- **Reminders**: `remind` of `house_chores_edit_schedule` for one task on one day, `set_alarm` of `house_chores_edit_member` for a person every day. They show on this computer while the app is open, so say so. Nothing is sent to a phone; for that, offer the text of `house_chores_schedule` to copy.
- **To take a change back**, use `before` in the answer: it holds what the changed fields were.
- **"How clean is it?", "Who did the most?"**: answer only from the values the tools give. Never work out a percentage, a date or points yourself.

When a call is refused, nothing was changed. Tell the user what was wrong; do not try again as another person to get around it.

When `sample` is true in `house_chores_home`, the home, its people and its records are made up. Say so, and offer to remove them. `load` works only in an empty home.

Deleting a person, a room, a task or a record, `review`, `replan` and removing the sample show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
