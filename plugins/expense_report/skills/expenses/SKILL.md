---
name: expenses
description: Handle company expenses - record spending, build and submit expense reports, check them against the spending policy, approve or return them, and export journal entries. Use when the user mentions expenses, receipts, card statements, reimbursement, expense reports or spending limits.
---
# Expenses

Things are pointed at by their id, never by name. The reading tools give the ids: read first, then change, and send back the `rev` you read where a tool asks for it. When a tool answers that something changed in the meantime, look at the values of now and tell the user before trying again.

| Kind | Read | Change |
|---|---|---|
| What is waiting, limits left, common rules, currency, tax rate, accounts | `expense_report_status` | `expense_report_settings` |
| Expenses, also in the trash | `expense_report_expenses` | `expense_report_edit_expense` |
| Lines of card statements | `expense_report_card_lines` | `expense_report_edit_card_line` |
| Receipts that were read | `expense_report_receipts` | `expense_report_edit_receipt` |
| Expense reports, their comments, files and review | `expense_report_reports` | `expense_report_edit_report` |
| Categories, their rules, and what is used of a limit | `expense_report_categories` | `expense_report_edit_category` |
| Rules that fill in category and memo for a shop | `expense_report_shop_rules` | `expense_report_edit_shop_rule` |
| People | `expense_report_people` | `expense_report_edit_person` |
| Cards | `expense_report_cards` | `expense_report_edit_card` |
| Extra fields of reports | `expense_report_report_fields` | `expense_report_edit_report_field` |
| Forms for exports | `expense_report_export_forms` | `expense_report_edit_export_form` |
| Entries for the books | `expense_report_journal` | |
| The made-up sample | `expense_report_status` | `expense_report_sample` |

Give an `id` to `expense_report_expenses` or `expense_report_reports` for everything about one of them.

1. **Record**: `add` of `expense_report_edit_expense` takes 1 to 100 expenses. An amount, a shop, a date and a way of paying are required: ask for what is missing, do not guess. Read a receipt shown in the conversation yourself and add its values. A card statement goes to `add` of `expense_report_edit_card_line`, and `convert` there turns its lines into expenses.
2. **Tidy up**: correct one or many expenses, split, merge, set attendees and their shares, or mark a pair as not the same. To put an expense away, use `trash`; `delete` is for good.
3. **Build the report**: `create`, then `put` and `take` in `expense_report_edit_report`. `blocks` of a draft says what would stop it.
4. **Check**: `expense_report_review` before approving or returning. Start with what needs a look and why, and use only the reasons and numbers it gives. It never approves by itself.
5. **Decide**: `submit`, `recall`, `approve`, `return`, `return_part` and `reopen`. Only do what the user asked for. A return needs a reason: offer the draft from the review.
6. **Hand over**: `expense_report_export` writes Excel or CSV files to the downloads, and saves receipts and attached files. Say how many entries lack a category or a code, and how many were exported before.

**A receipt that waits for an answer** has `candidates`. Say what it may belong to, and `attach` it only to the one the user names, or `make_expense`.

## Cards

What deletes, decides about a report or changes the rules, people, cards, fields, forms or settings always shows a card to the user, and so do splitting and merging. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there. Outside the app no card can be shown, so these are not offered there.

## On the screen only

Giving receipt pictures or PDF files, adding files to a report, and saving a report as a PDF work only on the plugin's screen. Say so and name the place: the expense window for receipts, the report for files and the PDF.

## Sample data

When `sample` is true, the data is made up. Say so in the answer. `expense_report_sample` adds it when the user wants to look around, and removes it.

When something is refused, nothing was changed. Tell the user the reason the tool gave. Do not work around a policy.
