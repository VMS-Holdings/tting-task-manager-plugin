# Changelog

## 0.5.1

- The monitor says that which blogs are taken off is always decided by the last 30 days, also while it shows the last 7. What
  is taken off stays the same.
- Fixed: in a narrow window the list of articles was wider than the window when a blog had a long name. The name is cut
  now. Point at a name that is cut to see all of it, in the cards too.
- Fixed: in a narrow window the table of what the list is made of ran out of its box in some languages, such as French.

## 0.5.0

- One list of 40 articles a day in place of a growing pile of shorts. It is kept at 40: 10% from sources or topics you
  have not read, 50% like what you usually open, 40% in depth. Articles you opened, and the ones that had their days,
  move to Earlier.
- The first screen asks what you want to read, finds blogs for it, keeps the ones whose feed opens and fills the list.
  You can still add a blog or one post by its address.
- The 10 articles at the top of the day become shorts (the number is a setting). The rest are translated only. A short
  can be made for any other article with one button.
- 40 articles a day use more of your AI than before. Fewer shorts a day, or another model, use less; both are settings.
- New screens: articles as cards or a list with topics, tags and filters (not opened, opened, read to the end, kind,
  source, with a short, saved, earlier), shorts, sources, and a monitor.
- Every article has a genre (how-to, explainer, case study, research, review, opinion, interview, news, personal story or
  roundup) and up to 5 tags in your language. Press one to see only the articles that have it. Articles from before get
  theirs too, up to 60 a day.
- What came on the list last is marked, and a filter shows only that. A search for blogs can be stopped, and a blog you
  removed can be put back right after.
- In tting-os you can put two cards on the desktop: the articles of the day you have not opened, and how many you read in
  the last 7 days.
- The app's back and forward buttons go through the screens and the articles you opened.
- The monitor shows what you opened, how long and how far you read, the make-up of the list against its goal, and how
  each source and topic is used. All of it is counted and kept on this computer.
- Sources the plugin found itself and you hardly read are taken off, a few a day at most, and others take their place.
  It tells you, and the monitor brings any of them back. Sources you added yourself or marked "Always keep" stay.
- Posts are translated from start to end instead of rewritten short, with their code blocks and the picture of the post
  on the card. Of a very long one only the first part is translated, and the article says so.
- The app's AI can read the list of the day, what was read and how sources are used, and can keep, restore or refresh.
- A note you changed in the vault is left as it is when the article is saved or its video is made again.
- Articles, shorts and blogs from earlier versions stay. The first list is made the first time the plugin runs. When your
  own blogs do not fill it, the list asks what you want to read and looks for more.
- Fixed: a blog could fail to open when its server had closed the connection of the day before.
- Fixed: some articles showed their title twice.
- Fixed: when what is stored cannot be read, the screens and the AI say so. They no longer look empty, and nothing is
  written over it.

## 0.4.0

- The app's AI can now do what the screen does: add a blog, find blogs by interest and follow the ones you choose, look
  for new posts, save an article, make its video, write it again.
- Removing a blog and deleting a short show a card first. Nothing is deleted until you allow it.
- The AI can also see the blogs you follow, which of them fail or have gone quiet, and the script of a short.
- This needs the app version that lets the AI use plugin tools. AI outside the app reads articles and blogs only.

## 0.3.2

- Find blogs: a reason too short to say anything (a model once answered "x") counts as no reason. The blog is asked
  about once more, and if there is still none its latest post titles are shown.

## 0.3.1

- Find blogs: every blog in the list now has a reason. The model is asked to write one even when the latest posts are
  apart from your interests, blogs it leaves without one are asked about once more, and if there is still none the
  latest post titles are shown instead.
- Find blogs: every blog shows how often it posts, including "less than 1 post a month" and "only one dated post".
  Posts dated year 1, 1970 or in the future no longer make a blog look like it almost never posts.
- Adding an address: a blog's front page that marks itself as an article (for example `og:type` = `article`, or one long
  `<article>`) is added as the blog when it has a feed, not as a single post.

## 0.3.0

- Find blogs by interest: write what you want to follow, and the plugin lists blogs whose feed it could open, with the
  date of the latest post, how often they post and one line on why they fit. Only the blogs you tick are added, and
  posts are fetched once afterwards. With no blog yet, this is the first thing on the screen; later it opens from
  "Find more blogs" with your interests filled in and the blogs you already follow left out.
- The model only suggests addresses. The plugin reads each one itself over the public internet, leaves out those without
  a feed, and marks feeds that post more a day than the shorts made per fetch, feeds with no post for 180 days, feeds
  without dates and unofficial mirrors.
- A blog you follow that has had no post for 180 days is marked as inactive.

## 0.2.2

- The plugin reads the files, folders and language the app gives it from the `TTING_TASK_MANAGER_*` variables.

## 0.2.1

- The `daily_article_recent` MCP tool description and the User-Agent of feed requests are updated.

## 0.2.0

- Sources, seen posts, state and articles are kept in the plugin's own SQLite file (`migrations/0001_init.sql`).
  On first start the JSON files of 0.1.x move into it and are renamed to `<name>.migrated`.
  Source text, scene audio and video stay as files in `items/<id>/`.

## 0.1.1

- No subtitles on the shorts. The diagrams use the space instead.

## 0.1.0

- First version: blog and post links, daily fetch, rewritten articles and 60-second vertical shorts with animated diagrams,
  edge-tts narration, 90-day retention, save to a vault, mp4 export with ffmpeg, MCP tools.
