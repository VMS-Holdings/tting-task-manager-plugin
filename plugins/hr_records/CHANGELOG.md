# Changelog

## 0.1.4

- In tting-os, HR records has an icon in the Dock, a window of its own and a widget for the desktop. The widget shows how many things there are to check, how many people work here today and how many changes come in the next 30 days. It only counts: no names, teams or reasons.
- When the app's AI changes or deletes what you have open, the screen shows it, and what you had typed stays. If you both changed the same thing, you are asked before anything is written over.
- When the data cannot be read again, what you were looking at stays on the screen, and it is tried again by itself.
- The app's AI can now read and write the announcement that is kept with a set of changes. You see a card before it is saved.
- The app's AI now has separate tools for changes, employees, teams, announcements, settings and the sample. It says so when something it sends does not fit instead of leaving it out. An assistant outside the app that used `hr_records_edit` finds the same actions in the new tools.
- Plugins that read your employees from here, such as Attendance and leave and Payroll, need their newest version. An older one keeps what it has read and gets nothing new until you update it.
- Everything you saved stays as it is.

## 0.1.3

- The app's AI can list all your employees at once with team, hire date and last working day, without the sample.
- Small links such as Edit have more room to press.

## 0.1.2

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.1

- The Attendance and leave plugin and the Payroll plugin can read your employees: name, team, hire date and last working day. They do not get contacts, notes, leaves, reasons or the sample.

## 0.1.0

- First version. Write a move once and the employee list and the org chart follow on its date: join, change, leave, return, exit and notes.
- AI reads a meeting memo or a chat into moves for you to check, and writes the announcement.
- Look at the org chart and the employee list on any date, paste a list from a spreadsheet, and save everything as `.csv`.
