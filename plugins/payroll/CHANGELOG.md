# Changelog

## 0.1.5

- In tting-os, Payroll has an icon in the Dock, a window of its own and a widget for the desktop. The widget shows the latest month, how many things are left to check and the pay date. It never shows an amount or a name.
- What the app's AI changes shows on the open screen at once, also under an open window. What you are typing stays. When a payroll, person, item or pay terms you have open is deleted, the screen says so, and it waits for you to choose another instead of moving to one by itself.
- When the data cannot be read again, what you were looking at stays on the screen with a line that says so.
- Saving a person, a note or the words for approval sends only what you changed, so what the AI changed next to it stays.
- When you or the AI change the rows to check or the words for approval while new ones are being written, the late answer no longer replaces them.
- The app's AI now has separate tools for items, insurance rates, settings and the sample. It can also apply, clear or take back the rows that wait on the screen, after you agree, and change the order of the items.
- The app's AI says so when something it sends does not fit instead of leaving it out. An item that has the same name in another language is no longer added twice.
- Attendance and leave and HR records are asked through their new tools. When one of them is too old for that, the last thing it said stays, and you are asked to update it.
- Business overview needs its new version to get the pay of a month.
- Everything you saved stays as it is.

## 0.1.4

- The app's AI can tell the gross pay of a finalized month as one sum, without the sample. When the month is not finalized or only one person was paid, it gets the reason and no amount this way.

## 0.1.3

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.2

- The Business overview plugin can ask for the gross pay of a finalized month as one sum. Names, one person's pay and the number of people are not given. A month that is not finalized, or in which only one person was paid, is not given either.

## 0.1.1

- When the HR records plugin is installed too, the Staff tab shows who is new there and whose department, hire date or last working day differs. Only what you pick is changed. When a name is here already, you say who it is, once.
- When the Attendance and leave plugin is installed too, you can bring its overtime and work on days off into the month as rows to check. Leave, absence and days with night work are shown next to them, but not entered.
- Pay amounts are not given to either plugin, and a finalized payroll stays as it is.

## 0.1.0

- First release. Turn your employee list into this month's payroll: earnings, deductions and net pay for each person, calculated again as you type. It follows Korean rules only: the four social insurances and income tax, in won.
- Paste a group chat or an email about overtime, holiday work, bonuses and deductions, and AI finds what belongs in this month. You check each row next to the words it came from, and nothing changes until you apply it. Applying can be undone. When a number is missing, the row waits for you to fill it in.
- Copied tables and CSV files, for working hours and for the employee list, are read without AI.
- AI never calculates an amount. Click any amount to see the formula, where the numbers came from and what it was last month.
- What needs checking comes together in one list: missing hours, big changes, pay below the minimum wage, people who joined or left mid-month.
- Before you pay, AI explains what changed since last month and drafts the note for approval. It is only copied, never sent.
- Payslips show how each amount was calculated. Save them as files to print, or copy one as text. The payroll and the employee list can be saved as CSV files.
- Close a month to lock it, and start the next one from the same people. Items, multipliers and insurance rates can be changed.
- The app's AI can answer questions about the payroll, put in hours and prepare the next month in a conversation. Changes to pay show a card first.
- Sample data to look around with, removed in one click.
- Amounts are for reference: the insurance bodies' notices are what counts. Nothing is transferred, filed or emailed.
- Everything is kept in the plugin's own storage on this computer. When you have a text read, the text and the employees' names, departments and job titles go to the AI model, without pay amounts. For the note before paying, the amounts go with the names hidden.
