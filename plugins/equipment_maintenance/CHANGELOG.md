# Changelog

## 0.2.2

- The names of employees offered here now come from HR records 0.1.3 or later. The app asks you to agree to the connection again when it updates. With an older one no names are offered from there, and what you wrote stays.

## 0.2.1

- What you are typing no longer lands in another row when the assistant changes the list at the same moment.
- A box you have already saved shows what the assistant changed in it, and no longer puts your earlier text back.
- Opening it in the app while an assistant outside the app uses it no longer fails with "database is locked".

## 0.2.0

- In tting-os you can put three widgets on the desktop. "Work to do now" shows late and open work with its due time, "Stopped machines" shows which machines are down and since when, and "Parts to order" shows what to order and by which day. Pressing a line opens it here.
- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the screens, tabs and records you open here.
- When the app's AI changes your preferences while you type a number there, what you type stays and you are told. A comment sent with ⌘Enter no longer stays in the field.
- The app's AI now has separate tools for requests, works, machines, parts, orders, meters, readings, rules, comments, causes, lists, saved filters, preferences and sample data. If an assistant outside the app uses `equipment_maintenance_find`, `equipment_maintenance_read` or the actions of `equipment_maintenance_settings`, it finds the same things in the new tools.
- Taking over items from Inventory needs Inventory 0.1.5 or later.
- Reading your records no longer fails now and then right after the plugin has answered something else.
- Everything you saved stays as it is.

## 0.1.0

- Take breakdown requests, approve them and turn them into repair work. AI fills the form from what someone said, asks a few safe questions first, and compares requests that look alike.
- Keep the work on a to-do list, a table or a calendar, with parts, time and costs. Finishing it takes the parts out of stock and keeps the history of the machine.
- See when a spare part will run out and the last day to order it, make purchase orders and receive them in parts.
- Write down readings such as temperature or current. You are told when they differ from what is usual, and rules can make a request or a work by themselves.
- Reports show the time between breakdowns, the time to repair, availability and what stops your machines.
- Names from Employee records and items from Inventory can be taken over when those plugins are installed.
