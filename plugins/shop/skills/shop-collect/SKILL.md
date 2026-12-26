---
name: shop-collect
description: Find products a shop could sell, add them to the Shop plugin's collected products and put the chosen ones in the product pool. Use for sourcing, supplier product pages and "find something like this".
---
# Collecting products

1. Call `shop_finds` and `shop_products` with the main words first. Leave out what is already there.
2. Call `edit_shop_find` with `add` and the `url` of the product's own page. The page is read for you. When it cannot be read, open the page yourself and give the name, the price of one piece, the currency, the minimum quantity and the options, never from memory or from a search result.
3. `supplier` must be a registered supplier: `shop_setup` lists them. When the seller is not there, ask the user, then register it with `edit_shop_supplier`.
4. Report each product with its price, its minimum quantity and the page.
5. Put products in the pool with `keep` only when the user chose them.

- Whether a picture may be used is for a person to decide in Shop. Repeat what the page says about it and add nothing.
- A page that needs a login cannot be read. Give its address and ask for what it says.
