# Changelog

## 0.1.7

- What you are typing no longer lands in another row when the assistant changes the list at the same moment.
- A box you have already saved shows what the assistant changed in it, and no longer puts your earlier text back.

## 0.1.6

- In tting-os, Inventory has an icon in the Dock, a window of its own and two widgets for the desktop. "Running low" shows the items at or near their safety stock, the most urgent first. "Latest stock changes" shows what came in and went out last, and today's totals. Pressing a line opens it here.
- What the app's AI changes shows on the open page at once, also in a draft or an item you have open. What you are typing stays. When both of you changed the same draft, attribute or alert settings, you are asked which one to keep.
- The app's AI can now read deleted items and partners, take out an attached file or remove it from a record, take a photo off an item, make missing barcodes and export drafts. It also says so when something it sends does not fit instead of leaving it out.
- The app's AI now has separate tools for records, drafts, items, safety stock, attributes, partners, the alert and sample data. If an assistant outside the app uses `inventory_fix`, `inventory_items`, `inventory_safety` or `inventory_setup`, or changes drafts with `inventory_drafts`, it finds the same things in the new tools.
- Large quantities are written with separators everywhere, and the small round buttons are easier to press.
- Drawings and BOM, Quality & Safety and Equipment maintenance need version 0.2.0 or later to read your stock, and Business overview needs 0.1.4 or later.
- Everything you saved stays as it is.

## 0.1.5

- The assistant can list your own items with their stock, and tell what the stock of a past day was and what it cost.

## 0.1.4

- When you change the language of the app, the page that is open here changes with it right away. What you have typed and not saved stays.

## 0.1.3

- After you save something new, the back button of the app no longer opens its empty form.

## 0.1.2

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.1

- When the Business overview plugin is installed too, it can show the stock of a month and what it cost, to put in there. It gets item names, quantities and purchase prices only, never suppliers, customers, notes, photos or the sample.

## 0.1.0

- Keep items, record what comes in and goes out, and see what is running low.
- Read a delivery note or an order message into a record, and get safety stock suggestions.
- Import and export Excel files, scan barcodes, and get a notice at the times you set.
