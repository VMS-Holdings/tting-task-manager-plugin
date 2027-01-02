---
name: student-report-records
description: Answer questions about a class's attendance and test scores in the Student Report plugin and correct them - who was absent, how a student is doing, marking today's class, adding a test, keeping classes and students. Use when the user mentions a student's attendance, a test, a score or a class list.
---
# Attendance, tests and the class list

- **"Who was absent this month?", "How is Minji doing?"**: call `student_report_attendance` with the class or the name and the days, and `student_report_period` for all the numbers of one student. Days are `YYYY-MM-DD`. Use only the numbers that come back. A day without a record is not an absence: say that nothing is written down for it. `student_report_classes` tells how far today is.
- **Two students with the same name**: the tool gives back the candidates instead of choosing. Ask which class.
- **Marking a class**: `student_report_edit_attendance` with `mark`: the day, and who was late, made up a class, left early or was absent. "Everyone else was there" goes into the same call. Late and makeup count as present. Who already has a record is left out and named in the answer.
- **A new test**: `student_report_edit_exam` with `add`: the class, the day, the name, the full score and the scores. Leave out who did not take it: 0 is a score. A test without scores takes a comment for each student instead. When the full score or the day is missing, ask.
- **Correcting**: `mark` and `update` of a test only fill what is empty. `change` of attendance and `change_scores` of a test change what is there, and `clear` takes an attendance record away. Say the old value and the new one.
- **Classes and students**: `student_report_edit_class` and `student_report_edit_student`, each with `add` and `rename`. A new class is empty: add its students next. When two students of one class have the same name, ask how to tell them apart, such as "Minji Kim 2".
- **Deleting**: `delete` of the tool for the test, the student or the class. A student stays in finished reports, but deleting a class deletes everything in it, finished reports too. Say so before calling it.

A finished report keeps the numbers it was finished with, so a correction made later does not show in it.

What changes or deletes a record shows a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
