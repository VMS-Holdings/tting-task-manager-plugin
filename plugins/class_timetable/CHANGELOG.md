# Changelog

## 0.1.4

- In tting-os, Class timetable has an icon in the Dock, a window of its own and a widget for the desktop. The widget shows the class that is on now or comes next, with its time and room, and the nearest deadlines. In its smallest size it shows only the class. How a course is graded and your memos are never on it.
- When the app's AI changes or deletes what you have open, the screen shows it and what you had typed stays. If you both changed the same thing, you are asked before anything is written over. This also goes for the drafts read from a text.
- When the app's AI opens another semester, or deletes the one you are looking at, the screen says so. A form you have open is saved to the semester you opened it in.
- When the timetable cannot be read again, what you were looking at stays on the screen, and it is tried again by itself.
- The app's AI can now read the text of a draft again after you agree on a card, since the corrections in that draft are lost.
- The app's AI is told when something it sends does not fit, or when a list was cut short.
- Other plugins can read only your open dates, with `class_timetable_open_dates`. An older Calendar that asks for the whole timetable can no longer read from here, so update Calendar as well.
- Everything you saved stays as it is.

## 0.1.3

- The app's AI can list every exam, assignment and preparation of the chosen semester that has a date and is not marked as done, without the sample.

## 0.1.2

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.1

- Says in its manifest what other plugins, such as Calendar, may read from it. Nothing changes on the screen.

## 0.1.0

- First release. Paste a syllabus, a timetable copied from a school page or an assignment notice, or open a TXT or PDF file. AI finds the classes, assignments and exams, and the plugin turns "Thursday of week 8" into a date. You check the draft before anything goes into the timetable, and can undo it afterwards.
- What was worked out rather than read is marked with the reason, and anything that is not in your text is left out. When the AI does not answer, your text stays and you can enter courses by hand.
- The week on one screen: classes in their course's color, deadlines and exams above each day, the class that is on now or comes next, and what is coming up.
- Assignments and exams by how soon they are due. An assignment can also go in without a due date.
- Preparation plans: AI splits what an exam covers or an assignment needs over your free time before the deadline.
- One timetable for each semester, with overlap checks and a total of credits.
- The app's AI can look at the week, read a syllabus, find free time and change courses and assignments in a conversation. Deleting shows a card first.
- A sample semester to look around with, removed in one click.
- Everything is kept on this computer. Text is sent to the AI model only when you ask it to read or to plan.
