---
name: budget
description: Keep the budgets of an organization's projects - answer how much a project, budget item or funding source can still spend, check a purchase before it is made, and record spending, orders and budget changes. Use when the user asks what is left in a project budget, whether something can be bought from it, or mentions money a project spent, ordered or moved.
---
# Project budgets

A budget belongs to a project, a fiscal year, a budget item and a funding source. What can still be spent = approved budget - spending - what is still open on orders. Never add up or subtract amounts yourself: use the numbers the tools give.

- **"How much is left?"**: `project_budget_status`. Start with what can still be spent, then name the cells that are short. Changes waiting for approval are not in the number: mention them apart.
- **"Can we buy this?"**: `project_budget_check` with the cell and the amount, before anything is added. When it is short, say by how much and offer the items it suggests moving money from.
- **Looking something up**: `project_budget_find`. Also use it to get the id and `rev` before any edit, and the names of projects, items and sources. When two could be meant, ask which.
- **Recording**: `project_budget_add`. Ask for a missing amount, project, item or source, do not guess it. A payment for an order must be linked to that order, or the money is counted twice. Money given back is a refund, not a negative amount. Then say in one line what was added and what is left.
- **Correcting**: `project_budget_edit` with `update`. When it says the `rev` is old, find the entry again and show what changed before trying once more. `undo` takes back what was just added or corrected.
- **Orders**: `close_order` when nothing more will be paid, `cancel_order` only when nothing was paid.
- **A file for a report**: `export`.

**When there is not enough left**, `project_budget_add` saves nothing and answers how much is missing. Tell the user that first. Call it again with `allow_over: true` only after the user says to record it anyway.

**Budget changes** always go in as waiting, even when the user says they are approved. Say so, then use `approve` with the approval date if the user wants it approved. Use a change, not `set_budget`, once a budget is in use.

`set_budget`, `approve`, `unapprove`, `delete` and `clear_sample` show the user a card. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.

When the answer is about sample data, say that it is made up. Offer `clear_sample` to remove it.
