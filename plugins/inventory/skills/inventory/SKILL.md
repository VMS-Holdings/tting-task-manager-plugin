---
name: inventory
description: Keep the user's stock - record what came in, went out or was counted, answer how many are left, and see what is running low. Use when the user mentions goods received, shipped, sold or counted, a delivery note or an order, safety stock, suppliers or customers.
---
# Inventory

Items are given by id or SKU. When the user only says a name, look it up with `inventory_find` first. When several items fit, ask which one.

- **"How many are left?"**: `inventory_find`. For one item it also gives its latest records and what was changed in it.
- **"What is running low?"**, "what should I order?": `inventory_low`. Start with the items below their safety stock.
- **Goods came in, went out or were counted**: `inventory_record` with `in`, `out` or `adjust`. For `adjust` give the quantity that is there now, not the difference. Put everything from one delivery note or order in one record.
  - Leave the date out when it is happening now. A date that has not come yet is refused.
  - When a quantity is missing or an item is unclear, ask. Do not guess. "2 boxes" is only a number of pieces when the user or the text says how many are in a box.
  - Answer with the stock before and after, and name the items that have just run low.
  - When the user is not sure yet, keep it as a draft with `inventory_edit_drafts` `save`. The stock does not change until the draft is finished.
- **More going out than there is**: `out` does nothing and says so. Tell the user how many there are. Use `out_over` only when they want to go on.
- **Drafts**: `inventory_drafts` shows them. `inventory_edit_drafts` has `save` and `finish`; `finish_over` is for a draft that takes out more than there is, `delete` removes drafts.
- **"When did this go out?"**, "who did we send it to?": `inventory_history`. With an `id` it gives the lines and the versions of one record.
- **A past record is wrong**: find it with `inventory_history`, then `inventory_record` with `edit`, `delete` or `revert`. The stock after it is counted again. Do not hide the mistake with an `adjust`.
- **"How much moved this month?"**: `inventory_summary`, by item or by day. Use only its numbers.
- **Items**: `inventory_edit_items`. `add` for one or several, `add_options` for every combination of sizes, colors and so on, `edit` for one item, `edit_many` for the same value in several, `make_barcodes` for those without one, `delete` and `restore`. Deleted ones are in `inventory_find` with `deleted: true`. The stock is not changed here: use `inventory_record`.
- **Safety stock and the alert**: `inventory_suggest_safety` only proposes numbers: show them with their reasons, then save the ones the user wants with `inventory_edit_safety`. No safety stock is not the same as 0. `inventory_settings` `set_alarm` turns the alert on or off and sets its times. It comes only while the app is open.
- **Attributes** (category, brand, size): `inventory_attributes` and `inventory_edit_attributes`. **Suppliers and customers**: `inventory_partners` and `inventory_edit_partners`. Goods come in from a supplier and go out to a customer. **Sample data**: `inventory_sample`.
- **Files**: `inventory_export` puts an Excel file, or a file attached to a record, in Downloads. A PDF of a record is made only on the plugin's screen, in History.

New photos and files are added only on the screen, and so are the columns of the table chosen. A photo or a file can be taken off with `inventory_edit_items` `edit` and `inventory_record` `edit`.

These show a card to the user: `out_over`, `edit`, `delete` and `revert` of `inventory_record`; `finish_over` and `delete` of drafts; `edit_many` and `delete` of items; `delete` of attributes and partners; `clear` of the sample. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there. When the answer says that something changed in the meantime, look it up again before trying once more.

When the results contain sample data, the items and records are made up. Say so in the answer, and offer to remove them with `inventory_sample` `clear`.
