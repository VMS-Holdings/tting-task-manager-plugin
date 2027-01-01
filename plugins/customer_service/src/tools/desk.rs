//! How the desk works: type lists, quality criteria, agents, help desks, marked days and the settings numbers are counted with.
use super::*;
use crate::cx::model::{AXES, CHANNELS, CONNECTORS};

const TARGETS: [&str; 8] = [
    "all", "angry", "chat", "kakao", "email", "phone", "web", "other",
];

fn step(old: &Value, new: &Value) -> String {
    format!("{} → {}", show(old), show(new))
}

pub const TYPES: Edit = Edit {
    name: "edit_customer_service_inquiry_types",
    about: "Changes the lists the model labels inquiries from.",
    acts: &[Act::new(
        "save",
        "Puts whole lists in place of the ones there. A list that is not given stays. The model reads the newest inquiries again whose type is no longer on a list.",
        &[],
        &["q_type", "service_type", "customer_type"],
    )
    .covers(&["cx.save_types"])
    .asks()],
    props: || {
        let list = |about: &str| json!({ "type": "array", "items": { "type": "string", "maxLength": 40 }, "maxItems": 20, "description": about });
        json!({
            "q_type": list("Inquiry types: every one, from customer_service_setup with your changes"),
            "service_type": list("Services or products the inquiries are about: every one"),
            "customer_type": list("Kinds of customers: every one"),
        })
    },
    plan: types,
};

fn types(hub: &Arc<Hub>, _: &str, args: &Value, say: &Say) -> Out<Plan> {
    let old = ask(hub, "cx", "types", json!({}))?;
    let new = super::inquiries::without_action(args);
    let mut rows = vec![];
    for axis in AXES {
        let Some(given) = new[axis].as_array() else {
            continue;
        };
        let had = list_of(&old, axis);
        if given.as_slice() != had {
            rows.push((
                say.t(&format!("cx.axis.{axis}")),
                step(&old[axis], &new[axis]),
            ));
        }
    }
    if rows.is_empty() {
        return Err(tell("The lists are the same as the ones there."));
    }
    rows.push((say.t("card.note"), say.t("card.types_note")));
    Plan::ask(say.t("card.change_types"), rows, move |hub| {
        let v = ask(hub, "cx", "save_types", new)?;
        done("Saved.", v)
    })
}

pub const CRITERIA: Edit = Edit {
    name: "edit_customer_service_quality_criteria",
    about: "Changes what conversations are scored against.",
    acts: &[Act::new(
        "save",
        "Changes the criteria: only what is in `criteria` changes, but `items` is the whole list. Conversations are scored again with them.",
        &["criteria"],
        &[],
    )
    .covers(&["cx.save_qa_criteria"])
    .asks()],
    props: || {
        json!({
            "criteria": object("", json!({
                "items": { "type": "array", "description": "Every criterion, in order. One with the `id` or name of an existing one keeps what is not given", "items": object("", json!({
                    "id": text("From customer_service_setup"),
                    "name": text(""),
                    "rule": text("What to check"),
                    "weight": { "type": "number", "minimum": 0, "maximum": 100, "description": "Most points it gives. All together are usually 100" },
                    "good": text("A good example"),
                    "bad": text("A bad example"),
                    "bands": text("What each score means"),
                }), &[]) },
                "forbidden": texts("Phrases an agent must not use: every one"),
                "penalty": { "type": "number", "minimum": 0, "maximum": 100, "description": "Points off for each such phrase" },
                "context": { "type": "boolean", "description": "The model judges from the context whether a phrase is really forbidden there" },
                "target": one_of(&TARGETS, "Which conversations are scored"),
                "start": one_of(&["closed", "manual"], "closed: each one when it is closed"),
            }), &[]),
        })
    },
    plan: criteria,
};

