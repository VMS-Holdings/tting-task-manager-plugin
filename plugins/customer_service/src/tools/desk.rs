//! Help desks, and the settings numbers are counted with.
use super::*;
use crate::cx::model::{CHANNELS, CONNECTORS};

fn step(old: &Value, new: &Value) -> String {
    format!("{} → {}", show(old), show(new))
}

pub const HELP_DESK: Edit = Edit {
    name: "edit_customer_service_help_desk",
    about: "Brings new inquiries in now instead of waiting for their time. Reading goes on in the background: customer_service_help_desks says how far it is. The user connects and disconnects one in the Data tab.",
    acts: &[Act::new(
        "sync_help_desk",
        "Reads new inquiries from a connected help desk.",
        &["help_desk"],
        &[],
    )
    .covers(&["cx.sync"])],
    props: || json!({ "help_desk": one_of(&CONNECTORS, "") }),
    plan: |_, _, args, _| {
        let kind = json!({ "kind": args["help_desk"] });
        Plan::now(move |hub| begun(ask(hub, "cx", "sync", kind)?))
    },
};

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
