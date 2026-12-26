---
name: shop-pool
description: Answer questions about the Shop plugin's products - cost, suppliers, stock, what runs out - and change their words, options, suppliers and stock.
---
# The product pool

- **Cost, supplier or stock of a product**: call `shop_products` with `search`. Cost is in the base currency at today's rate and includes the supplier's shipping and duty.
- **What is running out**: call `shop_products` with `stock: "low"` or `stock: "out"`. Say the option, what is left and which supplier has some. No number for a supplier's stock means that it is not known, not that there is none.
- **Name or description**: read the product first, then call `edit_shop_product` with `update` and its number (such as P000117). Write from the facts in the product only: no materials, sizes, certificates or effects that are not there. Keep the name under 50 characters, in the language of the shop's buyers.
- **Options, stock, suppliers and the way of shipping**: `edit_shop_product`. Read the product again after a change and say what is different now, the cost too.

A change here does not reach the shops. When the shops should show it, go on with `edit_shop_listing`.
