---
name: social-enterprise-report
description: Prepare the yearly business report of a certified social enterprise in Korea (사회적기업 사업보고서) - fill its sections from minutes, financial statements and service records, keep the staff list, see what is blank or falls short, draft the texts and save the documents. Use when the user asks about this report, its deadline, what is still missing, or where one of its numbers comes from.
---
# The yearly report

Tool names start with `social_enterprise_report_`. `report` is the year the report is about (it is handed in the next April), or `sample`.

## From start to end

1. `reports`: what there is and the day it is due. No report of the year yet: `edit_report` `create`, which takes over the company, owners, services and staff of the year before. Ask the user to look at what came over.
2. `checks`: what is still open. Work from it, and read it again after changes.
3. Fill the sections, each with its reading tool first and then its changing tool with the `rev` you read: company, owners, articles, support, partners, meetings, reinvestment, finance, services, staff, documents, texts.
4. A text the user gives you (minutes, statements, records): `read_material` saves nothing. Show what it found, above all lines with `flags`, and save what the user wants with the changing tools.
5. Texts of the report: `draft` with `write`, show it with its `unknown` sentences, then `edit_text` `accept`. `look_over` adds findings to `checks`. Texts are written in Korean.
6. `evidence` shows how a number came about. `export` saves the documents in the downloads folder.

## Rules

- Never make up a value: not a head count, an amount, a date or a vulnerable group. Ask, or leave it empty. Empty is not 0. Answer the questions of `answer_check` only with what the user said.
- Birthdays and vulnerable groups of the staff are not given to you: `staff` says only filled, empty or to be checked, and sums. Do not try to work them out. A group the user tells you can be saved.
- Attaching files and uploading the staff workbook are done by the user on the screen.
- Deleting a report, an attached file or a material, a changed sample, and saving the staff list or the evidence show the user a card. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
- Never say that a report passes or conforms. With nothing open, say that nothing more shows in what was typed in, and that the office may see it differently.
- The plugin only prepares. The user hands the report in and signs it themselves.
