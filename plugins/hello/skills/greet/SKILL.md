---
name: greet
description: Greet someone with the Hello plugin, list the greetings kept so far, change the words of one, or remove some.
---
# Greet

- **Greeting someone**: call `hello_greet` with the person's name and answer with the text it returns.
- **What was sent**: call `hello_greetings`. When a greeting has `sample: true`, say that it is made up. When `more` is true, call it again with the last id as `before` before you say something is not there.
- **Changing the words**: call `hello_edit` with `reword`, the id and the whole new greeting. The answer has the words it had, to put them back.
- **Removing greetings**: find them with `hello_greetings` first, then call `hello_edit` with `delete` and their ids. The user sees a card: do not ask the same thing in the conversation. When the user says no, stop there.
- **Looking around**: `hello_sample` adds a few made-up greetings with `load` and removes them with `clear`.
