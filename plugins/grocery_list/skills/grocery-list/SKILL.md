---
name: grocery-list
description: Keep the user's grocery list - add what to buy, turn a dish into its ingredients, mark what was bought, answer what is running out. Use when the user mentions something to buy, a dish they want to cook, something they bought or ran out of.
---
# Grocery list

- **Something to buy** ("we need milk"): call `grocery_list_edit` with `add` and `items` (`name`, and `qty`, `note`, `mark` when the user said them), then repeat in one short line what was added. Leave `aisle` out unless the user named one: the plugin picks it. The answer tells new items from ones whose amount was raised; say the amount before and after.
- **Marks**: `must` for urgent or run out, `maybe` for "if it is on sale", with the condition in `note`.
- **A dish or a recipe** ("curry tonight"): `add` its ingredients with the dish in `dish`. For a recipe use only the ingredients written in it. Leave out what the user has at home, and seasonings most homes have; ask about those in the same line instead ("You have salt and soy sauce, right?").
- **Something bought** ("got the milk and eggs, no tofu"): `buy` only what was bought and leave the rest on the list. Use `ids` from `grocery_list_view`, or `items` with `name` and `qty`; an item that is not on the list is recorded as bought today. `all` only when the user bought everything. `unbuy` with `ids` puts bought items back.
- **"What is running out?"**: call `grocery_list_view` and answer only from its values. Never make up a date or an interval. With `name` it also gives the days that item was bought. An item bought on fewer than three days has no interval yet; say so.
- **Reminders to buy again**: `refill` with `name` and `how`: `later` when the user still has some, `never` to stop suggesting it, `on` to suggest it again.
- **Correcting**: `update` with `id` and `set` for one item, or `moves` (`id`, `aisle`) to put several in other aisles. Take ids from `grocery_list_view` first.
- **Aisles**: `aisles` with one of `add`, `rename` or `order` (every aisle id, in the new order). There is one list; for another store, add an aisle with its name.
- **Clearing**: `remove` takes items off the list without buying them. `hide_bought` empties the bought section and keeps the record. `forget` erases the record of one item for good. `delete_aisle` takes `aisle`, or `reset` for the first aisles.
- **Sample data**: `load_sample` works only while there is nothing on the list and nothing bought. When the view says sample items are in, say so in the answer, and offer `clear_sample`.

It cannot order or pay for anything. Say so when asked. Prices are not kept either: say so, and do not put them in `note`.

`remove`, `forget`, `delete_aisle` and `clear_sample` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
