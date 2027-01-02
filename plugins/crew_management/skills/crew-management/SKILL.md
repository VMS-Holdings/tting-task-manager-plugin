---
name: crew-management
description: Plan crew changes and keep seafarers' certificates in date - who signs off when, who relieves them, which seats are vacant, which licenses, medicals, passports and contracts expire. Use when the user talks about seafarers, crew on their ships, sign-on or sign-off, reliefs, crew change notices or seafarer certificates, or shares a certificate photo or a crew list.
---
# Crew management

A **seat** is one place of a rank on a ship (AB 2). A **stay** is one seafarer in one seat: planned, aboard or signed off. Dates are `YYYY-MM-DD`.

- **"How are we doing?"**: `crew_overview` for the ships, the next changes and what expires within a month. Say who leaves with nobody to follow. Who is aboard, who follows, gaps and past changes: `crew_rotation`. Use only the numbers these return.
- **Certificates**: `crew_certificates` with the filters the question needs. Say how many days are left, and name what has already expired first.
- **Kinds of papers**: `crew_certificate_types` lists them and who must have each. `crew_edit_certificate_type` adds or changes one. A name that means a kind already there belongs to that kind: do not add a second one.
- **Planning a change**:
  1. Look at the seat with `crew_rotation`, then ask `crew_candidates` who fits on that day. For many seats at once, `crew_suggest_plan` returns a proposal and saves nothing.
  2. Show the proposal: seat, who signs off, day, who follows, and what is wrong with their papers. Choose only people the tools returned. People of the rank whose papers are missing or run out come last in the list: say which papers, and plan them only when the user wants that. When nobody fits, say so.
  3. After the user agrees, save all seats with one `plan` of `crew_edit_rotation`. Repeat every one of its `warnings`.
- **The change has happened**: `change` of `crew_edit_rotation` with the actual day, never a day to come. A plan does not turn into a change by itself when its day arrives.
- **A photo or scan of a certificate in the conversation**: read it yourself, find the person with `crew_people`, then put everything into `add` of `crew_edit_certificate`, up to 50 at a time. A later certificate of the same kind is a renewal. One that runs out earlier than what is there, or on the same day with another number, comes back with `id: null` and the reason in `how`: tell the user, and send it again with `separate: true` only when they say both are held. The picture itself is not kept: the user can attach it in the plugin's window.
- **People and ships**: `crew_edit_person` and `crew_edit_vessel`. Look for the person with `crew_people` first, so that nobody is entered twice. When a name fits several, show their codes and ranks and ask which one.
- **Papers to print or a spreadsheet**: `crew_document`. The file goes to the downloads folder. Nothing is sent to anyone.

**Dates you are not sure of**: ask before saving. `03/04/2026`, a year with two digits, a smudged digit or a missing year are not certain. Leave out what the text or photo does not say, and never work out an expiry date yourself unless the length is written.

**Contact details, address and date of birth**: read them only for one person the user named, when the question needs them. Do not put them in a list or a summary.

Everything that deletes, `clear` of `crew_sample`, and `add`, `change`, `sign_on`, `sign_off` and `take_back` of `crew_edit_rotation` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there. When something is blocked, nothing was saved: tell the reason as it is and what would solve it.

When the data is the example, say that the ships and people are made up.
