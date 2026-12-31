---
name: subscriptions
description: Keep the user's subscriptions and other recurring payments - add them, answer what they cost a month and what is due next, keep track of what to cancel. Use when the user mentions a subscription, membership, free trial, rent, insurance or any payment that comes round again.
---
# Subscriptions

- **A subscription or recurring payment the user mentions**: take the name, amount, how often (`every` and `unit`) and next payment day, call `subscriptions_edit` with `add`, then repeat in one short line what was added. When the amount is missing, ask for it. When the day is missing, leave `next_payment` out, add it anyway, and ask the user to tell you the day.
- **Free trials**: `trial` true, with the first day that costs money as `next_payment`. **Something that will not renew**: `autorenew` false, with its last day as `next_payment`.
- **A pasted statement or email**: add only what comes round again. Several months of the same payment are one subscription, at the latest amount.
- **Money spent once** does not belong here. Do not add it.
- **Already there**: `add` leaves out a subscription with the same name and currency and says so. Use `allow_duplicate` only when the user says it is another one.
- **"How much do I spend on subscriptions?"**: call `subscriptions_overview` and use only its numbers. Start with the month and the year, then what is due next. When subscriptions are left out because there is no exchange rate, say so.
- **Correcting or removing**: find it with `subscriptions_list` first, then use its id with `update` or `delete` of `subscriptions_edit`.
- **How much they use it** (`usage`): write it down only when the user said it. Never guess it.
- **"What could I cancel?"**: use the facts and overlaps in `subscriptions_overview`. Show what a year would save and let the user decide.
- **Deciding**: use `decide` of `subscriptions_edit` with `to_cancel` only when the user says they will cancel, and with `cancelled` only when they say they did. Always add that this changes only the list here: the user has to cancel at the service itself. For something they canceled, use `cancelled` and not `delete`, so the money saved stays. When they say which day they canceled, give it as `cancelled_on`.
- **Exchange rates and cancellation addresses**: never make them up. `subscriptions_rates` shows which rate is missing. Use `subscriptions_edit_rate` and `url` only with what the user gave you, and ask when it is missing.
- **Another main currency**: `subscriptions_settings` with `set_currency`. It removes the exchange rates, so ask for the new ones afterwards.

When made-up sample subscriptions are mixed into the numbers, say so in the answer, and offer to remove them with `clear` of `subscriptions_sample`.

`delete`, `clear` and `set_currency` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
