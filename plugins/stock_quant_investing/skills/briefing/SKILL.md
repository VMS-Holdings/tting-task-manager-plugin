---
name: briefing
description: Brief the user on today's stock report and the quant models' paper trading, make a report now, and keep the watchlist and the models, using the stock quant investing plugin.
---
# Briefing

1. Call `stock_report` for the market the user asks about (both `kr` and `us` when not named).
2. Lead with the user's watchlist, then the strongest and weakest stocks: name, total signal and the one or two signals that drive it.
3. When the user asks about one stock, call `stock_lookup` and answer from its signals and headlines only.
4. For questions about the models, call `stock_paper`, with `model` for what one of them bought. These are paper trades; never present them as orders or advice.

# Changes

- **A report now**: `stock_run`. It takes several minutes and the app tells the user when it is done, so do not wait for it. `stock_report` says in `next` when the next one is due.
- **Watchlist**: `stock_watchlist` with `add` or `remove`.
- **Models**: `edit_stock_model`. Turn one `on` or `off` when the user asks. `add` runs code from GitHub on the user's computer: use only a repository the user named, and take the full commit sha from its page. Adding and removing show a card first: do not ask the same thing in the conversation.
