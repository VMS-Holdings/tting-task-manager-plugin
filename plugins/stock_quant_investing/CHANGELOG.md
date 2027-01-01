# Changelog

## 0.5.0

- In tting-os you can put two cards on the desktop: how the stocks on your watchlist stand in the latest reports, and what your paper account is worth with its return and the orders waiting for you. When the report or the prices are not recent, the card shows their day. Click one to open the plugin there.
- In tting-os it has its own icon in the Dock and its own window.
- The assistant can see which buttons are on this screen and press them for you. It asks you each time before it approves orders, starts the paper account over, adds or removes a model from GitHub, or changes your email for the SEC.
- What the assistant changes shows on the open screen at once. What you are typing stays as it is.
- The assistant can change the note of a stock on your watchlist, read your order sheet and your paper account separately, and read a long House report to its end. `stock_plan` is now `stock_split`, `stock_account`, `edit_stock_account`, `stock_orders` and `edit_stock_orders`; `stock_watchlist` only reads, and `edit_stock_watchlist` changes the list.
- Pressing **Watch** on a stock keeps the note it already has.
- Starting the paper account over and removing a model now ask in a window of the app.
- Names typed in Korean, Japanese or Chinese no longer break off while you search for investors and House trades.
- Your email for the SEC is hidden from the assistant on the screen too.

## 0.4.2

- A stock that has no news summary no longer shows the word "null" above its news.

## 0.4.1

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.
- **Investors** opens the first investor by itself also when you looked at **Paper account** before.
- The form that changes your email for the SEC has a Cancel button, which leaves the email as it was.

## 0.4.0

- **Investors**: what Warren Buffett, Bill Ackman, Cathie Wood and eleven others hold, from the 13F reports their firms file
  with the US Securities and Exchange Commission (SEC): the weight of each stock, what changed since the quarter before and
  what was sold off. Any other firm that files a 13F can be looked up by name.
- The SEC asks for a contact address with every request. The Investors tab asks for your email once, keeps it on your
  computer and sends it only to the SEC.
- **House trades**: the stock trades US House members report. New reports are looked for every hour on weekdays, with an
  alert for all members, only the ones you follow, or none (setting "House trade alerts"). This starts once you open the tab.
- **Paper account**: split a budget the way an investor does, or evenly over your watchlist. 10% stays as cash and one stock
  takes 25% at most unless you change it. Orders wait on a sheet and nothing is bought or sold until you approve it. Approved
  orders are only written into the paper account; none is sent to a broker.
- The app's AI can do the same with `stock_investor`, `stock_congress`, `stock_congress_follow` and `stock_plan`. It cannot
  approve an order by itself: a card asks you first.
- The plugin now also reaches www.sec.gov, data.sec.gov, efts.sec.gov (SEC reports), api.openfigi.com (tickers of the
  reported stocks) and disclosures-clerk.house.gov (House reports), so the app asks you to allow them.

## 0.3.0

- The app's AI can now do what the screen does: make a report now, turn models on and off, add a model from GitHub and
  remove one. It also sees what each model bought on paper and when the next report is due.
- Adding a model from GitHub and removing one show a card first, with the repository, the commit and the packages. No code
  is downloaded or run until you allow it.
- This needs the app version that lets the AI use plugin tools. AI outside the app reads reports and keeps the watchlist
  as before.

## 0.2.3

- The plugin reads the files, folders and language the app gives it from the `TTING_TASK_MANAGER_*` variables.

## 0.2.2

- The `stock_report` MCP tool description is reworded.

## 0.2.1

- `permissions.network` lists only the hosts the plugin reaches instead of `*`: Naver Securities and Yahoo Finance for
  reports, github.com for model sources, release-assets.githubusercontent.com for the Python that uv downloads when
  none is installed, and pypi.org · files.pythonhosted.org for model packages.
- Models can be added only from `https://github.com/` repositories (or a local `file://` one).

## 0.2.0

- Reports, watchlist, schedule state and the quant registry and ledger are kept in the plugin's own SQLite file
  (`migrations/0001_init.sql`). On first start the JSON files of 0.1.x move into it and are renamed to `<name>.migrated`.
  External model sources and venvs stay in `quant/models/`.

## 0.1.0

- First version: daily reports on the largest stocks in Korea (Naver Securities) and the US (Yahoo Finance) with six signals
  (technical, fundamental, quant, flows, news, relative strength), news summaries and translation through the app's model,
  five built-in quant models and models from GitHub at a pinned commit, paper trading with a 14-day rotation,
  reports in a vault, watchlist, MCP tools. Paper trading only; no orders are placed.
