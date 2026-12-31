---
name: voyage-emissions
description: Work out ship emissions from departure, noon and arrival reports - EU and UK allowances per voyage, FuelEU balance, CII, the statement that settles them with a charterer, and the IMO DCS and EU MRV totals of a year. Use when the user mentions a noon report, bunker or fuel consumption of a ship, EUAs, UKAs, EU ETS, FuelEU, CII, off-hire emissions, or who pays for the allowances of a voyage.
---
# Voyage emissions

- **Numbers come from the tools only.** Never multiply fuel by a factor, add up voyages, split a share, convert a price or project the year end yourself, not even a simple difference. When no tool gives the number, say so.
- **Nothing here is verified.** The numbers are calculated from the reports and no accredited verifier has checked them. Say so when you give a statement or a yearly total, and never call a number verified, certified or ready to submit.
- **"How many allowances do we need?"**: call `voyage_emissions_status` with the year, and the ship when one is meant. Start with the EU allowances so far and the year-end estimate, then what is still to be fixed. Keep EU and UK allowances apart and never add them. A missing value is unknown, not zero: say what is missing, such as the DWT of the ship.
- **One voyage**: find it with `voyage_emissions_voyages`, then ask for that one to get its legs and how it was worked out. Explain why 0, 50 or 100% counts with the reason the tool gives. A voyage without an arrival is still under way.
- **Reports, open checks, fuel factors**: `voyage_emissions_reports`. It gives 200 reports at a time, so ask for the next ones before saying that something is not there.
- **A report the user pastes**: put it in with `add_reports` of `voyage_emissions_edit_report`. Times are in UTC: convert them with the zone in the text, and ask when there is none. Fuel is what was burnt since the report before, in tonnes. Take only what the text says, and ask for a missing port, distance or fuel instead of guessing. Voyages are made from the reports, so never look for a way to add one.
- **A report of that time is there already**: `add_reports` leaves it alone and says so. Show the user both values, and use `overwrite_reports` of `voyage_emissions_edit_report` only when they want the new ones.
- **Open checks**: tell what looks wrong with the numbers of the check. Correct a report with `update_report` of `voyage_emissions_edit_report` once the user gives the value. `confirm_check` means that the odd value is true: use it only when the user says so, never to get a statement through.
- **Off-hire and charterers**: add them with `voyage_emissions_edit_offhire` and `voyage_emissions_edit_party`. An off-hire period moves its part from the charterer to the company. It does not lower what the ship has to surrender.
- **A statement**: look at the preview of `voyage_emissions_statements` first and tell the user the counterparty, the allowances and the amount. Then `create_statement` of `voyage_emissions_edit_statement`. When checks block it, name them instead of trying again. The price of an allowance comes from the user or the settings: never look one up or assume it.
- **After a statement was made** its numbers stay as they were. When the reports changed since, say so, with the value then and now, and offer `new_version`.
- **Sending**: `voyage_emissions_export` saves a file in Downloads and sends nothing. Use `set_status` only after the user says that the statement was sent or settled.
- **The year for IMO DCS or EU MRV**: `voyage_emissions_annual`. The EU MRV totals are before the 0, 50 or 100% is applied, so they do not match the allowances. Nothing is submitted from here.

When a ship is marked as `sample`, it is made up. Say so, and offer to remove the sample with `clear_sample` of `voyage_emissions_sample`.

`overwrite_reports`, `confirm_check`, `set_status`, every `delete_*` and `clear_sample` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there. When the card says that something changed meanwhile, nothing was done: read it again first.
