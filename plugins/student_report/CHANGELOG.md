# Changelog

## 0.2.1

- What you are typing no longer lands in another row when the assistant changes the list at the same moment.
- A box you have already saved shows what the assistant changed in it, and no longer puts your earlier text back.

## 0.2.0

- Two widgets for the desktop of tting-os. "Attendance today" shows how far each class is marked and how many are absent. "Reports in progress" shows how many comments each draft still needs. Neither shows a student's name or score. Press a line to open it.
- The plugin has its own icon and window in tting-os.
- The app's AI can now open a report again within a minute after it was finished, and take an attachment off a page. It tells you the records from before when it changes attendance or scores.
- When the app's AI presses a button for you that finishes a report, deletes something or takes an imported file back, you are asked first.
- When the app's AI sends something the plugin cannot use, such as a day that does not exist, it is told so and nothing is saved.
- While you write a comment and the class list changes, the cursor stays where it is.

## 0.1.1

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.
- What you choose to discard when you leave a report is gone. It used to come back the next time you opened the plugin.

## 0.1.0

- First release. Drop in the attendance sheet and the score table you already keep, and get a one-page report for each student.
- AI works out which column is what and what signs such as ○, △ and × mean at your school. You check the table before anything goes in, and can take a file back afterwards. When the AI does not answer, simple rules read the table and you choose the rest.
- Reports for a class and a period: attendance as a ring or day by day, test scores next to the class average, a comment for each student and a summary for everyone, which the AI can also draft.
- AI drafts the comments that are still empty from each student's attendance and scores. Drafts are marked until you have read them, and what you wrote yourself stays unless you ask for a new one.
- Finish a report to lock it, then save one student's page as a picture or the whole class as a ZIP file in your downloads folder.
- Mark attendance, enter tests and scores, and keep class lists by hand when there is no file.
- The app's AI can put in a table, answer questions about attendance and scores, and write reports in a conversation. Changing or deleting records shows a card first.
- Sample classes to look around with, removed in one click.
- Everything is kept on this computer. The top and bottom rows of a file, and the names, attendance and scores behind a comment or a summary, go to the AI model only when you ask it to read or to write. Nothing is sent to parents: you share the pictures yourself.
