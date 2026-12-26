//! The To do tab, labels and quality scores of one inquiry, and bringing new data in.
use super::*;
use crate::cx::model::{AXES, CHANNELS, CONNECTORS};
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
    about: "Writes the reply draft of an inquiry (`save_draft`), its memo and its state in the To do tab, and the rules that say which inquiries become tasks. Nothing here writes to the customer or closes the inquiry in the help desk: the user copies the draft and sends it.",
    acts: &[
        Act::new(
            "save_draft",
            "Saves a reply draft in place of the one there.",
            &["id", "draft"],
            &[],
        ),
        Act::new(
            "new_draft",
            "Has the plugin write the draft again from the user's documents.",
            &["id"],
            &[],
        ),
        Act::new(
            "save_memo",
            "Saves the user's memo in place of the one there.",
            &["id", "memo"],
            &[],
        ),
        Act::new("done", "Finishes the task.", &["id"], &[]),
        Act::new("reopen", "Opens a finished task again.", &["id"], &[]),
        Act::new(
            "send_to_app",
            "Also makes it a task of the app.",
            &["id"],
            &[],
        ),
        Act::new(
            "save_rule",
            "Adds a rule, or changes the one in `id`: only what is in `rule` changes.",
            &["rule"],
            &["id"],
        ),
    ],
    props: || {
        json!({
            "id": text("Inquiry id from customer_service_tasks. For save_rule, rule id from customer_service_setup"),
            "draft": text("The whole reply"),
            "memo": text("The whole memo"),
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
    plan: task,
};

fn task(hub: &Arc<Hub>, act: &str, args: &Value, _: &Say) -> Out<Plan> {
    let id = str_of(args, "id").to_string();
    if act == "save_rule" {
        return task_rule(hub, &id, &args["rule"]);
    }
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

fn task_rule(hub: &Hub, id: &str, given: &Value) -> Out<Plan> {
    let all = ask(hub, "cx", "task_rules", json!({}))?;
    let mut rules: Vec<Value> = list_of(&all, "rules")
        .iter()
        .map(|r| r["rule"].clone())
        .collect();
    if id.is_empty() {
        rules.push(given.clone());
    } else {
        pick(&rules, id, "rule")?;
        rules
            .iter_mut()
            .filter(|r| r["id"] == id || r["name"] == id)
            .for_each(|r| *r = over(r, given));
    }
    Plan::now(move |hub| {
        let v = ask(hub, "cx", "save_task_rules", json!({ "rules": rules }))?;
        done("Saved.", json!({ "rules": v["rules"] }))
    })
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
        ),
        Act::new(
            "check_quality",
            "Scores a conversation against the user's quality criteria.",
            &["id"],
            &[],
        ),
        Act::new(
            "set_score",
            "Changes the score of one criterion, with the reason.",
            &["id", "criterion", "score", "reason"],
            &[],
        ),
    ],
    props: || {
        json!({
            "id": text("Inquiry id"),
            "label": one_of(&LABELS, "sent_in and sent_out: the customer's mood at the start and the end"),
            "value": text("For the three types, one from customer_service_setup. For angry, true or false"),
            "criterion": text("Criterion from the quality score of customer_service_inquiries"),
            "score": { "type": "number" },
            "reason": text("Why, in one line"),
        })
    },
    plan: inquiry,
};

fn inquiry(hub: &Arc<Hub>, act: &str, args: &Value, _: &Say) -> Out<Plan> {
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

pub const DATA: Edit = Edit {
    name: "update_customer_service_data",
    about: "Brings new data in now instead of waiting for its time. It goes on in the background: customer_service_setup says how far it is.",
    acts: &[
        Act::new(
            "sync_help_desk",
            "Reads new inquiries from a connected help desk.",
            &["help_desk"],
            &[],
        ),
        Act::new(
            "sync_sources",
            "Reads the data sources again, or the one in `id`.",
            &[],
            &["id"],
        ),
        Act::new(
            "read_again",
            "Has the model label the inquiries it gave up on.",
            &[],
            &[],
        ),
        Act::new(
            "run_ai_property",
            "Fills an AI property for the records without a value.",
            &["id"],
            &[],
        ),
    ],
    props: || {
        json!({
            "help_desk": one_of(&CONNECTORS, ""),
            "id": text("Data source id or AI property id from customer_service_setup"),
        })
    },
    plan: data,
};

fn data(_: &Arc<Hub>, act: &str, args: &Value, _: &Say) -> Out<Plan> {
    let id = json!({ "id": args["id"] });
    let (section, method, a) = match act {
        "sync_help_desk" => ("cx", "sync", json!({ "kind": args["help_desk"] })),
        "sync_sources" => ("data", "refresh_source", id),
        "run_ai_property" => ("data", "run_ai_property", id),
        _ => {
            return Plan::now(|hub| {
                let hub = hub.clone();
                std::thread::spawn(move || ask(&hub, "cx", "retry_ai", json!({})));
                done("Started.", json!({ "started": true }))
            });
        }
    };
    Plan::now(move |hub| {
        let v = ask(hub, section, method, a)?;
        begun(
            json!({ "started": v["started"], "status": v["status"], "synced_at": v["synced_at"], "error": v["error"] }),
        )
    })
}