fn criteria(hub: &Arc<Hub>, _: &str, args: &Value, say: &Say) -> Out<Plan> {
    let now = ask(hub, "cx", "qa_criteria", json!({}))?;
    let old = &now["criteria"];
    let given = &args["criteria"];
    let mut new = over(old, given);
    let had = list_of(old, "items");
    let like = |x: &Value| {
        let by = |k: &str| {
            had.iter()
                .find(|o| !str_of(x, k).is_empty() && o[k] == x[k])
        };
        by("id").or_else(|| by("name"))
    };
    if given["items"].is_array() {
        let mut items = vec![];
        for x in list_of(given, "items") {
            if !str_of(x, "id").is_empty() && like(x).is_none_or(|o| o["id"] != x["id"]) {
                return Err(tell(format!(
                    "There is no criterion with the id {}.",
                    x["id"]
                )));
            }
            let x = like(x).map_or_else(|| x.clone(), |o| over(o, x));
            if str_of(&x, "name").is_empty() {
                return Err(tell("A new criterion needs a `name`."));
            }
            items.push(x);
        }
        new["items"] = items.into();
    }
    let parts = ["name", "rule", "weight", "good", "bad", "bands"];
    let label = |k: &str| say.t(&format!("cx.qa.{k}"));
    let mut rows = vec![];
    for x in list_of(&new, "items") {
        match had.iter().find(|o| o["id"] == x["id"]) {
            None => rows.push((
                say.t("card.added"),
                format!("{} · {}", show(&x["name"]), show(&x["weight"])),
            )),
            Some(o) => rows.extend(parts.iter().filter(|k| !same(&o[**k], &x[**k])).map(|k| {
                (
                    format!("{} · {}", show(&o["name"]), label(k)),
                    step(&o[*k], &x[*k]),
                )
            })),
        }
    }
    let gone = had
        .iter()
        .filter(|o| !list_of(&new, "items").iter().any(|x| x["id"] == o["id"]));
    rows.extend(gone.map(|o| (say.t("card.removed"), show(&o["name"]))));
    let rest = ["forbidden", "penalty", "context", "target", "start"];
    rows.extend(
        rest.iter()
            .filter(|k| !same(&old[**k], &new[**k]))
            .map(|k| (label(k), step(&old[*k], &new[*k]))),
    );
    if rows.is_empty() {
        return Err(tell(
            "Nothing in `criteria` is different from what is there.",
        ));
    }
    rows.push((say.t("card.note"), say.t("card.criteria_note")));
    Plan::ask(say.t("card.change_criteria"), rows, move |hub| {
        let v = ask(hub, "cx", "save_qa_criteria", json!({ "criteria": new }))?;
        done("Saved.", v)
    })
}

pub const AGENT: Edit = Edit {
    name: "edit_customer_service_agent",
    about: "Changes the people who answer inquiries and which help desk accounts are theirs.",
    acts: &[
        Act::new(
            "save",
            "Adds an agent, or changes the one in `id`: only what is in `agent` changes.",
            &["agent"],
            &["id"],
        )
        .covers(&["cx.save_person"]),
        Act::new(
            "link_account",
            "Changes an account: whose it is, what it is and whether it counts. Only what is given changes. An empty `id` links it to nobody.",
            &["account"],
            &["id", "kind", "excluded"],
        )
        .covers(&["cx.link_account"]),
        Act::new(
            "merge",
            "Moves every account of the agent in `id` to the one in `into` and removes the first.",
            &["id", "into"],
            &[],
        )
        .covers(&["cx.merge_person"])
        .asks(),
    ],
    props: || {
        json!({
            "id": text("Agent id or name from customer_service_agents"),
            "into": text("Agent id or name"),
            "account": text("Account id from customer_service_agents"),
            "kind": one_of(&["agent", "bot", "system"], ""),
            "excluded": { "type": "boolean", "description": "Left out of the numbers" },
            "agent": object("", json!({
                "name": text(""),
                "affiliation": one_of(&["inhouse", "outsource"], ""),
                "vendor": text("Company of an outsourced agent"),
                "excluded": { "type": "boolean", "description": "Left out of the numbers" },
            }), &[]),
        })
    },
    plan: agent,
};

fn agent(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let all = ask(hub, "cx", "people", json!({}))?;
    let (people, accounts) = (list_of(&all, "people"), list_of(&all, "accounts"));
    let id = str_of(args, "id");
    let find = |key: &str| pick(people, key, "agent").cloned();
    match act {
        "link_account" => {
            let key = str_of(args, "account");
            let old = accounts.iter().find(|a| a["id"] == key);
            let old = old.ok_or_else(|| tell(format!("There is no account with the id {key}.")))?;
            let person = match args["id"].as_str() {
                None => old["person"].clone(),
                Some(_) if id.is_empty() => json!(""),
                Some(_) => find(id)?["id"].clone(),
            };
            let mut a = json!({ "account": key, "person": person, "kind": old["kind"], "excluded": old["excluded"] });
            a = over(
                &a,
                &json!({ "kind": args["kind"].as_str().unwrap_or(str_of(old, "kind")), "excluded": args["excluded"].as_bool().unwrap_or(old["excluded"] == true) }),
            );
            Plan::now(move |hub| {
                ask(hub, "cx", "link_account", a.clone())?;
                done("Saved.", a)
            })
        }
        "merge" => {
            let (from, into) = (find(id)?, find(str_of(args, "into"))?);
            if from["id"] == into["id"] {
                return Err(tell("`id` and `into` are the same agent."));
            }
            let n = accounts
                .iter()
                .filter(|a| a["person"] == from["id"])
                .count();
            let rows = vec![
                (say.t("cx.ui.accounts"), n.to_string()),
                (say.t("card.note"), say.t("card.merge_note")),
            ];
            let names = [
                ("from", str_of(&from, "name").to_string()),
                ("into", str_of(&into, "name").to_string()),
            ];
            let a = json!({ "from": from["id"], "into": into["id"] });
            Plan::ask(say.with("card.merge_agent", &names), rows, move |hub| {
                ask(hub, "cx", "merge_person", a)?;
                done("Merged.", into)
            })
        }
        _ => {
            let old = if id.is_empty() { json!({}) } else { find(id)? };
            let new = over(&old, &args["agent"]);
            Plan::now(move |hub| {
                let v = ask(hub, "cx", "save_person", json!({ "person": new }))?;
                done("Saved.", v)
            })
        }
    }
}

