---
name: budget
description: Keep the budgets of an organization's projects - answer how much a project, budget item or funding source can still spend, check a purchase before it is made, and record spending, orders and budget changes. Use when the user asks what is left in a project budget, whether something can be bought from it, or mentions money a project spent, ordered or moved.
---
# Project budgets

A budget belongs to a project, a fiscal year, a budget item and a funding source. What can still be spent = approved budget - spending - what is still open on orders. Never add up or subtract amounts yourself: use the numbers the tools give.

- **"How much is left?"**: `project_budget_status`. Start with what can still be spent, then name the cells that are short. Changes waiting for approval are not in the number: mention them apart.
- **"Can we buy this?"**: `project_budget_check` with the cell and the amount, before anything is added. When it is short, say by how much and offer the items it suggests moving money from.
- **Looking something up**: `project_budget_spends`, `project_budget_orders`, `project_budget_changes`, `project_budget_budgets`, `project_budget_projects`, `project_budget_accounts` (budget items) and `project_budget_funds` (funding sources). Also use them to get the id and `rev` before any edit, and the names of projects, items and sources. When two could be meant, ask which.
- **Recording**: `add` of `project_budget_edit_spend`, `project_budget_edit_order` or `project_budget_edit_change`. Ask for a missing amount, project, item or source, do not guess it. A payment for an order must be linked to that order, or the money is counted twice. Money given back is a refund, not a negative amount. Then say in one line what was added and what is left.
- **Correcting**: `update` of the same tools. When it says the `rev` is old, find the entry again and show what changed before trying once more. `project_budget_undo` takes back what was just added or corrected.
- **Orders**: `project_budget_edit_order` with `close` when nothing more will be paid, `cancel` only when nothing was paid.
- **A file for a report**: `project_budget_export`.

**When there is not enough left**, `project_budget_edit_spend` and `project_budget_edit_order` save nothing and answer how much is missing. Tell the user that first. Call it again with `allow_over: true` only after the user says to record it anyway.

**Budget changes** always go in as waiting, even when the user says they are approved. Say so, then use `approve` of `project_budget_edit_change` with the approval date if the user wants it approved. Use a change, not `project_budget_edit_budget`, once a budget is in use.

`set` of `project_budget_edit_budget`, `approve`, `unapprove`, every `delete` and `clear` of `project_budget_sample` show the user a card. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.

When the answer is about sample data, say that it is made up. Offer `clear` of `project_budget_sample` to remove it.
