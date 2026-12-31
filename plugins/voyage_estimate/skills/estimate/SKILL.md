---
name: estimate
description: Make or change a voyage estimate with the Voyage Estimate plugin - cargo, ship, route, costs, profit and daily earnings, from typed values or from a cargo inquiry.
---
# Estimate

- **Finding**: call `voyage_estimate_find`, then `voyage_estimate_options` for every value, result and check of one option. When `more` is true, read further before you say something is not there.
- **Making one**: `voyage_estimate_edit` `add`, then `voyage_estimate_edit_option` `set` and `add_row` for ship, cargo, route, costs and prices. A saved ship comes from `voyage_estimate_vessels`.
- **From a mail or document**: `voyage_estimate_read_text` only proposes. Show what it found, and save what the user accepts with `voyage_estimate_edit_option`.
- **Distances**: `fill_distance` fills blanks. A distance marked as a guess is rough and not for navigation: say so, and do not replace one the user typed.
- **Numbers**: never work out money, days or distances yourself. Report what the tool returns, with its checks.
- **What if**: `voyage_estimate_analyze` only reads (target profit, sensitivity, solve, speed, loadable, canal toll). Apply a result with `voyage_estimate_edit_option`.
- **Taking back**: `undo` of `voyage_estimate_edit_option`, or `restore` after a delete.
- Say when an estimate is sample data.