pub const HELP_DESK: Edit = Edit {
    name: "edit_customer_service_help_desk",
    about: "Brings new inquiries in now instead of waiting for their time, or disconnects a help desk. Reading goes on in the background: customer_service_help_desks says how far it is. The user connects one in the Data tab, because it takes a key no assistant sees.",
    acts: &[
        Act::new(
            "sync_help_desk",
            "Reads new inquiries from a connected help desk.",
            &["help_desk"],
            &[],
        )
        .covers(&["cx.sync"]),
        Act::new(
            "disconnect",
            "Stops reading a help desk. The inquiries read so far stay, and the user has to connect it again.",
            &["help_desk"],
            &[],
        )
        .covers(&["cx.disconnect"])
        .asks(),
    ],
    props: || json!({ "help_desk": one_of(&CONNECTORS, "") }),
    plan: help_desk,
};

fn help_desk(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let kind = str_of(args, "help_desk").to_string();
    if act == "sync_help_desk" {
        return Plan::now(move |hub| {
            let v = ask(hub, "cx", "sync", json!({ "kind": kind }))?;
            begun(v)
        });
    }
    let all = ask(hub, "cx", "connectors", json!({}))?;
    let of = list_of(&all, "connectors").iter();
    let c = of.clone().find(|c| c["kind"] == kind.as_str());
    let c = c.filter(|c| c["enabled"] == true);
    let c = c.ok_or_else(|| tell("This help desk is not connected."))?;
    let rows = vec![
        (say.t("card.inquiries"), c["tickets"].to_string()),
        (say.t("card.note"), say.t("card.disconnect_note")),
    ];
    let name = say.t(&format!("cx.conn.{kind}"));
    Plan::ask(say.named("card.disconnect", &name), rows, move |hub| {
        let v = ask(hub, "cx", "disconnect", json!({ "kind": kind }))?;
        done(
            "Disconnected.",
            json!({ "kind": v["kind"], "enabled": v["enabled"] }),
        )
    })
}

pub const MARK: Edit = Edit {
    name: "edit_customer_service_mark",
    about: "Marks a day on the charts of inquiry types, so that a change can be seen next to what caused it.",
    acts: &[
        Act::new(
            "add",
            "Marks a day for one type.",
            &["value", "day", "note"],
            &["axis"],
        )
        .covers(&["cx.save_mark"]),
        Act::new("delete", "Deletes a mark.", &["id"], &[])
            .covers(&["cx.delete_mark"])
            .asks(),
    ],
    props: || {
        json!({
            "id": text("Mark id from customer_service_marks"),
            "axis": one_of(&AXES, "The list `value` is from. Default: q_type"),
            "value": text("The type, from customer_service_setup"),
            "day": text("YYYY-MM-DD"),
            "note": text("What happened that day, in a few words"),
        })
    },
    plan: mark,
};

fn mark(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    if act == "add" {
        let axis = args["axis"].as_str().unwrap_or(AXES[0]);
        let types = ask(hub, "cx", "types", json!({}))?;
        if !list_of(&types, axis).contains(&args["value"]) {
            return Err(tell(format!(
                "`value` must be one of: {}",
                show(&types[axis])
            )));
        }
        let a = over(
            &super::inquiries::without_action(args),
            &json!({ "axis": axis }),
        );
        return Plan::now(move |hub| done("Marked.", ask(hub, "cx", "save_mark", a)?));
    }
    let all = read::all_marks(hub)?;
    let m = pick(&all, str_of(args, "id"), "mark")?;
    let rows = vec![
        (
            say.t(&format!("cx.axis.{}", str_of(m, "axis"))),
            show(&m["value"]),
        ),
        (say.t("card.day"), show(&m["day"])),
        (say.t("card.note"), show(&m["note"])),
    ];
    let id = json!({ "id": m["id"] });
    Plan::ask(say.t("card.delete_mark"), rows, move |hub| {
        ask(hub, "cx", "delete_mark", id.clone())?;
        done("Deleted.", id)
    })
}

