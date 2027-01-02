# Changelog

## 0.2.0

- In tting-os, Carbon emissions reporting has an icon in the Dock, a window of its own and a widget for the desktop. The widget shows the EU allowances of the year so far, the year-end forecast and how much is to be fixed. In its smallest size it shows the allowances.
- When the app's AI deletes what you have open, its pane closes and says so. If you had typed something, it stays, and you can save it as new.
- When the data cannot be read again, what you were looking at stays on the screen, and it is tried again by itself.
- The app's AI can now also change a fuel of your own and the slip of LPG.
- The app's AI now has separate tools for ships, reports, fuels, excluded periods, counterparties, statements, files and the sample. It says so when something it sends does not fit instead of leaving it out, and a value it leaves blank no longer empties yours. An assistant outside the app that used `voyage_emissions_add` or `voyage_emissions_edit` finds the same actions in the new tools. Those that add are now called `add_ship`, `add_reports`, `add_offhire`, `add_party` and `add_fuel`.
- A fuel of your own can no longer get the name of a built-in one, such as MGO.
- Everything you saved stays as it is.

## 0.1.3

- When you change the language of the app, the filters above the voyages change with it right away.

## 0.1.2

- After you save something new, the back button of the app no longer opens its empty form.

## 0.1.1

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.0

- First release. Put in the departure, noon and arrival reports of your ships and see how many EU allowances each voyage and each ship needs. UK allowances, the FuelEU balance and penalty, and the CII rating are shown next to them, with an estimate for the end of the year.
- Write one report at a time or a whole voyage at once, or add a CSV file and see what is new, what is overwritten and what could not be read before you save. Voyages are made from the reports.
- Paste a noon report, a log or a bunker receipt and AI splits it into fields. What it guessed is marked, and nothing is saved until you say so. When the AI does not answer, simple rules read the text instead.
- Every voyage shows how it was worked out: tonnes, factor, share and allowances. The numbers are always calculated by the plugin, never by AI.
- Missing fuel, a zero too many in a distance, ports that do not match and other odd reports are listed to be corrected or confirmed. AI can draft the question to the crew for you to copy.
- Record charterers, their share and off-hire periods, and make a statement for a voyage or a period with what each side pays. Its numbers stay as they were; when reports change, you make a new version. Save it as HTML or CSV.
- Yearly totals in the order of the IMO DCS and EU MRV forms.
- The app's AI can read all of this, add reports and make statements in a conversation. Overwriting, confirming a check, changing a statement's status and deleting show a card first.
- Three made-up ships to look around with, removed in one click.
- The results are calculated values that no accredited verifier has checked. Corrections for ice and wind, the double counting of synthetic fuels and the exemptions for small islands and public service routes are not included.
- Records are kept on this computer. Text goes to the AI model only when you ask it to read, match or write something.
