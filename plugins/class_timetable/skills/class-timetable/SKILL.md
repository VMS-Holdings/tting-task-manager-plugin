---
name: class-timetable
description: Keep the user's class timetable - what is on this week, assignment deadlines and exams, reading a syllabus into the timetable, planning study time. Use when the user mentions their classes, a syllabus, an assignment, an exam or when to study.
---
# Class timetable

- **"What is on this week?"**: call `class_timetable_week`. Say overdue assignments first, then the nearest deadlines, then exams. For a longer period or one course, use `class_timetable_items`.
- **"Add this syllabus"** (also a copied timetable or an assignment notice):
  1. Call `class_timetable_read_text` with the text as the user gave it. It returns at once, before anything is read. Look again with `class_timetable_drafts` until the draft is ready or has failed. If another text is still being read, wait for it. A PDF or text file is opened on the plugin's own screen; in the conversation, pass its text.
  2. Show the draft: courses with their times, then assignments and exams with their dates. Point out class times that overlap and values marked to be checked, with the reason given.
  3. Ask whether to add it. Call `edit_class_timetable_draft` with `apply` only after the user says so. Correct values with `update` first when the user asks. A class time that overlaps has to be changed or unchecked before `apply` works.
- **"Plan my study for the exam"**: find the exam or assignment with `class_timetable_items`, then call `edit_class_timetable_item` with `plan`. This is a preview and nothing is saved. Show it and ask whether to add it. When the user agrees, pass the returned list to `create`.
- **"When am I free?"**: call `class_timetable_free_time`, up to 21 days at a time.
- **Adding or correcting by hand**: get ids from `class_timetable_courses` or `class_timetable_items`, then use `edit_class_timetable_course` or `edit_class_timetable_item`. When a class time overlaps, nothing is saved: say which class it overlaps with.
- **Dates**: never make up a date that is not in the text or the conversation. For an assignment without a known date, ask whether to add it with no due date. An exam needs a date, so ask for it.
- **Semesters**: tools use the selected semester unless you give another. Without one, ask for its first and last day and use `create` of `edit_class_timetable_semester`. The first day matters because "week 8" is counted from it.

When the semester is marked as sample, everything in it is made up. Say so in the answer, and offer to remove it with `remove` of `class_timetable_samples`.

These show a card to the user: `read_again`, `undo` and `delete` of a draft, `delete` of a course, an item or a semester, and `remove` of the samples. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
