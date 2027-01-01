//! The To do tab with the rules that fill it, and labels and quality scores of inquiries.
use super::*;
use crate::cx::model::{AXES, CHANNELS};
use crate::cx::tasks::PRIORITIES;

const LABELS: [&str; 6] = [
    "q_type",
    "service_type",
    "customer_type",
    "angry",
    "sent_in",
    "sent_out",
];

pub const TASK: Edit = Edit {
    name: "edit_customer_service_task",
    about: "Writes the reply draft of an inquiry (`save_draft`), its memo and its state in the To do tab. Nothing here writes to the customer or closes the inquiry in the help desk: the user copies the draft and sends it.",
    acts: &[
        Act::new(
            "save_draft",
            "Saves a reply draft in place of the one there.",
            &["id", "draft"],
            &[],
        )
        .covers(&["cx.save_task"]),
        Act::new(
            "new_draft",
            "Has the plugin write the draft again from the user's documents.",
            &["id"],
            &[],
        )
        .covers(&["cx.task_action"]),
        Act::new(
            "save_memo",
            "Saves the user's memo in place of the one there.",
            &["id", "memo"],
            &[],
        )
        .covers(&["cx.save_task"]),
        Act::new("done", "Finishes the task.", &["id"], &[]).covers(&["cx.task_action"]),
        Act::new("reopen", "Opens a finished task again.", &["id"], &[])
            .covers(&["cx.task_action"]),
        Act::new(
            "send_to_app",
            "Also makes it a task of the app.",
            &["id"],
            &[],
        )
        .covers(&["cx.task_action"]),
    ],
    props: || {
        json!({
            "id": text("Inquiry id from customer_service_tasks"),
            "draft": text("The whole reply"),
            "memo": text("The whole memo"),
        })
    },
    plan: task,
};

pub const TASK_RULE: Edit = Edit {
    name: "edit_customer_service_task_rule",
    about: "Changes the rules that say which inquiries become tasks.",
    acts: &[
        Act::new(
            "save_rule",
            "Adds a rule, or changes the one in `id`: only what is in `rule` changes.",
            &["rule"],
            &["id"],
        )
        .covers(&["cx.save_task_rules"]),
        Act::new(
            "delete_rule",
            "Deletes a rule. The open tasks it made are finished unless another rule takes them.",
            &["id"],
            &[],
        )
        .covers(&["cx.save_task_rules"])
        .asks(),
    ],
    props: || {
        json!({
            "id": text("Rule id or name from customer_service_setup"),
            "rule": object("Every condition given has to fit", json!({
                "name": text(""),
                "enabled": { "type": "boolean" },
                "mine": { "type": "boolean", "description": "Inquiries of the user" },
                "unassigned": { "type": "boolean", "description": "Inquiries nobody has" },
                "types": texts("Inquiry types from customer_service_setup"),
                "channels": { "type": "array", "items": { "type": "string", "enum": CHANNELS } },
                "angry": one_of(&["any", "yes", "no"], ""),
                "wait_min": { "type": "number", "minimum": 0, "description": "Minutes without a reply. 0: any" },
                "tags": texts("Help desk tags"),
                "priority": one_of(&PRIORITIES, ""),
                "due_hours": { "type": "number", "minimum": 0, "description": "Hours until it is due. 0: no due time" },
                "to_app": { "type": "boolean", "description": "Also make them tasks of the app" },
            }), &[]),
        })
    },
    plan: task_rule,
};

