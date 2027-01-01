---
name: inquiries
description: Work with customer inquiries in the Customer Service plugin - what to reply to, metric values and trends, alerts and their rules, responses, dashboards, and what the company's documents say.
---
# Customer inquiries

Pick the tool by what is asked. In a conversation inside the app every tool below is there; outside it only `customer_service_metrics`, `_query`, `_records`, `_alerts`, `_recommend`, `_ask_documents` and `_search_documents`.

## Reading

- **What to reply to**: `customer_service_tasks`. With `id` it gives the conversation, the draft with its source and the memo.
- **A number or a trend** (this week's refund inquiries, average first response time): `customer_service_metrics` to find the metric, then `customer_service_query` with its id, `from`, `to` and `grain`. Add `by` to split by a field. Say the unit, compare with `target` when it is set, and use `good_direction` to tell whether a change is good.
- **Which types or words grew, who is busy, how many agents are needed, why a metric moved**: `customer_service_analysis`. When it says `in_progress` or `partial`, the two periods cannot be compared: say so.
- **The inquiries behind a number**: `customer_service_inquiries` with the same period and filters, or `customer_service_records` for other objects.
- **What changed or went wrong**: `customer_service_alerts`, with `status: "new"` for alerts nobody has seen. Say the rule, the value and what it was compared with (`basis`).
- **What to do about it**: `customer_service_recommend` with the `alert_id`, or with a `metric` and a `question`. When the status is `queued` or `running`, wait about a minute and call again with the same arguments. Give each option with its steps, effect, risk and the evidence it rests on. When the status is `empty`, say that no option had enough evidence.
- **A policy or a guide**: `customer_service_ask_documents` with the question as written. Answer only from the returned passages, put the passage number after each sentence like `[1]`, and list the file paths at the end. Use `customer_service_search_documents` to look up a term.
- **What is connected, and names to use in other calls** (objects, columns, types, agents): `customer_service_setup`.

## Changing

- **A reply**: write it with `edit_customer_service_task` `save_draft`, from the conversation and the documents. Nothing is sent to the customer: tell the user to copy it from the To do tab and send it.
- **A rule that tells the user**: try it with `customer_service_alert_rules` `try` first and say how often it would have told them. Then `edit_customer_service_alert_rule` `save_rule`, or `save_slack_rule` when it posts to Slack.
- **A dashboard, a metric, a decision, documents and FAQ**: `edit_customer_service_dashboard`, `_metric`, `_decision`, `_document`, `_article`.
- Actions marked with a card wait for the user. When they do not allow it, stop there and do not try another way.
- Finish a task, acknowledge an alert or record a choice only when the user says so.

Do not make up metrics, alerts, numbers or rules. When nothing fits, say what is missing: help desks and files are connected in the Data tab.
