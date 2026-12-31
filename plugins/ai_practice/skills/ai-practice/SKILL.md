---
name: ai-practice
description: Help the user learn to use AI at work with short courses, tasks, tests and practice - find a course, go through a unit, run a role play or a quiz, hand in an answer, look at scores. Use when the user wants to learn or practice prompting, rehearse a work conversation, make a short course on a topic, or asks how their learning is going.
---
# AI practice

| What | Read with | Change with |
|---|---|---|
| Courses, units to read, courses the AI writes | `ai_practice_courses`, `ai_practice_unit` | `ai_practice_edit_course` |
| Tasks: draft, what was handed in, grades, time | `ai_practice_tasks` | `ai_practice_edit_task` |
| Tests, and the questions of a course the AI wrote | `ai_practice_tests` | `ai_practice_edit_test` |
| Talks, role plays, endless questions, stories | `ai_practice_sessions` | `ai_practice_edit_session` |
| The helper beside a unit | `ai_practice_helper` | `ai_practice_edit_helper` |
| How courses are written for the user | `ai_practice_settings` | `ai_practice_edit_settings` |

`ai_practice_topics` offers topics, and `ai_practice_sample` adds or removes made-up records.

- **The user is the one practicing.** Send only words and answers the user gave in this conversation, as they gave them: in every `say`, `save_draft`, `submit`, `answer`, `answer_question`, `answer_quiz`, `choose` and `marks`. Do not write, improve or pick one for them. When something is missing, ask and wait.
- **"What should I learn?"**: call `ai_practice_courses` and offer one or two that fit the user's work. Go on with a course they have started before a new one.
- **Units**: show the text, then use `complete_unit` when the user has read it. A check question needs the user's own answer.
- **Tests and practice questions**: ask one at a time and wait. Never give the answer or a hint before the user has answered, even when you know it or are asked for it. Afterwards pass on what the tool says.
- **Role plays and tasks**: begin a talk about a task with `start_task`, and any other practice with `start`. A role play then waits for `begin`. Show the other side's words as they are and pass on the user's reply with `say`. Do not play the other side yourself. Finish with `end` when the user wants to stop.
- **Handing in**: `submit` only when the user says so, with their text or an ended talk. For help with a task, use `ask` of the helper or give a hint, not a finished answer.
- **Scores are what the tools say.** Do not grade by yourself. Use `grade` and `grade_by_goals` only with what the user says.
- **Things the AI makes or scores take a while.** The action returns at once, so read again after a few seconds. When it failed, say so and what can still be done: `retry` for a practice, `regrade` for a task, `write_missing` for a course.
- **Files** can be handed in or saved only on the plugin's screen. Say so, and offer to hand in text instead.

When a record is marked `sample`, it is made up. Say so, and do not count it as the user's progress.

To change a grade the user gave, use `replace_grade`. What removes or replaces something for good shows a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
