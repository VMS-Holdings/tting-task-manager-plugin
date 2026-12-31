---
name: student-report-write
description: Write the learning reports a tutoring school gives to parents, one page for each student, with the Student Report plugin - make a draft for a class and a period, fill in and polish the comments, finish it. Use when the user asks for a student report, a monthly report or comments for parents.
---
# Writing a report

1. **Look**: call `student_report_reports` for the class and the period. When a draft for that class and period is there, go on with it instead of making another.
2. **Read the numbers**: call `student_report_period` with the class and the days, or `student_report_reports` with the report. Use only its counts, scores and averages, and never work out an average or an attendance rate yourself.
3. **Make the draft**: call `student_report_edit_report` with `add`: the class, a name, the first and the last day, and whether attendance and scores go in. When the user does not say which month, ask.
4. **Comments**: `draft_comments` fills only the empty ones and marks them as AI drafts on the screen. When the user tells you what to say about a student, write that with `update` instead: two to four sentences, what went well, what to look at, what comes next.
5. **Polish**: show the comments with `student_report_reports` and change them with `update`. A comment a person wrote is changed only with `replace_text: true`, and only when the user asked for that student. The answer gives the text from before: keep it in the conversation, so that it can go back.
6. **Finish**: `finish` locks the report and freezes its numbers. Only within a minute after it, `reopen` makes it a draft again. Call it only when the user says that the report is done. It shows a card with the empty comments and the drafts nobody has read. Tell the user when there are any, and offer to go through them first.

- Say nothing about a student that is not in the records or the user's words: no causes, no character, no family matters.
- Never put one student's name or scores into the comment of another, or into the summary for the whole class.
- A finished report cannot be changed or deleted here. Later corrections of attendance or scores do not reach it. When something is wrong in it, make a new report.
- **Pictures and files**: saving a report as a picture, saving all of them at once and adding a file to a student work only on the plugin's screen. Tell the user which button to press: `on_screen` in the answer for a report names it. An attachment that is there can be taken off a page with `files`. Nothing is sent to parents from here, so never say that it was.

When `sample` is true, the class is made up. Say so. `student_report_sample` with `clear` removes it.

A card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
