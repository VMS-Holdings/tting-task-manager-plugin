# Changelog

## 0.2.0

- In tting-os, Planned Maintenance has an icon in the Dock, a window of its own and a widget for the desktop. The widget counts the jobs of your fleet that are overdue, the critical ones among them, and what waits for your approval. In its smallest size it shows the most urgent of the three.
- What the app's AI changes shows on the open screen at once, and what you are typing stays. When it deletes what you have open in a window, the window closes and says so. A window in which you have typed something stays open, so that you can copy it.
- The app's AI can now also look up vessels, dockings and port calls, comments, reports and the settings, and add, change and delete them one at a time, ranks and departments too. It can move a part in the tree and delete a file after you agree.
- The app's AI now has separate tools for vessels, parts, definitions, jobs, finished work, new dates, running hours, dockings and port calls, comments, files, ranks, departments and the settings, and says so when something it sends does not fit. An assistant outside the app that used `planned_maintenance_save`, `planned_maintenance_complete`, `planned_maintenance_reschedule`, `planned_maintenance_log_hours` or `planned_maintenance_apply` finds the same work in the new tools.
- Saving ranks and departments keeps those that somebody else added while the settings were open.
- Everything you saved stays as it is.

## 0.1.1

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.
- If a job or a part is deleted while it is open at the side, the side now says that it is already deleted. Before, its old details stayed there with buttons that no longer worked, or a "Try again" that could not help.

## 0.1.0

- First release. Write down once what is done to each part of a ship and how often, and the next date is counted for you: by days, weeks, months or years, running hours, fixed dates, weekdays, the state of a part, a port call or just once. With several cycles, the one that comes first counts.
- The fleet on one screen: overdue and critical jobs of each ship, completions and date changes waiting for approval, visits by outside companies and parts in a bad state.
- A tree of parts for each ship, with the overdue jobs under every part. Jobs that ships share are written once and applied to the ships you choose.
- Finishing a job keeps it in the history and sets the next date. Moving a job needs a reason, and approval when you want it.
- A plan of the year with the number of jobs, the cost, dry docks and port calls. Reports on overdue jobs, running hours, critical parts, part states, history and changes, saved as Excel files.
- Paste a maintenance sheet or a work log and AI turns it into jobs or completions. You check the rows before they are saved, and values that are not in the text are marked. AI also suggests what to do first, sums up the history and makes checklists. When it does not answer, simple rules do what they can.
- The app's AI can look things up, record completions and running hours, and move jobs in a conversation. Approving, taking back a completion and deleting show a card first.
- Made-up sample ships to look around with, removed in one click.
- Everything is kept on this computer. Text you paste is sent to the AI model only to read it. Attached files and photos are never sent.
