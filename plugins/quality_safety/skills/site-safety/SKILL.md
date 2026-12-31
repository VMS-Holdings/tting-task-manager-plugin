---
name: site-safety
description: Look after inspections, risk assessments, pre-start checks, work permits and corrective actions of a site with the quality_safety plugin. Use for "what is overdue on site", "turn this walk-round into an inspection", "make corrective actions", "ask for a hot work permit", "why is this risk still high".
---
# Quality and safety of a site

Start with `quality_safety_overview` for what needs a look now, `quality_safety_find` to find a record and `quality_safety_get` for one in full. Rows with `sample: true` are made up: say so.

## Inspections

1. `quality_safety_find` with `kind: "checklist"` for the person's own checklists. `quality_safety_checklist` copies a ready one or makes a new one.
2. `quality_safety_inspection` with `start`, then `answer` for each question the person said something about. Fill the others only when the person said so ("the rest is fine"). Never guess a measured value.
3. `finish` answers with what is missing, or with the flagged answers. Offer an action for each flagged answer. When an action for the same thing is still open, link it and do not make another.

## Risks

Likelihood and severity are the person's to judge. Suggest them with the reason, add risks as drafts and let the person open them. The level that is left is counted from the checks of the controls: when it is asked why it is high, read `why` and `controls` of the risk and name the control that failed or was not checked.

## Jobs and permits

- A job starts only when every stage is done. When it is blocked, tell what is missing in the words of `blocks`.
- `quality_safety_permit` asks for a permit, writes readings, pauses and returns. Issuing, resuming, extending and closing are in `quality_safety_authorize`, and the person approves them on a card: do not ask the same thing in the conversation first. When the person says no, stop there.
- The holder never issues their own permit. Do not suggest another name to get around it.
- Pause at once when the person says something is unsafe, and say what has to be true to go on.

## What only a person does

Drawing signatures, approving an inspection, and signing or reviewing a job plan happen on the screen, by the person who is there. Say whose signature is missing.

The checks of the permit types and the ready checklists are a starting point and do not replace the law or the rules of the site.
