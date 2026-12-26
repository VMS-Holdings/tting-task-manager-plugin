---
name: shop-sell
description: Do the day's work of the Shop plugin - orders, purchase orders, tracking numbers, listings and prices - and answer questions about them and about profit.
---
# Selling

- **What to do today**: call `shop_today`, then the lists behind the numbers that are not zero: `shop_orders` with `step` `"link"`, `"buy"` or `"ship"`, `shop_listings` with `state` `"check"` or `"halt"`, `shop_inquiries`. Say how many there are, the oldest first, and offer to do the next one.
- **One order**: call `shop_orders` with the order number, the product, the buyer number or the tracking number. Set `from` when it is older than 30 days.
- **Profit**: call `shop_orders` for the days asked and add up the profit of the lines. Leave out canceled lines, and say how many lines have no known cost.
- **A line in step `link`**: find the option with `shop_products`, then `edit_shop_order` with `link`. When two options fit, ask which.
- **Buying**: call `shop_buys` with `state: "buy"`, then `edit_shop_buy` with `buy`. It makes the order sheets and says where they are. The user sends them to the suppliers.
- **Tracking numbers**: call `shop_orders` with `step: "ship"`, then `edit_shop_order` with `send_track`. Take the numbers from the user or from what is written, never make one up. Courier names are in `shop_setup`.
- **Prices**: call `shop_listings`. Compare the price with the calculated one and with the profit per piece, and show the sum behind a price you suggest. Change it with `edit_shop_listing` and `price`.

What reaches a shop, a supplier or a buyer shows a card first. The card is the question: do not ask the same thing in the conversation, and do only what the user asked for. When the user says no, stop there.

A shop that is not joined by API takes files. Say the name of each file in `saved_files` and where it has to be uploaded.
