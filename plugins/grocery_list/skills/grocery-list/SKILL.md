---
name: grocery-list
description: Keep the user's grocery list - add what to buy, turn a dish into its ingredients, mark what was bought, answer what is running out. Use when the user mentions something to buy, a dish they want to cook, something they bought or ran out of.
---
# Grocery list

| About | Read | Change |
|---|---|---|
| Things to buy | `grocery_list_view` | `grocery_list_edit`: `add`, `update`, `move`, `buy`, `remove` |
| Bought things | `grocery_list_purchases`, one month: `grocery_list_bought` | `grocery_list_edit_purchase`: `unbuy`, `hide`, `forget` |
| What to buy again | `grocery_list_suggestions` | `grocery_list_edit_suggestion`: `later`, `never`, `again` |
| Aisles | `grocery_list_aisles` | `grocery_list_edit_aisle`: `add`, `rename`, `order`, `delete`, `reset` |
| Sample data | | `grocery_list_sample`: `load`, `clear` |

- **Something to buy** ("we need milk"): `add` with `items` (`name`, and `qty`, `note`, `mark` when the user said them), then repeat in one short line what was added. `qty` is a text such as "2" or "500 g". Leave `aisle` out unless the user named one: the plugin picks it. The answer tells new items from ones whose amount was raised; say the amount before and after.
- **Marks**: `must` for urgent or run out, `maybe` for "if it is on sale", with the condition in `note`.
- **A dish or a recipe** ("curry tonight"): `add` its ingredients with the dish in `dish`. For a recipe use only the ingredients written in it. Leave out what the user has at home, and seasonings most homes have; ask about those in the same line instead ("You have salt and soy sauce, right?").
- **What the user is still writing**: `writing` of `grocery_list_view` is text in the box that is not on the list yet. When the user wants it on the list, tell them to press the button there, so that it does not go on twice.
- **Something bought** ("got the milk and eggs, no tofu"): `buy` only what was bought and leave the rest on the list. Use `ids` from `grocery_list_view`, or `items` with `name` and `qty`; an item that is not on the list is recorded as bought today. `all: true` only when the user bought everything. `unbuy` with `ids` from `grocery_list_purchases` puts bought items back.
- **"What is running out?"**: call `grocery_list_suggestions` and answer only from its values. Never make up a date or an interval. For the days one item was bought on, call `grocery_list_purchases` with `name`. An item bought on fewer than three days has no interval yet; say so.
- **Reminders to buy again**: with `name`, `later` when the user still has some, `never` to stop suggesting it, `again` to suggest it again.
- **Correcting**: `update` with `id` and `set` for one item, or `move` with `moves` (`id`, `aisle`) to put several in other aisles. Take ids from `grocery_list_view` first, and the ids of aisles from `grocery_list_aisles`.
- **Aisles**: `add` with `name`, `rename` with `aisle` and `name`, or `order` with `aisles` (every aisle id, in the new order). There is one list; for another store, add an aisle with its name.
- **Clearing**: `remove` takes items off the list without buying them. `hide` empties the bought section and keeps the record. `forget` erases the record of one item for good. `delete` removes an aisle, `reset` brings the first aisles back.
- **Sample data**: `load` works only while there is nothing on the list and nothing bought. When `sample` of an answer is above 0, say that sample items are in, and offer to clear them.

It cannot order or pay for anything. Say so when asked. Prices are not kept either: say so, and do not put them in `note`.

`remove`, `forget`, `delete`, `reset` and `clear` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
