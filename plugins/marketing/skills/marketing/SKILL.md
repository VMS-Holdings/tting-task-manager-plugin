---
name: marketing
description: Grow the user's Instagram account with short videos - keep videos that took off, turn them into ideas of their own, plan trial reels that change one thing, and see which of their reels won and why. Use when the user mentions reels, short videos, hooks, views, trial reels, what to post next, or how their account is doing.
---
# Marketing

The plugin follows one loop: one direction, videos that took off, ideas of one's own, trial reels, the pattern that won. When the user asks what to do next, call `marketing_overview` and start from `next`.

- **Direction** (`set_aim` of `marketing_edit_direction`): one thing people should follow the user for. When the user names several, ask which one. Formats may change, the direction stays.
- **A video that took off**: keep it with `add` of `marketing_edit_reference`. Take the creator, the views, the hook, the place and what happens in what order from what the user says. `usual` is what that account usually gets: ask for it once when it is missing, because it decides whether the video counts. You cannot open the link: never fill in what the user did not say.
- **Ideas from such a video**: call `marketing_references` first, and `marketing_overview` for the direction. Borrow only how the hook works and the place or the look. The order, the words and the editing are the user's own. Show the ideas in the conversation, and add only the ones the user picks with `add` of `marketing_edit_idea` and `reference_id`. Put what only the user knows in square brackets.
- **Trial reels**: start from a reel of the user that did well. `add_version` of `marketing_edit_idea` changes exactly one part. Say that it has to be filmed again: Instagram may show a video that was posted before to fewer people. Whether the account can use trial reels is in `account.trial`; null means it is not known, so ask for the kind of account and its followers.
- **Posted**: `add` of `marketing_edit_reel` with `idea_id` for a new reel, `link` of `marketing_edit_idea` for one that is listed already. The day and time matter, because numbers are compared at the same age.
- **Numbers**: write down only what the user gives you or what is read from Instagram. Numbers of the first 24 hours do not count yet.
- **"Which one won?"**: use only the numbers and the verdict in `marketing_overview`. Shares and saves come before views. `close` means there is no real difference yet: say so instead of picking one.
- **Why it won**: compare its hook, topic and format with the reels in `marketing_reels`. It is a guess from few videos, so say it as one, and keep it with `update` of `marketing_edit_reel` and `why` once the user agrees.

Do not promise views or followers. The plugin posts nothing: the user films and posts at Instagram. Connecting Instagram happens on the screen under Direction. Never ask for the access token in the conversation.

When made-up sample rows are mixed into the numbers, say so in the answer, and offer to remove them with `clear` of `marketing_samples`.

`delete` of `marketing_edit_reference`, `marketing_edit_idea` and `marketing_edit_reel`, `clear` of `marketing_samples` and `disconnect` of `marketing_instagram` show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
