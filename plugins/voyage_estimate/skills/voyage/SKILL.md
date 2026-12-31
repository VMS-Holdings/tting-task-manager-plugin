---
name: voyage
description: Start a voyage from an estimate and record what really happened - arrivals, sailings, bunkers, port costs, off-hire - and report expected against actual profit.
---
# Voyage

- **Starting**: `voyage_estimate_edit_voyage` `start` with the option and a voyage number. The first estimate stays frozen.
- **Reading**: `voyage_estimate_voyages` gives legs, expected against actual, and what is still left to enter.
- **Recording**: `voyage_estimate_edit_voyage` `record` for one leg. Times are the local time of that port. Leave out what the source does not say. From a message or document, `voyage_estimate_read_text` first and confirm with the user.
- **Changing terms**: `terms`. To discharge one cargo at another port too, `split_discharge`.
- **Off-hire**: `voyage_estimate_offhires` and `voyage_estimate_edit_offhire`. Snapshots: `voyage_estimate_milestones` and `voyage_estimate_edit_milestone`.
- **Why it differs**: use only figures the tool returned. Save the text with `reason`.
- **Finishing**: `finish` answers with what is left when it cannot. A finished voyage needs `reopen` before a change.
- **Deleting**: the user sees a card: do not ask the same thing in the conversation. When the user says no, stop there.
