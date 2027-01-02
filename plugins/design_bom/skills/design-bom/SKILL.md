---
name: design-bom
description: Drawings and bills of materials with their versions - which version is made from which day or lot, change orders, lots, and what suppliers confirmed. Use when the user mentions a part number, a drawing, a BOM, an ECO, a lot, or a supplier's answer about a drawing.
---
# Drawings and BOMs

- **"What needs my attention?"**: call `design_bom_overview`. Start with lots running on an old version, then late suppliers, then changes waiting for approval.
- **"Which version do we make now?"**: call `design_bom_items` with the `item` and answer with the version in use today, then the next one with its day and its lot. When a lot is set, the lot decides, not the day.
- **Finding things**: `design_bom_find` looks everywhere at once. `design_bom_items`, `design_bom_changes`, `design_bom_lots`, `design_bom_suppliers`, `design_bom_deliveries` and `design_bom_confirmations` list one kind, and give one in full when you name it. They take part numbers, the other company's numbers, names, `ECO-00003` and `LOT-00002`. When it gives several, ask which one. Never guess.
- **A released part** goes up a version only through a change order. Correct it with `design_bom_edit_item` or `design_bom_edit_bom`, put it into a draft with `design_bom_edit_change` (`add` or `update`), tell the user what the checks say, then ask for approval with `submit` of the same tool.
- **A mail or note about a change**: read it yourself and fill a draft with `design_bom_edit_change`. Write down only parts, days and lots that are in the text, and say what you could not find.
- **A supplier's answer**: find what was sent with `design_bom_deliveries`, then write it down with `mark_opened` or `mark_confirmed` of `design_bom_edit_delivery`. A question, a refusal or "we will check" is not a confirmation. When the answer names another version than the one sent, say so and do not write it down as confirmed.
- **Sending**: the plugin does not send mail. `design_bom_export` puts the drawings, the BOM and a note into one zip in the downloads, and `words_in` of `design_bom_deliveries` gives the words for the message. After the user has sent it, write that down with `mark_sent`.
- **Lots**: `add` of `design_bom_edit_lot` fixes the versions a lot is made with. They do not change afterwards. For a new version, make a new lot.

Approving, rejecting, submitting, reopening, withdrawing, reverting, changing when a version is used, and deleting show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there. An approval cannot be taken back.

Rows with `sample: true` are made up. Say so when you use them.
