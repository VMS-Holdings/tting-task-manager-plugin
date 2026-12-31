---
name: compare
description: Compare two to eight voyage estimate options side by side - the same cargo on different ships, or different cargoes on the same ship.
---
# Compare

- Find the option ids with `voyage_estimate_find`, then call `voyage_estimate_compare` with them and the base option.
- Say which option leaves more and what makes the difference, using only the returned figures. Do not subtract across currencies.
- A dash means the figure does not apply (a relet has no daily earnings). Do not read it as zero.
- Comparing changes nothing. To act on the choice, `main` of `voyage_estimate_edit` marks the leading option.