fn task(hub: &Arc<Hub>, act: &str, args: &Value, _: &Say) -> Out<Plan> {
    let id = str_of(args, "id").to_string();
    let now = ask(hub, "cx", "task", json!({ "ticket": id })).map_err(|(code, why)| {
        let none = why == plain(&hub.home().texts, "cx", "error.not_found");
        let said = format!("No task has the inquiry id {id}. customer_service_tasks lists the ones there are: open conversations of a connected help desk that a task rule takes. Rows of a file have no task.");
        (code, if none { said } else { why })
    })?;
    let d = &now["draft"];
    if act == "new_draft" && d["edited"] == true && !str_of(d, "text").is_empty() {
        return Err(tell(
            "This draft was written by hand, so it is not replaced. Change it with `save_draft`, or save an empty one first.",
        ));
    }
    let act = act.to_string();
    let args = args.clone();
    Plan::now(move |hub| {
        let (method, a, said) = match act.as_str() {
            "save_draft" => ("save_task", json!({ "draft": args["draft"] }), "Saved."),
            "save_memo" => ("save_task", json!({ "memo": args["memo"] }), "Saved."),
            "new_draft" => ("task_action", json!({ "action": "draft" }), "Written."),
            "send_to_app" => (
                "task_action",
                json!({ "action": "send" }),
                "It is a task of the app too.",
            ),
            "reopen" => ("task_action", json!({ "action": "reopen" }), "Opened."),
            // A message that came after this was read opens it again.
            _ => (
                "task_action",
                json!({ "action": "done", "seen": now["last_at"] }),
                "Finished.",
            ),
        };
        ask(hub, "cx", method, over(&a, &json!({ "ticket": id })))?;
        let v = ask(hub, "cx", "task", json!({ "ticket": id }))?;
        done(
            said,
            json!({ "id": id, "state": v["state"], "draft": v["draft"], "app": v["app"], "ref": v["ref"], "error": v["error"] }),
        )
    })
}

fn task_rule(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let id = str_of(args, "id");
    let given = args["rule"].clone();
    let all = task_rules(hub)?;
    let old = if id.is_empty() {
        None
    } else {
        Some(pick(&all, id, "rule")?.clone())
    };
    if act == "delete_rule" {
        let old = old.unwrap_or_default();
        let made = rows(
            hub,
            "SELECT count(*) FROM cx_task_links WHERE closed = 0 AND rule = ?1",
            str_of(&old, "id"),
        )?;
        let note = say.with("card.task_rule_note", &[("n", made.to_string())]);
        let card = vec![(say.t("card.note"), note)];
        let title = say.named("card.delete_task_rule", str_of(&old, "name"));
        return Plan::ask(title, card, move |hub| {
            let mut rules = task_rules(hub)?;
            rules.retain(|r| r["id"] != old["id"]);
            ask(hub, "cx", "save_task_rules", json!({ "rules": rules }))?;
            done("Deleted.", json!({ "id": old["id"] }))
        });
    }
    Plan::now(move |hub| {
        let mut rules = task_rules(hub)?;
        match &old {
            None => rules.push(given),
            Some(o) => rules
                .iter_mut()
                .filter(|r| r["id"] == o["id"])
                .for_each(|r| *r = over(r, &given)),
        }
        let v = ask(hub, "cx", "save_task_rules", json!({ "rules": rules }))?;
        done("Saved.", json!({ "rules": v["rules"] }))
    })
}

fn task_rules(hub: &Hub) -> Out<Vec<Value>> {
    let all = ask(hub, "cx", "task_rules", json!({}))?;
    let rules = list_of(&all, "rules").iter();
    Ok(rules.map(|r| r["rule"].clone()).collect())
}