pub const SETTINGS: Edit = Edit {
    name: "edit_customer_service_settings",
    about: "Changes the settings customer_service_settings shows. Keys, the model and the folder articles are saved in are set by the user in the app's settings of this plugin.",
    acts: &[
        Act::new(
            "change",
            "Changes how the numbers are counted: only what is in `settings` changes.",
            &["settings"],
            &[],
        )
        .covers(&["cx.save_settings"])
        .asks(),
        Act::new(
            "built_in_words",
            "Goes back to the words that mean a risk the plugin comes with.",
            &[],
            &[],
        )
        .covers(&["cx.save_settings"])
        .asks(),
        Act::new(
            "set_me",
            "Says which agent the user is. An empty `agent`: nobody.",
            &["agent"],
            &[],
        )
        .covers(&["cx.set_me"]),
        Act::new(
            "app_knowledge",
            "Turns looking in the app's own knowledge on or off, for questions about documents.",
            &["on"],
            &[],
        )
        .covers(&["docs.set_option"]),
        Act::new(
            "response_scope",
            "Says what responses and ideas may use: only what is in `scope` changes.",
            &["scope"],
            &[],
        )
        .covers(&["assist.set_scope"]),
        Act::new(
            "test_slack",
            "Posts a test message to the user's Slack.",
            &[],
            &[],
        )
        .covers(&["alert.test_slack"])
        .asks(),
    ],
    props: || {
        let n = |low: f64, high: f64, about: &str| json!({ "type": "number", "minimum": low, "maximum": high, "description": about });
        let each = |low: f64, about: &str| {
            let mut of = Map::new();
            for c in CHANNELS {
                of.insert(
                    c.into(),
                    json!({ "type": "number", "minimum": low, "maximum": 1440 }),
                );
            }
            object(about, of.into(), &[])
        };
        json!({
            "agent": text("Agent id or name from customer_service_agents"),
            "on": { "type": "boolean" },
            "scope": object("", json!({
                "metrics": { "type": "boolean", "description": "Trends and breakdowns of metrics" },
                "knowledge": { "type": "boolean", "description": "The app's own knowledge" },
                "docs_all": { "type": "boolean", "description": "Every folder and file of the Documents tab that is on" },
                "docs": texts("With `docs_all` false: ids of the folders and files, from customer_service_documents"),
            }), &[]),
            "settings": object("", json!({
                "labor_cost": n(0.0, 1e12, "Monthly labor cost of one agent"),
                "work_minutes": n(1.0, 44_640.0, "Minutes one agent works in a month"),
                "hours_per_day": n(0.1, 24.0, "Hours a day an agent answers"),
                "days_per_week": n(0.1, 7.0, ""),
                "shrinkage_pct": n(0.0, 90.0, "Share of the time that goes to meetings and breaks"),
                "headcount": { "type": "integer", "minimum": 0, "maximum": 10_000, "description": "Agents on the team. 0: the ones who answered in the period" },
                "concurrency": each(1.0, "Conversations one agent has at once, by channel"),
                "handle_minutes": each(0.0, "Minutes one inquiry takes, by channel. 0: not known"),
                "person_minutes": { "type": "object", "description": "The same for one agent: agent id and minutes. 0: as the channel", "additionalProperties": { "type": "number", "minimum": 0, "maximum": 1440 } },
                "sla_minutes": each(0.0, "Minutes until the first response should be there, by channel. 0: no target"),
                "close_after_hours": n(0.1, 72.0, "A conversation the help desk does not close counts as closed this long after its last message"),
                "agent_basis": one_of(&["end", "start"], "Whose the inquiry is: end, who closed it. start, who answered first"),
                "qa_low": n(0.0, 100.0, "Quality under this is low"),
                "qa_min_checks": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "An average of fewer scores is shown as uncertain" },
                "spike_pct": n(1.0, 100_000.0, "A type or a word grew when it is up this much"),
                "spike_min": { "type": "integer", "minimum": 1, "description": "And there are at least this many" },
                "ltv_days": n(1.0, 730.0, "Days without an order after which a customer counts as gone"),
                "risk_words": { "type": "array", "items": { "type": "string", "maxLength": 30 }, "maxItems": 40, "description": "Words in an inquiry that mean a risk: every one" },
            }), &[]),
        })
    },
    plan: settings,
};

