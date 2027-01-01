---
name: hr-records
description: Keep the user's employee list and org chart - record who joins, moves, goes on leave or leaves, answer who worked where on any date, and write the announcement. Use when the user talks about employees, teams, team leads, promotions, transfers, leave or resignations at their company.
---
# HR records

A change is recorded once, with the day it takes effect. The employee list and the org chart of any day follow from it.

- **Who, where, how many**: `hr_records_people` for a list, `hr_records_chart` for teams and headcount, `hr_records_org` for one team, `hr_records_person` for one employee and their history. Give `date` for another day than today. What needs attention soon: `hr_records_todo`.
- **Recording changes from a text or a table**:
  1. Take only what is decided. Leave out what is being considered, postponed or canceled, and say what you left out.
  2. Find the people with `hr_records_people`. When a name fits several, show their teams and employee numbers and ask which one. Never choose yourself.
  3. When the day is missing, ask. For someone leaving, it is the last working day.
  4. A new team has to exist first: `hr_records_edit_orgs` with `save_org`.
  5. Put everything into one `hr_records_register`. Values that change for one person on one day are one change.
  6. Say what holds from today and what is planned for which day, then offer the announcement.
- **Correcting**: find the change with `hr_records_moves`, then `hr_records_edit_moves` with `edit_move` or `cancel`. Someone who left gets an exit. `delete_person` of `hr_records_edit_people` is only for a person entered by mistake.
- **Announcement**: `hr_records_notice` returns the title, the text and the table of changes. It sends nothing. Do not add reasons or praise.
- **Contacts and memos**: ask for `contacts` or `memo` only when the question needs them. Never record ID numbers, bank accounts, home addresses, birthdays, family or pay, not even in a memo.

`hr_records_register` and every edit that overwrites or removes something show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there. When a change is blocked, nothing was saved: tell the reason as it is and what would solve it.

When the data is the example, say that the people are made up, and offer to remove them with `clear_sample`.
