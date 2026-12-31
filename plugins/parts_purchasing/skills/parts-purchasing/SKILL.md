---
name: parts-purchasing
description: Buy spare parts and stores for ships - find what is short, ask for it, compare supplier quotes, order and receive. Use when the user mentions parts a ship needs, a purchase request, a supplier's quote, a purchase order or a delivery.
---
# Ship parts purchasing

Work in this order, and start where the user already is. Read with the reading tool before changing anything with its `parts_purchasing_edit_*` partner, and use the ids it returned.

1. **What is short**: `parts_purchasing_stock` gives the shortage and the quantity to fill, ship by ship. Make the purchase request from it with `parts_purchasing_edit_request`, action `create_from_low`. What is already asked for or on the way is not asked for again.
   - A request the ship sent as text: `parts_purchasing_read_text` returns values to fill in and saves nothing. Show them, ask about what is unsure or missing, then save with action `create`.
2. **Approval**: `submit` the request, and `approve` it only when the user says to, with the name they give.
3. **Quotes**: `parts_purchasing_edit_quote_request` makes the quote request for one or more suppliers. `parts_purchasing_write_letter` writes the mail. The user sends it from their own mail, so use `mark_sent` only after they say they did.
4. **Answers**: read a supplier's quote with `parts_purchasing_read_text`, show the values, then enter them with `parts_purchasing_edit_quote`, action `save`. Leave a number empty when the text does not have it.
5. **Compare**: `parts_purchasing_quotes` gives the comparison and the ranking. Use only its numbers. Say the total of each supplier, the missing lines, who is late for the needed day, and what splitting saves or costs. Freight of a split order has to be confirmed with the supplier.
6. **Order**: `parts_purchasing_edit_order`, action `create_from_quotes`, makes one draft for each supplier picked. Write the order mail with `parts_purchasing_write_letter`; `parts_purchasing_export` puts the order sheet in Downloads. Use `mark_sent` only after the user sent it, then note the supplier's answer with `answer`.
7. **Receive**: `parts_purchasing_edit_delivery`, action `record`, writes down what arrived, damaged and missing. `confirm` adds to the ship's stock: do it only with the quantities the user counted.

- A card shown to the user is the question: do not ask the same thing in the conversation. When they say no, stop there.
- When a tool says the document changed, show the current values and ask before writing again.
- Say "purchase request" (in Korean «구매 요청», never «청구»).
- When the numbers include sample data, say so. Invoices and payments are not handled here.
