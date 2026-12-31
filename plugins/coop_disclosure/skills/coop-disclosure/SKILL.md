---
name: coop-disclosure
description: Prepare a cooperative's yearly management disclosure in Korea - tell whether and until when it has to be filed, hold the approved closing report, the books and the business results against each other, and give the values to copy. Use when the user mentions 경영공시, 협동조합 공시, or a closing report of a cooperative.
---
# Cooperative disclosure

- **"Do we have to disclose? Until when?"**: `coop_disclosure_check_rule` with kind, members, capital and the end of the fiscal year. It keeps nothing. For a filing that is there, `coop_disclosure_overview`.
- **What is left to do**: `coop_disclosure_overview`. Start with the deadline, then what has to be decided.
- **A paper the user pastes**: `coop_disclosure_read_document`, show what it found with the line it stands in, and put in with the edit tools only what the user agrees to. A resident number never goes in.
- **Sources that differ**: `coop_disclosure_compare` with `only: open`. Say both values, where each stands and the hints. The user decides, and the reason is theirs: never decide or make up a reason. What the general assembly approved is the usual choice, but a mistake in it is corrected by the assembly, not here.
- **Values to copy**: `coop_disclosure_fill_sheet`, one step at a time. A row with `decide` has no value yet: say so, do not fill in one.
- **Summaries**: `coop_disclosure_draft`. Sentences in `odd` have numbers the source does not have. Put them right before saving.
- **Submitting** happens on the disclosure site, by the user. Afterwards mark it with `coop_disclosure_edit_filing`, action `submit`.

Changing something that is there needs the `ver` you read. On `conflict`, read again and ask.

When `sample` is true the cooperative is made up. Say so.

Deleting and clearing show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.

This is no legal advice: for a doubtful case the ministry's guide or the support office decides.
