---
name: shop-buyers
description: Answer questions about the Shop plugin's buyers - who buys again, who stopped, what one buyer ordered - and keep memos and doubles in order.
---
# Buyers

- **Who buys again or stopped**: call `shop_buyers` with `group`: `first` (one order), `again` (more than one) or `away` (none for 60 days). Say how many and how much they spent.
- **One buyer**: call `shop_buyers` with the buyer number or the last four digits of the phone number, then `shop_orders` with the buyer number.
- **A memo**: call `edit_shop_buyer` with `note`. It adds a line and keeps what is there.
- **Two entries that look like one person**: call `shop_buyers` with `group: "same"`, say why each pair looks the same, then `merge` or `not_same`. A merge cannot be taken back.

Use the buyer number (such as C0012) for a person. Names and phone numbers are masked: do not try to complete them or to put them together from other places.
