# Changelog

## 0.2.0

- In tting-os the plugin has its own icon and window, and a widget for the desktop: the requests customers want most, with their votes, and how many proposals wait for you. In its smallest size it shows the first request.
- The app's AI can do more of what the screens do: read a CSV file and choose its columns, show the original of a text, show every request of one company, put a summary you have already into the description, and change the description of a proposal.
- Evidence and customer texts now have tools of their own: `edit_feature_request_evidence`, `feature_requests_texts` and `edit_feature_request_text`. `feature_requests_read_text` is gone, and `add` of `edit_feature_request_text` does its work. Instructions you wrote yourself with the old names need the new ones.
- What the AI changes shows on the open screen at once, and what you are typing stays. When it deletes the request or company you have open, the screen says so.
- What you saved with an earlier version stays as it is.

## 0.1.1

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.0

- First release. Paste chats, emails, reviews or meeting notes, or choose a .txt or .csv file, and the AI finds the feature requests in them.
- The same requests come together with the customers' own words as evidence. Nothing counts until you approve it, and an approval can be undone.
- Requests are ordered by votes (people who asked), by the monthly revenue of the companies that asked, or by date.
- The AI sums up the evidence of one request: the shared problem, where customers differ and what to ask before building.
- Requests, evidence and companies can be added, changed, moved, merged and deleted by hand, and through the app's AI.
- Example data to try it with, removed in one click.
