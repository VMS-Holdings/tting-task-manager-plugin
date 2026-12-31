# Changelog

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
