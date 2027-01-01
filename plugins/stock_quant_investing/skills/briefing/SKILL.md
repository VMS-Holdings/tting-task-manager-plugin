---
name: briefing
description: Brief the user on today's stock report and the quant models' paper trading, show what a famous investor holds or what US House members traded, split a budget into a paper account, and keep the watchlist and the models, using the stock quant investing plugin.
---
# Briefing

1. Call `stock_report` for the market the user asks about (both `kr` and `us` when not named).
2. Lead with the user's watchlist, then the strongest and weakest stocks: name, total signal and the one or two signals that drive it.
3. When the user asks about one stock, call `stock_lookup` and answer from its signals and headlines only.
4. For questions about the models, call `stock_paper`, with `model` for what one of them bought. These are paper trades; never present them as orders or advice.

# Changes

- **A report now**: `stock_run`. It takes several minutes and the app tells the user when it is done, so do not wait for it. `stock_report` says in `next` when the next one is due.
- **Watchlist**: `edit_stock_watchlist` with `add` or `remove`.
- **Models**: `edit_stock_model`. Turn one `on` or `off` when the user asks. `add` runs code from GitHub on the user's computer: use only a repository the user named, and take the full commit sha from its page. Adding and removing show a card first: do not ask the same thing in the conversation.

# Investors, House trades and the paper account

- **What an investor holds**: `stock_investor` with the person or firm the user named. Say the date the holdings are from and the date they were filed: they are weeks or months old. When it answers that an email for the SEC is needed, tell the user to enter it on the tab the answer names, called as it is there; never ask for the address or type one yourself.
- **What House members traded**: `stock_congress`, with `find` for a member or a ticker. Give the trade date, the filing date and the amount as the range it is. `stock_congress_follow` when the user wants to follow a member.
- **Split a budget**: `stock_split` first, and show its amounts instead of working them out. Leave the user's limits (`cash_pct`, `max_pct`) alone unless the user gives a number, and say when a stock was cut to fit one. `draft` of `edit_stock_orders` writes the order sheet when the user agrees. `add` adds one order by hand; when it answers with `stop`, say which limit it met and how much would fit.
- **Approve**: `approve` of `edit_stock_orders` shows a card with the orders. Call it only when the user asked to approve, and do not ask the same thing in the conversation.
- The account is on paper: no order reaches a broker. Never recommend a stock or say what the user should buy; show the figures and let the user decide.
