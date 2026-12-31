# Changelog

## 0.2.0

- Two widgets for the desktop of tting-os. One counts what wants care: certificates that have expired or expire within a month, vacant seats and changes in the next 30 days. The other lists the coming crew changes and who leaves with nobody to follow. In their smallest size they show one number.
- The assistant has one tool for each kind of record: seafarers, certificates, certificate types, ships, stays and the to-do list. They take the place of `crew_save_person`, `crew_save_certificates`, `crew_save_type`, `crew_save_vessel`, `crew_plan`, `crew_carry_out` and `crew_remove`. It still asks you before it carries out a change of crew or deletes something.
- The assistant can read the to-do list and tick it off, take the last change of crew back, correct the days of a stay, hand you the copy kept of a certificate, and find past stays on ships you have deleted.
- In a narrow window the lists, the filters and the buttons at the top stay inside the window.
- Rows that open something can be reached and pressed with the keyboard and a screen reader. In the crew change window, a click anywhere on a row ticks it.
- When something you have open is deleted from a conversation, it closes and says so. When a reading fails, the screen you were on stays.
- What you saved with an earlier version stays as it is.

## 0.1.1

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.
- When you change the language of the app, the windows and forms that are open here change with it. What you typed stays.

## 0.1.0

- First release. See who is aboard each ship, when they sign off and who follows, as a list or as bars over two years. Vacant seats, gaps, late sign-offs and people who leave with nobody to follow stand out.
- AI plans the crew changes of the next 30, 60 or 90 days: a relief for each seat, nearby changes on one day, and the reason for each choice. Seats nobody fits are kept apart, with what is missing. You can change every line before it is saved. Names and contact details are not sent for this. When the AI does not answer, fixed rules make the plan.
- Choosing a relief by hand shows who is free, how long they have rested, and which of their certificates are missing or run out before or during the stay.
- Licenses, passports, seaman's books, medicals, training and contracts by expiry date, with renewals, earlier versions and attached copies. A window once a day shows what has expired or expires within a month, and the app can notify you once a day.
- Paste a table or an email, or add an Excel, CSV, TXT or PDF file with text in it. AI sorts it into seafarers, certificates and stays, marks what to check, lets you match a certificate name it does not know to one you have, and saves only what you confirm. Pasted text is sent to the AI as it is; of a table, only the header and the first five rows.
- What to take care of first, sorted by AI from the expiry dates and the planned changes.
- Rotation plans and sign on/off notices to print, in seven languages, and lists as Excel files.
- Changes can be undone, and nothing is overwritten when the same entry was changed somewhere else.
- The app's AI can answer questions, plan changes and enter certificates from a photo in a conversation. Carrying out a change and deleting show a card first.
- Sample ships and crew to look around with, removed in one click.
- Everything is kept on this computer.
