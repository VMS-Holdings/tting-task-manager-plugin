# Changelog

## 0.2.1

- What you are typing no longer lands in another row when the assistant changes the list at the same moment.
- A box you have already saved shows what the assistant changed in it, and no longer puts your earlier text back.

## 0.2.0

- In tting-os, Tax refund has an icon in the Dock, a window of its own and two widgets for the desktop. "2026 tax estimate" shows what you can expect to get back or still have to pay. "Left to do" shows your open to-dos with their dates, and the papers you still have to get ready. When you hide the amounts, the widgets hide them too.
- The app's AI now has separate tools for income, family, spending, your answers, the note of this year, to-dos, missed deductions, settings and sample data. If an assistant outside the app uses `tax_refund_records` or `tax_refund_edit`, it finds the same things in the new tools.
- The app's AI can now hide or show the amounts on the screen.
- Everything you saved stays as it is.

## 0.1.1

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.0

- First release. See what you can expect to get back, or still have to pay, in Korean income tax on what you earned in 2026. Paste a payslip or a note of what you spent, or add a TXT or CSV file. AI splits it into jobs, 3.3% income, family and spending. You check the rows and save them together, and can undo.
- Before you save, the check shows what the expected refund is now and what it would become. What the AI guessed is marked, amounts that do not match your text are pointed out, and spending that cannot be deducted is left out with the reason. When the AI does not answer, simple rules split the text instead, and you can always enter things by hand.
- Every step from what you earned to the result can be opened, with what was estimated and what could not be counted. With both a salary and 3.3% income, the part for February and the part for May are shown apart.
- Find what you missed: write what happened this year, such as a marriage or a parent living elsewhere, and AI points out up to five deductions you may have left out, each with the words it comes from. Nothing counts until you say it is right and answer what is asked.
- Each deduction shows whether you get it, can still fill it, need to answer something or do not get it, with the reason and how much tax it takes off.
- Try more in a pension account, housing savings, donations or on a card, and see how much less tax there would be. Keep it as a to-do, next to the list of papers to collect.
- The app's AI can add, find and correct records, explain the numbers and try amounts in a conversation. Deleting shows a card first.
- Sample data to look around with, removed in one click.
- The result is an estimate from the numbers you enter. It does not file a tax return and may differ from what your company or the tax office works out.
- Records are kept on this computer. Text is sent to the AI model only when you ask it to sort what you pasted or to find what you missed, with resident registration numbers and account numbers hidden. Saved amounts are not sent when it looks for what you missed.
