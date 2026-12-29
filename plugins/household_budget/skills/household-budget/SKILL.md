---
name: household-budget
description: Keep the user's household budget - write down what they spent or earned, answer how the month is going, set budgets. Use when the user mentions money they spent, received or want to limit.
---
# Household budget

- **Spending or income the user mentions**: split it into entries and call `household_budget_edit` with `add`, then repeat in one short line what was added. When an amount is missing, ask for it. Leave `method` out unless the user said how they paid.
- **Money moved between the user's own accounts** is not an entry. Do not add it.
- **Paying a credit card bill** is not an entry either: what was bought with the card was spent when it was bought. Say so, and add it only when the user still wants it.
- **Money given back** (a refund, a canceled payment, friends paying their share) is an expense below zero, in the category of what was paid.
- **"How is this month?"**: call `household_budget_month` and use only its numbers. Start with what is left of the budget, or with the spending when there is no budget, then one or two of the `facts`.
- **Finding, correcting or removing entries**: find them with `household_budget_entries` first, then use their ids with `update` or `delete`.
- **Budgets**: `set_budget` holds for every month. Say what it was before.

When `sample` is true, made-up entries are mixed into the numbers. Say so in the answer, and offer to remove them with `clear_sample`.

`delete`, `remove_budget` and `clear_sample` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
