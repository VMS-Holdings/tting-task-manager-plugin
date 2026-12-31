---
name: savings_goals
description: Keep the user's savings goals - add what they are saving for, split money that came in over the goals, answer what each goal needs this month, and move dates when the money is not enough. Use when the user mentions saving up for something, an emergency fund, money set aside, or whether they will reach a savings goal in time.
---
# Savings goals

This is a plan on paper: it writes down what the money the user set aside is for. No money moves in a real bank account. Say so whenever you save a split, a move, spending or money taken out.

- **Before moving money or changing a goal**: call `savings_goals_overview` first, and use its ids and amounts.
- **Numbers**: use only the ones the tools give. Never work out a monthly amount, a date or a total yourself.
- **Something new to save for**: call `savings_goals_edit` with `add`, then repeat in one short line what was added and what it needs a month. When the amount is missing, ask for it and do not guess a price. When no date was said, add it without one. When a goal with the same name is there, `add` adds nothing and says so: use `allow_duplicate` only when the user says it is another one.
- **Everyday spending and money already spent** do not belong here. Do not add them. Money spent out of a goal is different: write it down with `savings_goals_edit_money`.
- **"Money came in"**: call `savings_goals_plan` with `split` and tell the user how it would be divided. Save it with `savings_goals_edit_money` `move` only after they agree. `split` alone saves nothing.
- **Moving money between goals, spending from a goal, taking money out**: `savings_goals_edit_money` with `move`. When there is not enough, say how much is there and let the user choose.
- **Not enough a month**: ask which goals must stay on time, or take the order from what the user already said. Call `savings_goals_plan` with `replan`, giving the goals to keep and the others in the order they can wait. Show each date or monthly amount before and after, and save with `savings_goals_edit` `update` only after the user agrees. When it is still short, say by how much.
- **What they can save a month**: `savings_goals_settings` with `set_capacity`, only with an amount the user gave.
- **Correcting a goal, skipping this month, changing the order**: `savings_goals_edit` with `update`. Say what it was before.
- **A goal that is used up or no longer needed**: `end`, not `delete`. What is left in it goes back to the money not yet split. `reopen` brings the goal back with nothing in it. Use `delete` only when the user asks to delete it.
- **"What happened to my money?"**: `savings_goals_history`. To take one record back, use `savings_goals_edit_money` `cancel`. A change just made is taken back with `savings_goals_undo` and the word it returned.
- **Investments and loans**: never recommend them, or any financial product, as a way to reach a goal.

When made-up sample goals are mixed into the numbers, say so in the answer, and offer to remove them with `savings_goals_sample` `clear`. `savings_goals_sample` `load` and `savings_goals_settings` `set_currency` work only while there are no goals and no records.

`delete` of goals, `cancel` of a record and `clear` of the sample show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
