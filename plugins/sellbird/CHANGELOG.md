# Changelog

## 0.1.2

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.
- The boxes for the mailbox password and the key for checking addresses are now left out of what the app's assistant sees on the screen.

## 0.1.1

- When the first OpenStreetMap server refuses a search for companies, Sellbird now asks the second one, up to three times with a pause, instead of giving up. Both are run by volunteers, so a search can still fail.
- If no map server takes the search, the screen says so in your language and points to adding your own list.
- Searching before you allowed what Sellbird may look at now leads to that step.

## 0.1.0

- Installs Sellbird, an open-source program that finds possible customers, writes first emails and answers replies, and works with it inside the app. Sellbird runs on your computer, only while the app is open.
- Every email waits for your approval. You read it in full, change it, approve it or throw it away. If it changed after you read it, it is not approved.
- Setup in four steps: your company (from your website or by hand), a mailbox (Gmail, Naver, Daum or any other with SMTP and IMAP), a key for checking addresses, and what Sellbird may look at. The mailbox is tested before it is saved. Passwords and keys stay in the app's store for secrets.
- Finds companies in OpenStreetMap free of charge, or takes your own list of people.
- Shows conversations with people who replied and tells you when one needs you.
- The app's AI can read all of this and pause sending. Everything else it wants to do, such as approving an email, waits for you on a card that shows the whole email.
- Needs Claude Code or Codex on the computer. Laws about sales emails differ by country; check them before you start.
