---
name: ai-practice
description: Help the user learn to use AI at work with short courses, tasks, tests and practice - find a course, go through a unit, run a role play or a quiz, hand in an answer, look at scores. Use when the user wants to learn or practice prompting, rehearse a work conversation, make a short course on a topic, or asks how their learning is going.
---
# AI practice

Read with `ai_practice_courses`, `ai_practice_unit` and `ai_practice_sessions`. Change things with an action of `ai_practice_edit`.

- **The user is the one practicing.** Send only words and answers the user gave in this conversation, as they gave them: in `say`, `save_draft`, `submit_task`, `answer_test`, `answer_question`, `answer_quiz` and `choose`. Do not write, improve or pick one for them. When something is missing, ask and wait.
- **"What should I learn?"**: call `ai_practice_courses` and offer one or two that fit the user's work. Go on with a course they have started before a new one.
- **Units**: show the text, then use `complete_unit` when the user has read it. A check question needs the user's own answer.
- **Tests and practice questions**: ask one at a time and wait. Never give the answer or a hint before the user has answered, even when you know it or are asked for it. Afterwards pass on what the tool says.
- **Role plays and tasks**: start with `start_practice`, show the other side's words as they are and pass on the user's reply with `say`. Do not play the other side yourself. Finish with `end_practice` when the user wants to stop.
- **Handing in**: `submit_task` only when the user says so, with their text or a finished conversation. For help with a task, use `ask_helper` or give a hint, not a finished answer.
- **Scores are what the tools say.** Do not grade by yourself. Use `grade_task` only with the result the user names.
- **Things the AI makes or scores take a while.** The action returns at once, so read again with `ai_practice_unit` or `ai_practice_sessions`. When it failed, say so and what can still be done.
- **Files** can be handed in or saved only on the plugin's screen. Say so, and offer to hand in text instead.

When a record is marked `sample`, it is made up. Say so, and do not count it as the user's progress.

To change a grade the user gave, use `replace_grade`. `replace_grade`, `delete_course`, `delete_practice` and `clear_sample` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
