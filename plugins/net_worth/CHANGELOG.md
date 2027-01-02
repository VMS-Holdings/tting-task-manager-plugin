# Changelog

## 0.2.1

- What you are typing no longer lands in another row when the assistant changes the list at the same moment.
- A box you have already saved shows what the assistant changed in it, and no longer puts your earlier text back.

## 0.2.0

- In tting-os, Net worth has an icon in the Dock, a window of its own and two widgets for the desktop. "Net worth" shows the amount and what it changed by since a record about a month back. "Coming due" shows which deposit or loan ends next, and in how many days. When you hide the amounts, the widget hides them too.
- The app's AI can now read what each item was worth on a past day, list your exchange rates and hide or show the amounts. It also knows the explanation you have on the screen.
- The app's AI now has separate tools for items, records of past days, exchange rates, settings and sample data. If an assistant outside the app sets rates or loads the sample here, it finds that in the new tools.
- The income and spending of your household budget need Household budget 0.1.4 or later.
- Everything you saved stays as it is.

## 0.1.3

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.2

- When the Household budget plugin is installed too, "What changed" also shows the income and spending you wrote there for the same days, and what was left. It never changes your balances or totals. Without that plugin nothing changes.
- The look at why it changed says in one more line whether more came in or went out by your household budget. Only that is sent to the AI model, not the amounts.
- The app's AI can use the same numbers when you ask why your net worth changed.

## 0.1.1

- When the app's AI changes an item while you have it open, the boxes you did not touch take the new values, and saving changes only what you wrote. A box you both changed says so instead of being replaced silently. The same goes for exchange rates.
- When an item you have open is deleted or marked as gone, the panel says so and closes.
- The screen no longer stays empty when the page gets shorter while it is scrolling.

## 0.1.0

- First release. Paste what you copied from your bank and brokerage apps, write it the way you would say it ("bought 10 more shares at 70"), or add a TXT or CSV file. AI splits it into savings, investments, other assets and loans. You check the rows and save them together, and can undo.
- Items you already have are found again and shown with the old value next to the new one. What the AI guessed is marked, numbers that do not match your text are pointed out, and totals and card bills are left out with the reason. When the AI does not answer, simple rules split the text instead, and you can always enter things by hand.
- Your net worth on one screen: assets, loans, what they are made of, and the gain on your investments, by kind or by place. Amounts can be hidden.
- Prices and exchange rates never change by themselves. Each item shows when its value is old, and all values can be updated in one table.
- The trend of your net worth, and what changed between two dates: money you put in or took out, investment prices, exchange rates and the rest, adding up exactly to the difference.
- A look at why it changed: up to three things worth knowing, each with its numbers and the items behind it.
- The app's AI can add, find and update items, record what you bought, sold or paid back, and explain a change in a conversation. Deleting shows a card first.
- Sample data to look around with, removed in one click.
- Items and records are kept on this computer. What you paste is sent to the AI model, with the names of your items, only to sort it, with account numbers and email addresses hidden. For the look at why it changed, only the names and whether they went up or down are sent, not the amounts.
