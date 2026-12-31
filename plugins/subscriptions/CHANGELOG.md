# Changelog

## 0.1.6

- What you are typing no longer lands in another row when the assistant changes the list at the same moment.
- A box you have already saved shows what the assistant changed in it, and no longer puts your earlier text back.

## 0.1.5

- In tting-os, Subscriptions has an icon in the Dock, a window of its own and two widgets for the desktop. "Subscriptions a month" shows what goes out a month, and what is due within 7 days. "Next payments" shows what is charged next, when and how much, and marks the ones you decided to cancel. Press one to open the plugin.
- What the app's AI changes shows on the open screen at once, also while you edit a subscription or the exchange rates. What you typed stays, the other fields follow, and you are told when both changed the same field.
- The app's AI can now read your exchange rates and which one is missing, and note the day you cancelled something. It says so when something it sends does not fit instead of leaving it out.
- The app's AI now has separate tools for subscriptions, exchange rates, the main currency and the sample. If an assistant outside the app sets a rate or loads the sample here, it finds that in the new tools. It can no longer change the main currency, since that removes your exchange rates and needs your yes in the app.
- Calendar needs version 0.2.0 or later, and Household budget 0.1.5 or later, to show the payments kept here.
- Everything you saved stays as it is.

## 0.1.4

- The app's AI can list the payments of any one month by day, at the price each subscription has today and with the made-up sample left out.

## 0.1.3

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.2

- Other plugins can read one month's payments with name, day and amount, when they ask for it at installation. Household budget is the first. They cannot change anything.

## 0.1.1

- Says in its manifest what other plugins, such as Calendar, may read from it. Nothing changes on the screen.

## 0.1.0

- First release. Paste a card statement or receipt emails, or add a TXT or CSV file, and AI picks out only the payments that come round again, with the amount, how often and the next payment day. You check the rows and save them together, and can undo. What the AI guessed is marked, and when it does not answer, simple rules look instead.
- What you pay a month and a year, what goes out in the next 7 and 30 days and over the next 12 months, and each category's share. Free trials and prices that went up are marked, and payments in another currency count at the rate you enter.
- A look at what to cancel: subscriptions that do the same job, trials about to turn paid and yearly payments coming up, each with what a year would save. You decide, and the money saved adds up. Nothing is canceled for you at the service itself.
- The app tells you before a payment while it is open, and its AI can add, find and correct subscriptions in a conversation. Deleting shows a card first.
- Subscriptions are kept on this computer. What you paste is sent to the AI model only to find them, with card numbers and email addresses hidden. A look at what to cancel sends their names, notes and categories.
