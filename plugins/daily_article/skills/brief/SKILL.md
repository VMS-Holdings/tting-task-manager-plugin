---
name: brief
description: Brief the user on new posts from the blogs they follow, find and follow blogs, and save, make again or delete articles and shorts, using the daily article plugin.
---
# Brief

1. Call `daily_article_recent` (last 7 days unless the user names a period).
2. Group the articles by site. Give each one line from its summary and the source link.
3. When the user asks about one article, call `daily_article_read` with its id and answer from that article only.

# Blogs

- **A blog the user names**: `edit_daily_article_source` with `add` and its address.
- **Blogs about something**: `find` with the interests in the user's words. It takes a few minutes. Then call `daily_article_sources`, show what is in `found` with its reason, and use `add_found` with the ones the user chose.
- **A blog that fails or has gone quiet**: `daily_article_sources` gives `error` and `stale`. Say so before you suggest removing it.

# Articles and shorts

`edit_daily_article_item` saves an article in the vault, makes the video, writes it again or deletes it. Making takes a few minutes and the app tells the user when it is done, so do not wait for it. Removing and deleting show a card first: do not ask the same thing in the conversation.
