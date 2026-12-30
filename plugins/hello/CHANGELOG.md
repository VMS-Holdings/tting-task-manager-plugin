# Changelog

## 0.6.0

- You can stop waiting while AI reads, and go on writing.
- Greetings you discard can be brought back right after.
- A deleted greeting comes back with Undo also when another one was saved in between.
- An error stays on the screen until you close it or go on.
- The list shows whom each greeting is for, and a long greeting is shown whole while you check it.
- The list shows 200 greetings at first, and older ones with Show more.
- When the assistant wants to delete greetings, the card names every one of them, 20 at most.
- The card on the desktop follows what you write, delete and undo in Hello.
- With the keyboard, you stay where you were when you check, save, delete or undo.

## 0.5.2

- The card on the desktop fills by itself when your greetings could not be read right after the app started, and keeps them when you change the language.

## 0.5.1

- The assistant has a tool of its own for the sample greetings, apart from the one that changes yours.

## 0.5.0

- In tting-os you can put a card with your latest greetings on the desktop. Press a line to open Hello.
- The assistant can read every greeting you kept, however many there are, and change the words of one.

## 0.4.0

- The app's assistant can see which buttons are on this screen and press them for you. It asks you each time before it removes something.
- What the assistant changes shows on the open screen at once. What you are typing stays as it is.
- The assistant can greet someone in its own words. Pressing Save twice no longer saves twice.
- In tting-os it has its own icon in the Dock and its own window.

## 0.3.0

- Write who you want to greet, several people at once if you like, and AI makes a greeting for each. You check the rows and save them together. When the AI does not answer, each name between commas becomes a row.
- Greetings stay in a list, also after the app is closed. Saving and deleting can be undone.
- Sample greetings to look around with, removed in one click.
- The app's AI can list greetings and add the sample. Deleting shows a card first.

## 0.2.4

- Greetings are now saved in tting-os too. The plugin reads both the `TTING_TASK_MANAGER_*` and the `TTING_OS_*` variables.

## 0.2.3

- The plugin reads the files, folders and language the app gives it from the `TTING_TASK_MANAGER_*` variables.

## 0.2.2

- The description and the `hello_greet` MCP tool description are reworded.

## 0.2.1

- The greeting notice no longer starts with the plugin name. The app already shows a notice as `<plugin name>: <text>`, so the name appeared twice.

## 0.2.0

- Greetings are counted in the plugin's own SQLite file (`TTING_TASK_MANAGER_PLUGIN_DB`). The table comes from `migrations/0001_greetings.sql`, which the app runs on that file only. `greet` and the `hello_greet` MCP tool return `count`.

## 0.1.1

- The screen follows the app layout: title, a greeting card, the greetings sent and an empty state, in light and dark themes.

## 0.1.0

- First version: `greet` command, a screen and the `hello_greet` MCP tool.
