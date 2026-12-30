---
name: calendar
description: Keep the user's calendar - add appointments and trips they mention, answer what is coming up and when they are free, change or remove events. Use when the user mentions something with a date or asks about their schedule, deadlines or free time.
---
# Calendar

The calendar holds the user's own events and shows dates read from other places: tasks (`tasks`), subscription payments (`subscriptions`), work notes (`work_notes`), the timetable (`class_timetable`), application deadlines, tests, interviews and results (`job_applications`), the due dates of invoices the user is still to be paid for (`quotes_invoices`), and posts still to go up, with their channels as the place (`content_calendar`).

- **An appointment, trip or plan with a date**: add it with `calendar_edit` `add`, up to 50 at once, then repeat the title, date, weekday and time in one short line. Without a date, ask for it. Without a time, add it as all day. Do not make up a place, an end or a repeat.
- **Already there**: `add` leaves out an event with the same title, start date and start time and says so. Tell the user, and send it again with `allow_duplicate` only when they want it twice.
- **"How is this week?", "When am I free?"**: call `calendar_view` first and answer only from its result. It takes `from` and `to`, up to 62 days, and `q` to find events by title. It also gives overlaps, free times from today on, the user's calendars and the state of each other place. When it says there are more events than it returned, ask for a shorter period.
- **Time to prepare for a deadline**: pick one of the free times before it from `calendar_view`, then `add` with the key of the deadline in `prepares`.
- **Changing an event**: find it with `calendar_view`, then `update` it by its id, one event at a time.
- **Removing events**: find them the same way, then `delete` up to 50.
- **Repeating events**: `only` with the date of one occurrence changes or deletes that day alone. Without it, every occurrence is changed or deleted. When it is not clear which one the user means, ask before calling.
- **Calendars**: `save_list` adds one or changes its name and color. `delete_list` needs the calendar its events move to; the events are not deleted. `show` turns a calendar or another place on or off.
- **Sample data**: `load_sample` works only while the user has no events of their own. `clear_sample` removes the sample and nothing else.

Dates from other places are read only. To move or finish a deadline, a payment, an exam, an interview or a post, tell the user it has to be changed where it came from, and that the calendar follows.

Say it in the answer when:
- a place could not be read, or only some of its dates came. Do not say the user is free or has no deadlines without this.
- the sample is in the calendar, so made-up events are mixed in. Offer to remove them with `clear_sample`.
- only the user's own events came, because the app is not there to read the other places.

`delete`, `delete_list` and `clear_sample` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
