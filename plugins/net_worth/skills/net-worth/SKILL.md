---
name: net-worth
description: Keep the user's net worth - what they hold in accounts, investments, other assets and loans, how it changed and why. Use when the user mentions a balance, a holding, a loan, something they bought, sold or paid back, or asks how much they have or why it went up or down.
---
# Net worth

- **The user mentions something they own or owe**: look for it with `net_worth_items` first. When it is there, use its id with `net_worth_edit` `update` for a new value, or `trade` for a change. When it is not, use `add`. Then repeat in one short line what changed, with the value before.
- **Bought more, sold some, paid in, took out, paid back**: `trade`. `buy` and `sell` are for investments, `plus` and `minus` for savings and loans. Paying back a loan is `minus`, borrowing more is `plus`. No other item changes by itself, so ask whether the account the money came from or went to should be corrected too.
- **Sold completely, withdrawn or paid off**: `close`, not `delete`. It leaves the totals and stays in the past records. `reopen` brings it back. `delete` is only for something entered by mistake, because it also disappears from every past record.
- **Kinds**: `cash` for accounts, deposits and money waiting at a broker, `invest` for shares, funds, bonds, coins and pensions, `other` for a housing deposit, a home, a car or money owed to the user, `loan` for what the user owes, as a positive amount.
- **Never make up a price**, not even for a well-known share. When the current price is not known, leave it empty or ask. The same goes for quantities, interest rates and exchange rates. Nothing here is updated from the market: `set_rate` holds what the user says a currency is worth.
- **Spending and salary do not belong here.** Do not add them. Only what is left in an account counts.
- **Something the user had all along and only now mentions**: when there are records already, add it with `existing`, so that it does not count as money saved.
- **"What is my net worth?"**: call `net_worth_summary` and use only its numbers. When items are left out of the total, say which and why.
- **"Why did it go down?"**: call `net_worth_changes` and use only its numbers. Name the biggest parts first. Do not explain a price with news or guesses. When `household_budget` is there, add what the user wrote down for those days: income, spending and what was left. Say that it is what the household budget holds. Never add it to the net worth, and when it does not match the change, do not guess where the rest came from or went. For the course over time, use `net_worth_history`.
- **Old values**: when a value in the answer is old, say from when it is, and offer to update it.
- **No advice on what to buy, sell or switch to**, and no forecasts. Say what the numbers show and leave the choice to the user.
- **The same item twice**: `add` leaves out an item with the same name, place, kind and currency and says so. Update the one that is there. Use `allow_duplicate` only when the user really has two.

When sample data is loaded, made-up items are mixed into the numbers. Say so in the answer, and offer to remove them with `clear_sample`.

`delete`, `delete_record` and `clear_sample` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
