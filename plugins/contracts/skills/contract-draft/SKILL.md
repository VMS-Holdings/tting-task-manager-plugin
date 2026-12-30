---
name: contract-draft
description: Write a new contract from a form or from a description - confidentiality, services, supply, office lease, employment, loan. Use when the user asks to write, draft or prepare a contract or an agreement.
---
# Drafting a contract

All of it is `contracts_draft`; `action` says what to do.

1. `forms` shows the forms there are. When one fits, use it. When the request could mean two or three kinds, ask which one; when it is clear, do not ask.
2. `start` with the `form`. The answer lists the questions with their keys, choices and the text so far.
3. `fill` the answers the user gave: dates as YYYY-MM-DD, money as decimal text, choices by their value. Clauses come and go with the answers, so read what it gives back.
4. **Never make up a name, an amount or a date.** What is missing stays in `gaps`. Tell the user the gaps and ask for the ones that matter, a few at a time.
5. When no form fits, write the contract yourself and keep it with `write`: the title on the first line, each clause on a line of its own with its number, `[   ]` where something is not known.
6. Then offer: `contracts_export` with `what: draft` for a Word file, `review` to go through it, `keep` to put it among the contracts.

- When `free` is true the user changed the text by hand and `fill` is refused. Change it with `write`, starting from the words `get` gives. `reset` goes back to the form and loses those changes; it shows a card.
- `notes` say what does not fit, such as parts that do not add up to 100. Pass them on.
- Do not name articles of law. The draft is a start and not legal advice: say so once.