/// Changed settings in the words of the screen.
fn changed(hub: &Hub, say: &Say, old: &Value, new: &Value) -> Out<Vec<(String, String)>> {
    let people = ask(hub, "cx", "people", json!({}))?;
    let mut rows = vec![];
    for (k, x) in new.as_object().into_iter().flatten() {
        if same(&old[k], x) {
            continue;
        }
        let label = if k == "person_minutes" {
            say.t("cx.col.person_minutes")
        } else {
            say.t(&format!("cx.set.{k}"))
        };
        let Some(of) = x.as_object() else {
            let word = |v: &Value| match v.as_str() {
                Some(b) if k == "agent_basis" => say.t(&format!("cx.set.basis_{b}")),
                _ => show(v),
            };
            rows.push((label, format!("{} → {}", word(&old[k]), word(x))));
            continue;
        };
        for (c, v) in of.iter().filter(|(c, v)| !same(&old[k][c.as_str()], v)) {
            let who = if k == "person_minutes" {
                show(&pick(list_of(&people, "people"), c, "agent")?["name"])
            } else {
                say.t(&format!("cx.channel.{c}"))
            };
            rows.push((format!("{label} · {who}"), step(&old[k][c.as_str()], v)));
        }
    }
    Ok(rows)
}

fn settings(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    match act {
        "set_me" => {
            let id = match str_of(args, "agent") {
                "" => json!(""),
                key => {
                    let all = ask(hub, "cx", "people", json!({}))?;
                    pick(list_of(&all, "people"), key, "agent")?["id"].clone()
                }
            };
            Plan::now(move |hub| {
                let v = ask(hub, "cx", "set_me", json!({ "person": id }))?;
                done("Saved.", v)
            })
        }
        "app_knowledge" => {
            let a = json!({ "use_knowledge": args["on"] });
            Plan::now(move |hub| done("Saved.", ask(hub, "docs", "set_option", a)?))
        }
        "response_scope" => {
            let now = ask(hub, "assist", "overview", json!({}))?;
            let new = over(&now["scope"], &args["scope"]);
            let all = ask(hub, "docs", "scopes", json!({}))?;
            for d in list_of(&args["scope"], "docs") {
                let key = d.as_str().unwrap_or_default();
                if !list_of(&all, "scopes").iter().any(|s| s["id"] == key) {
                    return Err(tell(format!(
                        "There is no folder or file with the id {key}."
                    )));
                }
            }
            Plan::now(move |hub| {
                let v = ask(hub, "assist", "set_scope", json!({ "scope": new }))?;
                done("Saved.", json!({ "before": now["scope"], "now": v }))
            })
        }
        "test_slack" => {
            let text = say.t("alert.msg.test");
            let rows = vec![(say.t("alert.ui.message"), text)];
            Plan::ask(say.t("card.test_slack"), rows, |hub| {
                done(
                    "Posted to Slack.",
                    ask(hub, "alert", "test_slack", json!({}))?,
                )
            })
        }
        _ => {
            let old = ask(hub, "cx", "settings", json!({}))?;
            let new = if act == "change" {
                let mut new = json!({});
                for (k, x) in args["settings"].as_object().into_iter().flatten() {
                    let mut x = x.clone();
                    if let (Some(of), true) = (x.as_object().cloned(), k == "person_minutes") {
                        let all = ask(hub, "cx", "people", json!({}))?;
                        x = json!({});
                        for (who, n) in of {
                            let p = pick(list_of(&all, "people"), &who, "agent")?;
                            x[str_of(p, "id")] = n;
                        }
                    }
                    new[k] = over(&json!({ "v": old[k] }), &json!({ "v": x }))["v"].clone();
                }
                new
            } else if old["risk_words"].is_null() {
                return Err(tell("The words are the ones the plugin comes with."));
            } else {
                json!({ "risk_words": null })
            };
            let mut was = old.clone();
            let mut will = new.clone();
            for v in [&mut was, &mut will] {
                if v.get("risk_words").is_some_and(Value::is_null) {
                    v["risk_words"] = hub.risk_words().into();
                }
            }
            let rows = changed(hub, say, &was, &will)?;
            if rows.is_empty() {
                return Err(tell("The settings are like that already."));
            }
            Plan::ask(say.t("card.change_settings"), rows, move |hub| {
                let now = ask(hub, "cx", "save_settings", json!({ "settings": new }))?;
                done("Saved.", json!({ "before": old, "now": now }))
            })
        }
    }
}
