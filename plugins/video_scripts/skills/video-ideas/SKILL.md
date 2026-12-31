---
name: video-ideas
description: Find and sort ideas for the user's next videos - collect titles, model them on a public video or channel, keep or put away. Use when the user asks what to film next, wants video titles, or wants to look at another channel's recent videos.
---
# What to film next

- **What is there**: `video_scripts_ideas` finds by channel, status, source and words. The statuses are new, considering, scripted and archived. Read on until there is no more before you say something is not there.
- **New ideas**: read the channel with `video_scripts_channels`, and the ideas that were kept and put away: more like the first, none like the others. Think of them yourself and add them with `video_scripts_edit_idea` `add`, up to 50 in one call, each with a title, a topic and an angle. Leave out what is there already.
- **Letting the plugin make them**: `make` asks the model of the app. When it is refused because there is no model, write them yourself and use `add`.
- **Modelled on a video or a channel**: `video_scripts_look_up` with an address or an @name reads the public titles, the views, and how many times the usual views of that channel a video has. Borrow how a title is built, not its topic or its words. It reads only what the user names: it cannot search for videos that did well. When the channel cannot be read, ask the user to paste the titles.
- **Better titles for one idea**: write a few that differ in kind (curiosity, a mistake, a hidden story, a contrast, a gain) and let the user choose. Only then `change` the idea, with the `rev` you read.
- **Sorting**: `move` with the ids to considering, new or archived, and `restore` for what was put away. An idea becomes scripted by itself when it gets a script, not with `move`. Say what you moved; it can be moved back.
- **Writing the script**: go on with the skill `video-scripts`.

`delete` shows the user a card. The card is the question: do not ask the same thing in the conversation. To take an idea only out of sight, use `move` to archived.

What has `sample: true` is made up, with the video it is modelled on. Say so when you mention it.
