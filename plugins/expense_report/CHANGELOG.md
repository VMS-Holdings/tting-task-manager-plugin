# Changelog

## 0.2.1

- What you are typing no longer lands in another row when the assistant changes the list at the same moment.
- A box you have already saved shows what the assistant changed in it, and no longer puts your earlier text back.

## 0.2.0

- Three widgets for the desktop of tting-os: how much you still have to submit, which reports are waiting for approval, and how much of your daily and monthly limits is left. Press a line to open it here.
- The assistant now reaches everything you keep: receipts waiting for an answer, card activity, rules for shops, cards, report fields and export forms, the order of categories and what the review said. It can also save receipts and attached files, and your categories as CSV.
- The assistant says what is wrong with a value it cannot use instead of leaving it out. What deletes, decides about a report or changes your rules still asks you first.
- When the assistant changes something while you are typing, what you typed stays. If you both changed the same thing, you choose which stays, now also for rules, people, cards, accounts, report fields and export forms.
- Adding a person from outside the company, or only changing someone's name, now works from the assistant.
- Lists and dialogs fit a narrow window, and every row can be opened by the assistant.

## 0.1.1

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.0

- First release. Write expense reports from card statements and receipts, check them against your company's rules, and get the entries for your books.
- Bring in a card statement (Excel, CSV or a copied table). AI finds the columns, and lines you already have are skipped.
- Drop in receipts and AI reads the shop, amount and date. A receipt of a card payment is attached to that payment.
- Set limits, hours, receipts and notes for each category, or paste your expense rules and let AI fill in the settings. You check every change before it applies.
- What breaks a rule or looks odd is marked with the reason. AI review says what to look at and what to ask, and never approves or returns anything by itself.
- Approved reports become balanced debit and credit entries. Save them, or lists you design, as Excel or CSV, and a report with its receipts as PDF.
- When AI does not answer, everything can still be typed in and checked by rules.
- Data stays on this computer. Receipts and the expenses under review are sent to your AI model. Exchange rates and public holidays come from public services, which get only the currency, date and country.
