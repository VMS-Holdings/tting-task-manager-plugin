# Changelog

## 0.1.7

- What you are typing no longer lands in another row when the assistant changes the list at the same moment.
- A box you have already saved shows what the assistant changed in it, and no longer puts your earlier text back.

## 0.1.6

- In tting-os, Work notes has an icon in the Dock, a window of its own and a widget for the desktop. "Tasks" shows what is still to do with its due date, what is overdue first, and how many are due today. Press a task to open it in the list. What your notes say never shows on the desktop.
- What the app's AI changes shows on the open screen at once, and what you are typing stays. When you both changed the same thing, you are told what the other value was and can take it instead. While you write in a note, you are told as soon as its body changes elsewhere.
- Names and tags you and the app's AI add to a note at the same time are all kept.
- When something could not be saved, what you typed is still there or can be saved once more. Canceling a changed body and going back to the text from changed notes now ask first.
- Undoing a save no longer removes a note that was changed since. It goes to the trash.
- The app's AI now finds notes in the trash. It has separate tools for notes, tasks and the sample: if an assistant outside the app adds or changes tasks or loads the sample here, it finds that in the new tools.
- To show these tasks in Calendar you need Calendar 0.2.0 or later.

## 0.1.5

- The assistant can list every task in your notes that has a due date and is not done, whoever is to do it, without the sample.

## 0.1.4

- In a narrow window the line under the question box no longer breaks after every letter in Japanese.

## 0.1.3

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.2

- Says in its manifest what other plugins, such as Calendar, may read from it. Nothing changes on the screen.

## 0.1.1

- After you ask a question, the notes and tasks found below the answer keep up with changes: what was deleted goes away, and new titles, kinds and dates show.
- Pressing a source of an answer whose task is no longer there says so.

## 0.1.0

- First release. Paste what you jotted down, or add a TXT or MD file: a meeting, what you did today and how to do something can all be mixed together. AI splits it into notes with a kind, date, people, tags, a one-line summary and a body, and takes out the to-dos with their owner and due date.
- You check everything before it is saved. Each line can show the words it came from, values that need a second look are marked, and lines that were left out are listed. You can correct things on the spot, save all at once and undo.
- When the AI does not answer, simple rules make one note out of your text instead, and what you wrote stays.
- Notes and to-dos as tables or boards, with filters by kind, tag, person, period, status, owner and due date. A note opens on the side with its to-dos and the original text.
- Search by word as you type, or ask a question. The answer is written only from your notes and to-dos, shows the sentences it rests on, and can be saved as a note.
- Deleted notes stay in the trash for 30 days. A note can be copied as text.
- The app's AI can write down notes and to-dos, find, read and change them in a conversation. Replacing a whole body and deleting for good show a card first.
- Sample data to look around with, removed in one click.
- Notes are kept on this computer. What you paste is sent to the AI model when you press the button that sorts it, and the notes and to-dos that may hold the answer are sent when you ask a question. There are no reminders for due dates.
