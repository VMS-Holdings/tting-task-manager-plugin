---
name: shop-inquiries
description: Go through the inquiries of the Shop plugin, write replies from the order, the product and the stock, and send them once the user approves.
---
# Inquiries

1. Call `shop_inquiries`. It gives the ones that wait for an answer, with the conversation, the order and the draft there is.
2. For an inquiry about an order, call `shop_orders` with its order number. For a product, call `shop_products`.
3. Write the reply with `edit_shop_inquiry` and `draft`, in the buyer's language, in two to four sentences: answer the question first, then what happens next.
4. When the user asks to send it, call `send`. The card shows the whole reply, so do not ask again in the conversation.

- Promise only what the data shows. No delivery day, refund or exchange that a person has not decided. When one is needed, say so to the user instead of writing it.
- Do not replace a draft that a person wrote (`draft_by` is `hand`). Show your text in the conversation instead.
- `tried` means that nobody knows whether an answer arrived. Say so, and send it `again` only when the user looked and it is not there.
- When the user answered somewhere else, close it with `finish`.