pub const INQUIRY: Edit = Edit {
    name: "edit_customer_service_inquiry",
    about: "Corrects what the model said about one inquiry. A correction stays when the model reads the inquiry again.",
    acts: &[
        Act::new(
            "set_label",
            "Sets one label.",
            &["id", "label", "value"],
            &[],
        )
        .covers(&["cx.fix_ai"]),
        Act::new(
            "check_quality",
            "Scores a conversation against the user's quality criteria.",
            &["id"],
            &[],
        )
        .covers(&["cx.run_qa"]),
        Act::new(
            "set_score",
            "Changes the score of one criterion, with the reason.",
            &["id", "criterion", "score", "reason"],
            &[],
        )
        .covers(&["cx.edit_qa"]),
        Act::new(
            "read_again",
            "Has the model label the inquiries it gave up on.",
            &[],
            &[],
        )
        .covers(&["cx.retry_ai", "cx.classify"]),
        Act::new(
            "remove_imported",
            "Removes every inquiry that came from a file, with its labels and quality score.",
            &["from"],
            &[],
        )
        .covers(&["cx.remove_tickets"])
        .asks(),
    ],
    props: || {
        json!({
            "id": text("Inquiry id"),
            "label": one_of(&LABELS, "sent_in and sent_out: the customer's mood at the start and the end"),
            "value": text("For the three types, one from customer_service_setup. For angry, true or false"),
            "criterion": text("Criterion from the quality score of customer_service_inquiries"),
            "score": { "type": "number" },
            "reason": text("Why, in one line"),
            "from": one_of(&["phone", "csv"], "phone: calls added on the screen. csv: another file"),
        })
    },
    plan: inquiry,
};

fn inquiry(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    if act == "read_again" {
        return Plan::now(|hub| {
            let hub = hub.clone();
            std::thread::spawn(move || ask(&hub, "cx", "retry_ai", json!({})));
            done("Started.", json!({ "started": true }))
        });
    }
    if act == "remove_imported" {
        return remove_imported(hub, str_of(args, "from").to_string(), say);
    }
    let id = str_of(args, "id");
    ask(hub, "cx", "ticket", json!({ "id": id }))?;
    let (method, a) = match act {
        "check_quality" => ("run_qa", json!({ "id": id })),
        "set_score" => ("edit_qa", without_action(args)),
        _ => {
            let (label, value) = (str_of(args, "label"), str_of(args, "value"));
            if AXES.contains(&label) {
                let types = ask(hub, "cx", "types", json!({}))?;
                let of: Vec<&str> = list_of(&types, label)
                    .iter()
                    .filter_map(Value::as_str)
                    .collect();
                if !of.contains(&value) {
                    return Err(tell(format!(
                        "`value` must be one of: {}. The list is changed on the screen.",
                        of.join(", ")
                    )));
                }
            }
            let value = match (label, value) {
                ("angry", "true") => json!(true),
                ("angry", "false") => json!(false),
                ("angry", _) => return Err(tell("`value` for angry must be true or false")),
                (_, v) => json!(v),
            };
            (
                "fix_ai",
                json!({ "id": id, "field": label, "value": value }),
            )
        }
    };
    Plan::now(move |hub| {
        let v = ask(hub, "cx", method, a)?;
        done("Saved.", v)
    })
}

pub(super) fn without_action(args: &Value) -> Value {
    let mut v = args.clone();
    v.as_object_mut().map(|o| o.remove("action"));
    v
}

fn remove_imported(hub: &Hub, from: String, say: &Say) -> Out<Plan> {
    let n = |with: &str| {
        let sql = format!("SELECT count(*) FROM cx_tickets t {with} WHERE t.source = ?1");
        rows(hub, &sql, &from)
    };
    let all = n("")?;
    if all == 0 {
        return Err(tell("No inquiry came from such a file."));
    }
    let card = vec![
        (say.t("card.inquiries"), all.to_string()),
        (
            say.t("card.labelled"),
            n("JOIN cx_ai a ON a.ticket = t.id AND a.at <> ''")?.to_string(),
        ),
        (
            say.t("card.scored"),
            n("JOIN cx_qa q ON q.ticket = t.id")?.to_string(),
        ),
    ];
    let title = say.named("card.remove_imported", &say.t(&format!("cx.conn.{from}")));
    Plan::ask(title, card, move |hub| {
        let v = ask(hub, "cx", "remove_tickets", json!({ "source": from }))?;
        done(format!("{} inquiries removed.", v["removed"]), v)
    })
}
