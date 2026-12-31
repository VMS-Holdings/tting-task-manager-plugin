---
name: brief
description: Brief the user on the daily list of articles from the blogs they follow, tell them how they read, find and follow blogs, and save, make again or delete articles and shorts, using the daily article plugin.
---
# Brief

1. Call `daily_article_recent` with `list: "today"`. It holds up to 40 articles, best first. Use `list: "all"` with `days` when the user names a period.
2. Start with what the user has not opened (`read: "unread"`). Group by `topic`, one line each from the summary with the source link. Say which ones are `fresh` (new to the user) or `deep`.
3. When the user asks about one article, call `daily_article_read` with its id and answer from that article only.

# How the user reads

`daily_article_usage` gives the articles opened, read to the end and time spent, by day, part of the list, blog and topic. Give the numbers with the period they cover. A blog with `state: "going"` is about to be taken off because it is hardly read; `keep` stops that.

# Blogs

- **A blog the user names**: `edit_daily_article_source` with `add` and its address.
- **Blogs about something**: `find` with the interests in the user's words. It takes a few minutes. Then call `daily_article_sources`, show what is in `found` with its reason, and use `add_found` with the ones the user chose.
- **A blog that fails or has gone quiet**: `daily_article_sources` gives `error` and `stale`. Say so before you suggest removing it.
- **A blog that disappeared**: look in `taken_off`. `restore` follows it again and keeps it.

# Articles and shorts

- **One post the user names**: `edit_daily_article_item` with `add` and its address. It goes on the list and is translated.
- **New articles now**: `fetch` of the same tool reads every blog and fills the list again. Articles the user opened leave the list.

The top 10 of the day get a short by themselves. `edit_daily_article_item` makes a `short` for another article, saves an article in the vault, exports the video, writes it again or deletes it. Making takes a few minutes and the app tells the user when it is done, so do not wait for it. Removing and deleting show a card first: do not ask the same thing in the conversation.
