---
name: class-surveys
description: Answer which vessels need a class survey, audit or certificate renewal and when, choose the port where several can be done in one visit, write the request to the class office, and record what was done. Use when the user asks about surveys, survey windows, expiring ship certificates, attendance by a surveyor or a fleet's class status.
---
# Class surveys

- **"What is urgent?"**: call `class_surveys_overview`. For a longer list use `class_surveys_items` with `state` or `from` and `to`, and `fleet` for one fleet. Start with what is overdue, then what is soon, each with its vessel, item and due date. When `left` says that more rows remain, ask for them with `offset` or say how many you left out.
- **States** are `overdue`, `soon`, `due` (can be done now), `later` and `none` (no date).
- **Dates**: use the dates and days left that the tool returns. Never work out a window, a due date or a new expiry date yourself. They follow general rules, so the date printed on the certificate comes first.
- **Validity**: never say that a certificate is valid or has lost its validity. For an overdue item say that it may have, and that the class or the flag state has to confirm it.
- **Which port**: call `class_surveys_plan` with the vessel's id. It returns what can be done together, and for each port what can be done and what would be missed. Suggest its first choice with the reason in those numbers. When no ports are entered, ask for the port calls and add them with `class_surveys_edit_port` first.
- **Making a request**: read the items with `class_surveys_items`, then `add` a row with `class_surveys_edit_booking`: the vessel, its items, the office, the port and the dates the user agreed to. An item that is already in an open booking cannot be taken again.
- **The letter and the crew's list**: `write_letter` and `write_prep` of `class_surveys_edit_booking` put them into the booking. When the user has edited the letter, `write_letter` refuses: use `replace_letter` only when they want a new one. Nothing is sent to the class. Say that the user has to send the letter.
- **A survey was done**: `complete` of `class_surveys_edit_booking` for a booking, or of `class_surveys_edit_item` for one item, with the day it was done. Ask for the day when the user did not say it; it cannot be in the future. For a renewal, give the new certificate's dates and number as printed, or record that it comes later.
- **A booking moved on or was canceled**: `set_status` of `class_surveys_edit_booking`.
- **Correcting**: read the record first and send its `id` and `rev` with `update` of the tool for that kind. When it is refused because the record changed, show the user what is there now before saving again.

`delete`, `delete_files`, `replace_letter` and `clear` of the sample show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.

When `sample` is true, the vessel is made up. Say so, and offer to remove the sample with `clear` of `class_surveys_sample`.
