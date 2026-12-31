# Changelog

## 0.1.4

- In tting-os, Attendance and leave has an icon in the Dock, a window of its own and a widget for the desktop. The widget shows how many things there are to check, how many leave requests wait and how many times are missing. It only counts: no names, leaves or reasons.
- When the app's AI changes or deletes what you have open, the panel shows it, and what you had typed stays. If you both changed the same thing, you are asked before anything is written over.
- When the data cannot be read again, what you were looking at stays on the screen, and it is tried again by itself.
- The app's AI now has separate tools for records, leave, leave adjustments, staff, holidays, checked issues, settings and the sample. It says so when something it sends does not fit instead of leaving it out. An assistant outside the app that used `attendance_leave_edit` finds the same actions in the new tools.
- Employees now come from HR records 0.1.3 or later. The app asks you to agree to the connection again when it updates. With an older one, what was read before stays and the Staff tab says to update.
- Payroll needs version 0.1.5 to read a month from here. An older one keeps what it has read and gets nothing new until you update it.
- Everything you saved stays as it is.

## 0.1.3

- The app's AI can tell what a month came to for each person in minutes and days, with overtime and work on days off day by day, without the sample.

## 0.1.2

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.1

- When the HR records plugin is installed too, the Staff tab shows who is new there and whose hire date or last working day differs. Only what you pick is changed. When a name is here already, you say who it is, once.
- The Payroll plugin can read a month: working time, overtime, work on days off, and days of leave and absence. It does not get reasons, notes, names of leaves, clock times or the sample.

## 0.1.0

- First release. Paste messages or emails from employees and AI finds the clock-in and clock-out times and the leave requests in them. You check each row next to the words it came from, and nothing changes until you apply it. Applying can be undone.
- Copied tables and CSV files are read without AI. Rows that cannot be read stay in the list to fix.
- The month on one screen: a calendar of every employee, and working hours, overtime, lateness, early leaving, absence, missing times and leave for each.
- What needs checking comes together in one list, and most of it can be dealt with right there: fill in a time, approve or reject leave, turn an absence into leave, mark a holiday.
- Annual leave is calculated from the date each employee joined, with what was used, what is left and when it expires. It follows the Korean Labor Standards Act and is for reference: attendance below 80% is not taken into account.
- AI sums up the month, says what to look at first and drafts the message to ask each employee. Messages are only copied, never sent.
- Monthly totals, attendance records and leave requests can be saved as CSV files.
- The app's AI can answer questions, put in records and request leave in a conversation. Approving leave, replacing a time and deleting show a card first.
- Sample data to look around with, removed in one click.
- Everything is kept on this computer. Names and working times go to the AI model only when you have a text read or the month summed up. Leave reasons and notes are not sent for the summary.
