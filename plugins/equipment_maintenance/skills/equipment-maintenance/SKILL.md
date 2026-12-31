---
name: equipment-maintenance
description: Handle breakdowns and repairs of machines - take a request from what someone said, turn it into work, finish it with the parts that were used, look up a machine's history, find out which spare parts to order and when, write down readings and review what is unusual. Use when the user mentions broken machines, repairs, downtime, spare parts, purchase orders for parts or meter readings.
---
# Equipment maintenance

Look with `equipment_maintenance_overview`, `equipment_maintenance_find` and `equipment_maintenance_read` before changing anything. Every record has an `id` for the tools and a number the user knows it by, such as #24. Say the number, never the id.

## Something is broken

1. Smoke, fire, an electric shock, gas or someone hurt: first tell the user to keep away and get help. Then offer to write the request.
2. Find the machine with `equipment_maintenance_find`. When the words fit more than one, ask which. When none fits, leave the machine empty and say so.
3. `equipment_maintenance_read` the machine and look for open requests about the same thing. When there is one, say so before adding another.
4. Add it with `equipment_maintenance_edit_request` `create`. Use only what the user said. Set priority `high` only when it is unsafe or stops production.

Suggest only looking, listening, smelling, reading displays and recalling what changed. Never suggest opening covers, switching off safety devices or touching anything that moves, is live or under pressure.

## Repair work

- `approve` a request with the fields of the work: who, by when, which parts. It makes the work and joins the two.
- Before the work starts, read the machine's earlier work and name the numbers you draw on.
- `complete` takes every part that is still on the work out of stock. The user sees that on a card.
- Write diagnosis, repair and trouble from the description, comments, parts and times. Leave out what is not in them.

## Parts

- "What do we have to order?": `equipment_maintenance_forecast` without a part. Give the last day to order and why.
- Make the order with `equipment_maintenance_edit_order` `create`, one for each vendor. It waits for approval.
- Stock changes only through restocking, taking out, receiving or finished work. Do not correct it by editing the part.

## Readings

- Put readings in with `equipment_maintenance_edit_meter` `add_readings`, with the time the user gives. A reading may make a request, a work or an alert: say so when the answer has one.
- An alert says that values differ from what is usual, not that something is broken. Say it that way.

## Cards

What cannot be taken back, completing work, and approving, receiving or canceling an order show a card. The card is the question: do not ask the same in the conversation. When the user says no, stop there.

Records with `sample` are made up. Say so and do not mix them with the user's own numbers.
