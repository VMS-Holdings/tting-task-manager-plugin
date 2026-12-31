---
name: quotes-invoices
description: Write quotes and invoices for a person who works alone, record money that came in and answer who still owes what. Use when the user mentions a quote, an estimate, an invoice, a client who has not paid, or a payment they received.
---
# Quotes and invoices

- **A new quote or invoice**: look for the client with `quotes_invoices_contacts` first and add one with `quotes_invoices_edit_contact` only when there is none. Then call `quotes_invoices_edit_document` with `create`. Take quantities and prices only from what the user said; when a price is missing, ask, or offer what `quotes_invoices_items` with `charged_for` shows was charged before. It is saved as a draft: say so, with its number and total.
- **Turning a quote into an invoice**: `quotes_invoices_edit_document` with `from_quote`. A quote becomes one invoice only.
- **"Who owes me?"**: call `quotes_invoices_unpaid` and use only its numbers. Start with the total and what is overdue, then the oldest one or two. Never add amounts of different currencies together.
- **Money that came in**: find the open invoice with `quotes_invoices_documents`, then `add` with `quotes_invoices_edit_payment`. Less than what is left is a part payment. When two invoices could match, ask which one. For a bank statement, compare its lines with the open invoices and with `quotes_invoices_payments`, so that nothing is written down twice.
- **Something to send**: `quotes_invoices_write_message` writes the subject and the body and `quotes_invoices_make_file` saves the PDF in Downloads. Neither sends anything: tell the user to send it, and mark it as `sent` or `reminded` with `quotes_invoices_edit_document` only after they say it was sent.
- **Voiding, writing off, removing**: `void` and `write_off` of `quotes_invoices_edit_document` keep the invoice and its number, `delete` does not. Prefer voiding an invoice that was sent. A client with documents cannot be deleted: hide them with `quotes_invoices_edit_contact`.
- **Notes**: `quotes_invoices_notes` reads what the user wrote down and what happened to a document or a client, `quotes_invoices_edit_note` adds one.

When `sample` is true, the document is made up. Say so, and offer to remove the sample with `quotes_invoices_sample`.

Some calls show a card to the user. The card is the question: do not ask the same thing in the conversation. When the user says no, stop there.
