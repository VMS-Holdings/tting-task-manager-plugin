---
name: purchase
description: Work with the Purchase Management plugin - find what is running short and how much to order, write and confirm purchase orders, take in deliveries, enter vendor bills and payments, and tell what is owed to which vendor and when.
---
# Purchasing

All tools begin with `purchase_management_`. Quantities, prices and amounts are in the usual units (2.5 kg, 1720, 134915.00), rates in percent, days as YYYY-MM-DD. Records with `sample: true` are made up: say so.

- **What to order**: `short_items` lists what falls under its lowest stock, with the quantity to order. `edit_order` with `order_short` puts them into one draft for each vendor. It never confirms them. For one vendor and a number of days, ask `suggest` and put the quantities in with `edit_order` `put_suggested`. When it says that nothing was used, the use has to be written first: `edit_stock` with `use`.
- **A request in words** ("20 bags of beans by Friday"): find the item with `items` and the vendor with `vendors`, then `edit_order` `create`. When two items fit, ask which one. Do not make a new item for a name that is only spelled differently.
- **Confirming**: `edit_order` with `confirm`. An order over the approval amount goes to `approval`; `approve` shows the user a card. The plugin sends no mail: `orders` gives the words of the mail, `save_file` the PDF. After the user or you have sent it, call `send` to mark it.
- **A delivery**: find it with `receipts`, set what came with `edit_receipt` `change`, then `complete`. What is missing goes into a new receipt; tell its number. Use `complete_and_close` only when the user says that the rest will not come.
- **A bill**: `edit_bill` `create` from the orders it belongs to, compare the quantities and prices with the paper, and tell every difference before `post`. A bill in a text or mail goes through `read_text` first, which saves nothing until `edit_reading` `save`.
- **Payments**: `edit_payment` `add` only writes down what was paid. No money is sent; say so.
- **What is owed**: `owed` for a day, by vendor and by how late. Drafts are not in it: tell when there are some.
- **Taking back**: prefer `cancel`, `reopen`, `change` and `hide` to deleting. What cannot be taken back shows the user a card: do not ask the same thing in the conversation, and stop when the user says no.
