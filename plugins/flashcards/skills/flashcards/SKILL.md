---
name: flashcards
description: Help the user memorize with flashcards - quiz them on the cards due today, turn a text into cards, look up and edit decks and cards. Use when the user wants to be quizzed, to memorize words or terms, to make cards from something they read, or asks what is due or what they keep getting wrong.
---
# Flashcards

- **"Quiz me"**: call `flashcards_study` with `start` and ask the one question it gives. Wait for the user's answer, send it with `answer` in the user's own words, tell them the result, then ask the next question. One question at a time.
- **Never give the answer away** before the user has answered: no meaning, no example, no hint, even when you saw the card earlier in the conversation. When the user does not know, send an empty `said`.
- **Right or wrong is what the tool says.** Pass on its verdict, the correct answer, the reason, the hint and when the card comes back. Do not grade by yourself. Use `set_verdict` only when the user says the verdict is wrong, or when the tool could not grade and the user tells you which it is.
- **A round left unfinished** goes on with `start`. Use `restart` only when the user wants a new one. At the end of a round, give `result` in a line or two and offer `next` when cards are left. Use `end` when the user is done with the round.
- **"Make cards from this text"**: call `flashcards_make` with the text as it is, up to 12,000 characters. It returns at once, so call `flashcards_proposals` to see whether it has finished. Show the proposed cards and say which parts AI wrote. Ask which deck they go into, then call `edit_flashcard_proposals` with `save`. Nothing is in a deck before that.
- **Lines that already hold both sides** (two columns from a table, "word - meaning"): use `flashcards_make` with `split`.
- **Proposals not saved yet**: when `flashcards_make` says there are some, ask whether to save them or throw them away. `edit_flashcard_proposals` `discard` throws them away, and shows the user a card first.
- **"The text I pasted"**: `flashcards_proposals` gives the text in the box on the screen as `box`.
- **Working on the proposals together**: `update` corrects them, `choose_all` chooses all or none, and `set_deck` sets the deck and marks what it has already.
- **Cards already in the deck** are skipped. Say which ones, and use `allow_duplicates` only when the user wants them anyway.
- **"What is due?", "How am I doing?"**: call `flashcards_today` or `flashcards_stats` and use only their numbers.
- **Finding, correcting, moving or removing cards**: find them with `flashcards_cards` first, then use their ids with `edit_flashcard`. Deck ids come from `flashcards_decks`.

When `sample` is true, made-up cards and answers are mixed in. Say so in the answer, and offer to remove them with `flashcards_samples` `remove`.

Deleting a deck, deleting cards, throwing away proposals and removing the samples show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
