---
name: greet
description: Greet someone with the Hello plugin, list the greetings kept so far, or remove some.
---
# Greet

- **Greeting someone**: call `hello_greet` with the person's name and answer with the text it returns.
- **What was sent**: call `hello_greetings`. When a greeting has `sample: true`, say that it is made up.
- **Removing greetings**: find them with `hello_greetings` first, then call `hello_edit` with `delete` and their ids. The user sees a card: do not ask the same thing in the conversation. When the user says no, stop there.
