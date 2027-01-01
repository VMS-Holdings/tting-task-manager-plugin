---
name: sales-ledger
description: Keep the sales ledger of the user's business - enter what was sold and what was paid, make statements, answer who still owes money and how much was sold. Use when the user mentions an order, a delivery on credit, a deposit from a customer, a statement of a sale, an unpaid or late customer, or sales by customer, item or month.
---
# Sales ledger

- **An order or a sale the user mentions or pastes**: call `sales_ledger_edit_sale` with `add_sales`. Take only what someone clearly orders: not a question, a quote request or an order taken back. When the text changes a quantity later, the last word counts. Then say in one short line per sale what went in: the customer, the total with tax and the balance after.
- **Prices**: leave the price out unless the user or the text gives it. The ledger fills in the last price for that customer, or the item's own price with the customer's discount. Never make one up or work one out. When the ledger has none, ask.
- **"The same as last time"**: send `same_as_last` instead of copying the lines yourself, with only what differs in `lines`.
- **Money that came in**: `sales_ledger_edit_payment` with `add_payments`. Only money that has arrived counts: not "I will pay tomorrow", not a withdrawal, not a bank balance. The name on a deposit can differ from the customer's: send it as `payer`, and the ledger finds the customer who pays under that name. Money given back to a customer is a payment below zero, and rounding off the last few coins is the method `adjust`.
- **A pasted text with both**: enter the payments first, then the sales, so that the limit is checked against what is really owed. At the end, name the lines you did not use.
- **Which customer or item**: when a name fits several, the tool answers with the candidates. Ask the user, do not pick. Send `new_customer` or `new_item` only after the user says it is a new one.
- **Over the limit**: `add_sales` keeps nothing and says by how much. Tell the user, and send `allow_over` only after they say so.
- **Already there**: a payment with the same customer, day and amount is left out and named in `already_there`. Ask whether it is another one before you send `allow_duplicate`. A sale that was there already is added all the same and marked `same_one_was_there`: tell the user.
- **Goods that came back**: `return_sale` of `sales_ledger_edit_sale` with the sale's number, not a changed or deleted sale. Leave the lines out to take all of it back.
- **"Who owes me money?"**: `sales_ledger_receivables`. Start with what is past due, how many days and which sale, then the rest. Money paid in advance is not taken off what others owe. For one customer day by day, use `sales_ledger_ledger`.
- **"Who should I remind, and how?"**: `sales_ledger_chase`. It gives the order, the reason and a message for each late customer. Show the messages and say that nothing was sent: the user sends them. Send `rewrite` only when the user wants new ones. When they changed one, it is refused: `rewrite_messages` of `sales_ledger_edit_message` drops what they changed.
- **"How much did I sell?"**: `sales_ledger_report`. Sales are without tax, what is owed is with tax: say which one a number is. Use its comparison with the period before, and do not explain a change with guesses.
- **A statement for a customer**: `sales_ledger_document`. Give the text to paste, and send `save` when the user wants to print it. Several sales on one sheet have to be of the same customer.
- **Finding something**: `sales_ledger_sales` for sales, `sales_ledger_book` for customers, items, past prices and settings. Look up the number or id before you correct or delete.
- **Only the tools' numbers**: do not add up, convert or round them yourself.
- **Not here**: tax invoices to the tax office, stock, purchases and wages. Say that the ledger does not do them.

When sample data is loaded, made-up customers are mixed into the numbers. Say so in the answer, and offer to remove them with `clear_sample` of `sales_ledger_sample`. It also removes what the user entered for those customers.

Correcting or deleting a sale or a payment, `set_opening`, `delete_customers`, `delete_items`, `clear_values`, `save_settings`, `rewrite_messages` and `clear_sample` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
