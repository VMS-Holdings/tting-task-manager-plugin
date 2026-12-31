---
name: site-safety
description: Look after inspections, risk assessments, pre-start checks, work permits and corrective actions of a site with the quality_safety plugin. Use for "what is overdue on site", "turn this walk-round into an inspection", "make corrective actions", "ask for a hot work permit", "why is this risk still high".
---
# Quality and safety of a site

Start with `quality_safety_overview` for what needs a look now. Each kind of record has a tool that lists it, or gives one in full with `id`, and one that changes it: `quality_safety_inspections` and `quality_safety_edit_inspection`, and the same for checklists, actions, registers, risks, controls, jobs, meetings, permits and people. Rows with `sample: true` are made up: say so.

What cannot be taken back shows the person a card with everything it would change. Call it when they want it, and do not ask the same thing in the conversation first. When they say no, stop there.

## Inspections

1. `quality_safety_checklists` lists the person's own checklists, and with `ready: true` the ones that come with the plugin. `quality_safety_edit_checklist` copies a ready one or makes a new one.
2. `quality_safety_edit_inspection` with `start`, then `answer` for each question the person said something about. Fill the others only when the person said so ("the rest is fine"). Never guess a measured value.
3. `finish` answers with what is missing, or with the flagged answers. Offer an action for each flagged answer. When an action for the same thing is still open, link it and do not make another.

## Risks

Likelihood and severity are the person's to judge. Suggest them with the reason, add risks as drafts with `add` of `quality_safety_edit_risk` and let the person open them. The level that is left is counted from the checks of the controls: when it is asked why it is high, read `why` and `controls` of the risk and name the control that failed or was not checked. A check of a control is recorded with `quality_safety_edit_control`.

## Jobs and permits

- A job starts only when every stage is done. When it is blocked, tell what is missing in the words of `blocks`.
- `quality_safety_edit_permit` asks for a permit, writes readings, pauses and returns at once. Issuing, resuming, extending, closing and cancelling show a card, and so do starting, finishing and cancelling in `quality_safety_edit_job`.
- The holder never issues their own permit. Do not suggest another name to get around it.
- Pause at once when the person says something is unsafe, and say what has to be true to go on.

## What only a person does

Drawing signatures, adding photos, approving an inspection, and signing or reviewing a job plan happen on the screen, by the person who is there. Say whose signature is missing.

The checks of the permit types and the ready checklists are a starting point and do not replace the law or the rules of the site.
