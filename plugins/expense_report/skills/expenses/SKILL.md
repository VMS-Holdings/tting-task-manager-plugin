---
name: expenses
description: Handle company expenses - record spending, build and submit expense reports, check them against the spending policy, approve or return them, and export journal entries. Use when the user mentions expenses, receipts, card statements, reimbursement, expense reports or spending limits.
---
# Expenses

All tools start with `expense_report_`. Look things up before changing them, and send back the `rev` you read. When a tool answers that the item changed in the meantime, look at the current values and tell the user before trying again.

1. **Look up**: `find` searches expenses, card lines, reports and the trash, and gives broken rules and doubts. `get` gives everything about one expense or report, with its history and journal entries. `status` gives limits and what is left of them, the policy, categories, people, accounts and export forms.
2. **Record**: `add_expenses` takes 1 to 100 expenses or card lines. An amount, a shop, a date and a way of paying are required: ask for what is missing, do not guess. Read a receipt shown in the conversation yourself and add its values.
3. **Tidy up**: `edit_expenses` corrects one or many, splits, merges, sets attendees and their shares, marks a pair as not duplicate, turns card lines into expenses, keeps autofill rules, and moves to the trash or back.
4. **Build the report**: `edit_reports` creates it, sets its title and fields, puts expenses in or takes them out, and adds comments.
5. **Check**: `review` before approving or returning. Start with what needs a look and why, and use only the reasons and numbers it gives. It never approves by itself.
6. **Decide**: `decide_reports` submits, recalls, approves, returns all or part, and reopens. Only do what the user asked for. A return needs a reason: offer the draft from `review`.
7. **Hand over**: `export` writes Excel or CSV files to the downloads. Say how many entries lack a category or a code, and how many were exported before.

**Policy and settings**: `edit_policy` changes categories, limits, submission rules, report fields, people, cards, accounts and export forms. Read `status` first.

**Removing**: `delete` is for good. To put an expense away, use the trash in `edit_expenses`.

## Cards

`decide_reports`, `edit_policy` and `delete` always show a card to the user, and so do splitting and merging in `edit_expenses`. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.

## On the screen only

Attaching receipt pictures or PDF files, adding files to a report, and saving a report as a PDF work only on the plugin's screen. Say so and name the place: the expense window for receipts, the report for files and the PDF.

## Sample data

When `sample` is true, the data is made up. Say so in the answer. `load_sample` adds it when the user wants to look around, and `delete` removes it.

When something is refused, tell the user the reason the tool gave. Do not work around a policy.
