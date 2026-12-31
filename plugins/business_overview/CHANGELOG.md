# Changelog

## 0.2.0

- In tting-os, Business overview has an icon in the Dock, a window of its own and a widget for the desktop. The widget shows the operating profit of the latest month and how many things need attention. In its smallest size it shows the profit.
- When the app's AI deletes what you have open, its panel closes and says so. If you had typed something, it stays, and you can save it as new.
- When a safety stock was changed elsewhere while you typed one in the table, yours is not saved over it. The table shows both, and Enter saves yours.
- When the data cannot be read again, what you were looking at stays on the screen, and it is tried again by itself.
- The app's AI can now also delete a month, set the date of the receivables and the stock, turn what it found into to-dos and keep your own number next to the one of another plugin.
- The app's AI now has separate tools for amounts, receivables, stock, to-dos, values of other plugins, settings and the sample. It says so when something it sends does not fit instead of leaving it out, and a value it leaves blank no longer empties yours. An assistant outside the app that used `business_overview_edit` finds the same actions in the new tools.
- Sales and receivables now come from Sales ledger 0.1.3 or later, and pay from Payroll 0.1.4 or later. The app asks you to agree to the connection again when it updates. With an older one, what you put in stays and nothing new is offered.
- Everything you saved stays as it is.

## 0.1.4

- The stock of a month now comes from Inventory 0.1.5 or later. The app asks you to agree to the connection again when it updates.

## 0.1.3

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.
- When you change the language of the app, the buttons above the receivables and stock lists change with it right away.

## 0.1.2

- When the Inventory plugin is installed too, the stock of the month is shown here to put in: each product's quantity and its amount at the purchase price. For a past month it is the stock of the last day, not today's.
- Products without a purchase price and those below zero are listed but not added up, and it says how many. Stock you wrote yourself stays until you choose.

## 0.1.1

- When the Sales ledger plugin is installed too, the month's sales and what each customer owes are shown here to put in. When the Payroll plugin is installed too, so is the total pay of a finalized month.
- Nothing goes in until you press Add. When the month already has numbers of your own, you choose which to use, and see what it was and what it becomes. It can be undone.
- Each number says which plugin it came from and what is counted in it. Pay comes as one sum, without names or the number of people.

## 0.1.0

- First release. Paste your profit and loss, purchase, receivables and stock tables, all at once if you like. AI works out which month and what each number is, and only what you check goes in.
- Sales, purchases, receivables, stock, labor and operating profit on one screen, compared with last month, with what needs attention. AI explains why the numbers moved and picks up to three things to fix first.
- Your data stays on this computer. The text you paste, and the month's numbers and customer names when you ask for a look, are sent to the AI model. Sample data to try it with is removed in one click.
