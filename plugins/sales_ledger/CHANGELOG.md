# Changelog

## 0.1.4

- In tting-os, Sales ledger has an icon in the Dock, a window of its own and a widget for the desktop. The widget shows what customers owe in all, how much of it is past due and how many of them are late. In its smallest size it shows only what they owe. It never shows a customer's name.
- What the app's AI changes shows on the open screen at once, also under an open window. What you are typing stays. When a sale, payment, customer or item you have open is deleted, its window closes and says so.
- Saving a window sends only what you changed, so what the AI changed next to it stays. When both of you changed the same thing, the screen says so before yours is saved.
- When the data cannot be read again, what you were looking at stays on the screen with a line that says so, and it is tried again by itself.
- When you or the AI change a message to a late customer while new ones are being written, the late answer no longer replaces it. The app's AI asks you before it writes over messages you changed.
- The app's AI now has separate tools for sales, payments, customers, items, settings, messages and the sample. It says so when something it sends does not fit instead of leaving it out. An assistant outside the app that used `sales_ledger_edit` finds the same actions in the new tools.
- The app's AI is told when more than 20 customers are late, or when an item has more past prices than it was given.
- Business overview, Customer management, Co-op Disclosure and Social Enterprise Report need their new versions to get sales and receivables from here.
- Everything you saved stays as it is.

## 0.1.3

- The app's AI can tell a month's sales without tax as one sum, and what each customer owed at the end of a past day, without the sample.

## 0.1.2

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.1

- The Business overview plugin can ask for a month's sales without tax, as one sum, and for what each customer owed on a day. Items, single sales, payments and contacts are not given, and neither is the sample.

## 0.1.0

- First release. Paste order messages and deposit alerts, or pick a TXT or CSV file. AI finds the sales and the payments in them and matches your customers and items. You check the draft and put it in the ledger in one step, and can undo.
- Prices come from the last sale to that customer, or from the item's own price and the customer's discount. Amounts and tax are worked out by the ledger, not by AI. What needs a decision is marked, what is there already is left out, and the lines that were not used are listed.
- A statement for every sale, with tax, the balance before and after, and your account. Save it as a file to print, copy it as text for a messenger, or put several sales on one sheet.
- What each customer owes, what is past due and for how long, which sales are still unpaid, and the ledger by date. Refunds, returns, money paid in advance and credit limits are taken into account.
- For customers who are late, AI suggests whom to contact first and writes a message. You change it and copy it: nothing is sent. When AI does not answer, a fixed text is there instead.
- Sales by customer, item, day or month, with a second level inside, compared with the period before.
- Sales, receivables, ledgers and reports can be saved as CSV.
- The app's AI can look things up, enter sales and payments, make statements and write reminders in a conversation. Changing or deleting what is in the ledger shows a card first.
- Sample data to look around with, removed in one click.
- The ledger is kept on this computer. To read a text, that text is sent to the AI model with the names of your customers and items and the names they pay under. For reminders, your company name and the names, balances, unpaid sales and last payment of the customers who are late are sent.
