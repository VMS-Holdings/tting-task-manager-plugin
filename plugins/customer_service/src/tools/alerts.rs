//! Alerts and their rules, responses to them, and decisions that repeat.
use super::inquiries::without_action;
use super::*;
use crate::alert::model::{CHECKS, KINDS, REPORT_PARTS, Rule};
use crate::data::model::FILTER_OPS;
use crate::util::format_value;

pub const ALERT: Edit = Edit {
    name: "edit_customer_service_alert",
    about: "Handles the alerts the rules raised.",
    acts: &[
        Act::new(
            "acknowledge",
            "Marks alerts as seen: the one in `id`, or every new one.",
            &[],
            &["id"],
        )
        .covers(&["alert.ack"]),
        Act::new("make_task", "Makes a task from an alert.", &["id"], &[])
            .covers(&["alert.resend"]),
        Act::new("send_slack", "Posts an alert to Slack.", &["id"], &[])
            .covers(&["alert.resend"])
            .asks(),
    ],
    props: || json!({ "id": text("Alert id from customer_service_alerts") }),
    plan: |hub, act, args, say| raised(hub, act, str_of(args, "id").to_string(), say),
};

pub const ALERT_RULE: Edit = Edit {
    name: "edit_customer_service_alert_rule",
    about: "Changes alert rules. A rule runs on its own schedule once it is saved.",
    acts: &[
        Act::new(
            "save_rule",
            "Adds a rule, or changes the one in `id`: only what is in `rule` changes. For a rule that does not post to Slack.",
            &["rule"],
            &["id"],
        )
        .covers(&["alert.save_rule"]),
        Act::new(
            "save_slack_rule",
            "The same for a rule that posts to Slack.",
            &["rule"],
            &["id"],
        )
        .covers(&["alert.save_rule"])
        .asks(),
        Act::new("turn_on", "Turns a rule on.", &["id"], &[]).covers(&["alert.save_rule"]),
        Act::new("turn_off", "Turns a rule off.", &["id"], &[]).covers(&["alert.save_rule"]),
        Act::new(
            "run_rule",
            "Runs a rule now and sends what it finds to the places of the rule.",
            &["id"],
            &[],
        )
        .covers(&["alert.run_rule"])
        .asks(),
        Act::new("delete_rule", "Deletes a rule.", &["id"], &[])
            .covers(&["alert.delete_rule"])
            .asks(),
    ],
    props: || {
        json!({
            "id": text("Rule id or name from customer_service_alert_rules"),
            "rule": rule_schema(),
        })
    },
    plan: alert_rule,
};

fn filters() -> Value {
    json!({ "type": "array", "items": object("", json!({ "field": text("Column of the object, or ai:<AI property id>"), "op": one_of(&FILTER_OPS, ""), "values": texts("") }), &["field", "op"]) })
}

pub fn rule_schema() -> Value {
    let time = |about: &str| json!({ "type": "string", "pattern": "^\\d\\d:\\d\\d$", "description": about });
    object(
        "",
        json!({
            "name": text(""),
            "kind": one_of(&KINDS, "anomaly: far from its average. threshold: over or under a value. scheduled: the value at a set time. report: several metrics and parts. angry: an angry customer. keyword_spike: a word that grew. combo: threshold and keyword_spike together"),
            "metrics": texts("Metric ids or names. The first one for anomaly, threshold and combo. None for angry and keyword_spike"),
            "filters": filters(),
            "grain": one_of(&["hour", "day", "week"], "What one value covers. Default: day"),
            "baseline": { "type": "integer", "minimum": 2, "maximum": 90, "description": "anomaly: how many earlier values the average has. Default: 14" },
            "method": one_of(&["stddev", "percent"], "anomaly: `value` is standard deviations, or a signed change in percent (-10: 10% down)"),
            "direction": one_of(&["up", "down", "both"], "anomaly with stddev"),
            "op": one_of(&["gt", "lt"], "threshold and combo"),
            "enabled": { "type": "boolean", "description": "Default: true" },
            "value": { "type": "number" },
            "check": one_of(&CHECKS, "When it runs. hourly only for anomaly, threshold and combo; monthly and quarterly only for scheduled and report"),
            "time": time("HH:MM"),
            "weekday": { "type": "integer", "minimum": 1, "maximum": 7, "description": "1 is Monday, for weekly" },
            "window_from": time("hourly: first time of the day, HH:MM"),
            "window_to": time("hourly: last time of the day, HH:MM"),
            "repeat_hours": { "type": "integer", "minimum": 0, "description": "Hours before it tells the same again. 0: always" },
            "dest": object("The app always tells the user. These come on top", json!({ "slack": { "type": "boolean" }, "task": { "type": "boolean" } }), &[]),
            "include": { "type": "array", "items": { "type": "string", "enum": REPORT_PARTS }, "description": "report: parts to add" },
            "keyword": text("keyword_spike and combo: the word. Empty: any"),
            "kw_pct": { "type": "number", "description": "How much the word grew, in percent" },
            "kw_min": { "type": "integer", "description": "Least number of inquiries with it" },
        }),
        &[],
    )
}

fn rules(hub: &Hub) -> Out<Vec<Value>> {
    Ok(list_of(&ask(hub, "alert", "rules", json!({}))?, "rules").to_vec())
}

pub(super) fn metrics(hub: &Hub) -> Out<Vec<Value>> {
    Ok(list_of(&ask(hub, "data", "metrics", json!({}))?, "metrics").to_vec())
}

/// A whole rule from what the assistant gave, checked as the screen checks it.
pub(super) fn rule_of(hub: &Hub, given: &Value) -> Out<Rule> {
    let mut v = given.clone();
    if given["metrics"].is_array() {
        let all = metrics(hub)?;
        v["metrics"] = list_of(given, "metrics")
            .iter()
            .filter_map(Value::as_str)
            .map(|k| Ok(pick(&all, k, "metric")?["id"].clone()))
            .collect::<Out<Vec<_>>>()?
            .into();
    }
    let mut rule: Rule = serde_json::from_value(v).map_err(|e| tell(format!("`rule`: {e}")))?;
    rule.validate()
        .map_err(|e| tell(plain(&hub.home().texts, "alert", &e)))?;
    Ok(rule)
}

fn dest(say: &Say, r: &Rule) -> String {
    let on = [
        ("app", true),
        ("slack", r.dest.slack),
        ("task", r.dest.task),
    ];
    on.iter()
        .filter(|x| x.1)
        .map(|x| say.t(&format!("alert.dest.{}", x.0)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The same words as the rule list of the screen.
fn condition(say: &Say, r: &Rule, unit: &str) -> String {
    let pct = |v: f64| format!("{v}%");
    let t = |key: &str, vars: &[(&str, String)]| say.with(&format!("alert.cond.{key}"), vars);
    let limit = || {
        let key = if r.op == "lt" { "lt" } else { "gt" };
        t(key, &[("value", format_value(r.value, unit, &say.lang))])
    };
    let word = || {
        if r.keyword.is_empty() {
            say.t("alert.ui.any_keyword")
        } else {
            r.keyword.clone()
        }
    };
    match r.kind.as_str() {
        "anomaly" if r.method == "percent" => {
            let base = t(
                &format!("base_{}", r.grain),
                &[("n", r.baseline.to_string())],
            );
            t("percent", &[("base", base), ("value", pct(r.value))])
        }
        "anomaly" => t(
            &format!("stddev_{}", r.direction),
            &[("value", r.value.to_string())],
        ),
        "threshold" => limit(),
        "keyword_spike" => t(
            "keyword_spike",
            &[
                ("keyword", word()),
                ("value", pct(r.kw_pct)),
                ("n", r.kw_min.to_string()),
            ],
        ),
        "combo" => t("combo", &[("metric", limit()), ("keyword", word())]),
        "report" | "angry" => t(&r.kind, &[]),
        _ if r.grain == "week" => t("scheduled_week", &[]),
        _ => t("scheduled_day", &[]),
    }
}

fn schedule(say: &Say, r: &Rule) -> String {
    let days = say.t("card.days");
    let day = days.split(',').nth(r.weekday.max(1) as usize - 1);
    let day = day.unwrap_or_default().to_string();
    say.with(
        &format!("alert.sched.{}", r.check),
        &[("time", r.time.clone()), ("day", day)],
    )
}

fn rows_of(hub: &Hub, say: &Say, r: &Rule) -> Out<Vec<(String, String)>> {
    let all = metrics(hub)?;
    let of: Vec<&Value> = all
        .iter()
        .filter(|m| r.metrics.iter().any(|id| m["id"] == id.as_str()))
        .collect();
    let names: Vec<&str> = of.iter().map(|m| str_of(m, "name")).collect();
    let unit = of.first().map(|m| str_of(m, "unit")).unwrap_or_default();
    let label = |k: &str| say.t(&format!("alert.ui.{k}"));
    let mut rows = vec![
        (label("col_rule"), r.name.clone()),
        (label("col_kind"), say.t(&format!("alert.kind.{}", r.kind))),
    ];
    if !names.is_empty() {
        rows.push((label("col_metric"), names.join(", ")));
    }
    for f in &r.filters {
        rows.push((label("filter"), say.filter(&f.field, &f.op, &f.values)));
    }
    if !r.include.is_empty() {
        let parts: Vec<String> = r
            .include
            .iter()
            .map(|p| say.t(&format!("alert.part.{p}")))
            .collect();
        rows.push((label("include"), parts.join(", ")));
    }
    rows.push((label("col_condition"), condition(say, r, unit)));
    rows.push((label("col_schedule"), schedule(say, r)));
    rows.push((label("col_dest"), dest(say, r)));
    if !r.enabled {
        rows.push((label("col_on"), say.t("card.off")));
    }
    Ok(rows)
}

fn alert_rule(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let key = str_of(args, "id").to_string();
    let old = if key.is_empty() {
        None
    } else {
        Some(pick(&rules(hub)?, &key, "rule")?.clone())
    };
    let given = match act {
        "turn_on" => json!({ "enabled": true }),
        "turn_off" => json!({ "enabled": false }),
        "save_slack_rule" => over(&args["rule"], &json!({ "dest": { "slack": true } })),
        _ => args["rule"].clone(),
    };
    let whole = match &old {
        Some(o) => over(o, &given),
        None => given,
    };
    if act == "run_rule" || act == "delete_rule" {
        let r: Rule = serde_json::from_value(whole).map_err(|e| tell(e.to_string()))?;
        let id = r.id.clone();
        let rows = rows_of(hub, say, &r)?;
        if act == "delete_rule" {
            return Plan::ask(say.named("alert.ui.delete_q", &r.name), rows, move |hub| {
                done(
                    "Deleted.",
                    ask(hub, "alert", "delete_rule", json!({ "id": id }))?,
                )
            });
        }
        return Plan::ask(say.t("card.run_rule"), rows, move |hub| {
            let v = ask(hub, "alert", "run_rule", json!({ "id": id }))?;
            let mut said = format!("Ran: {}.", str_of(&v, "outcome"));
            if let Some(why) = undelivered(&v["alert"]) {
                said = format!("{said} {why}");
            }
            done(said, v)
        });
    }
    let r = rule_of(hub, &whole)?;
    let turned = act.starts_with("turn_");
    // Turning it on starts posts that nobody approved: the rule may have been saved with Slack while it was off.
    if r.dest.slack && ["save_rule", "turn_on"].contains(&act) {
        return Err(tell(
            "This rule posts to Slack. Use `save_slack_rule`, which shows the user a card. With `enabled` true in `rule` it is turned on.",
        ));
    }
    let rows = if turned {
        vec![]
    } else {
        rows_of(hub, say, &r)?
    };
    Plan::ask(say.t("card.slack_rule"), rows, move |hub| {
        let v = ask(hub, "alert", "save_rule", json!({ "rule": r }))?;
        done("Saved.", v)
    })
}

/// Why an alert did not reach a place it was sent to.
fn undelivered(alert: &Value) -> Option<String> {
    let d = list_of(alert, "deliveries")
        .iter()
        .find(|d| d["ok"] == false)?;
    let why = str_of(d, "error");
    Some(format!("Not sent to {}: {why}", str_of(d, "kind")))
}

/// What is done with an alert that was raised.
fn raised(hub: &Hub, act: &str, id: String, say: &Say) -> Out<Plan> {
    if act == "acknowledge" {
        let a = if id.is_empty() {
            json!({ "all": true })
        } else {
            json!({ "id": id })
        };
        return Plan::now(move |hub| {
            let v = ask(hub, "alert", "ack", a)?;
            done(format!("{} marked as seen.", v["acked"]), v)
        });
    }
    let a = ask(hub, "alert", "alert", json!({ "id": id }))?;
    let lines: Vec<&str> = list_of(&a, "summary")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let body = if ["anomaly", "threshold"].contains(&str_of(&a, "kind")) || lines.is_empty() {
        str_of(&a, "text").to_string()
    } else {
        lines.join("\n")
    };
    let rows = vec![
        (say.t("alert.ui.col_rule"), str_of(&a, "title").to_string()),
        (say.t("alert.ui.message"), body),
    ];
    let (kind, said) = if act == "make_task" {
        ("task", "Made a task.")
    } else {
        ("slack", "Posted to Slack.")
    };
    Plan::ask(say.t("card.send_slack"), rows, move |hub| {
        let v = ask(hub, "alert", "resend", json!({ "id": id, "kind": kind }))?;
        let mut last = v.clone();
        last["deliveries"] = list_of(&v, "deliveries")
            .iter()
            .filter(|d| d["kind"] == kind)
            .cloned()
            .collect();
        match undelivered(&last) {
            Some(why) => Err(tell(why)),
            None => done(said, v),
        }
    })
}

pub const RESPONSE: Edit = Edit {
    name: "edit_customer_service_response",
    about: "Ideas for what the team does about an alert or a metric: asks for them, and works on the options of a saved response. Replies to customers are in edit_customer_service_task.",
    acts: &[
        Act::new(
            "ask_ideas",
            "Asks for ideas about a question or a metric. It takes about a minute: read it with customer_service_responses.",
            &["question"],
            &["metric", "extra_metrics"],
        )
        .covers(&["assist.ideas"]),
        Act::new(
            "change_option",
            "Changes the words or the steps of one option.",
            &["id", "n"],
            &["title", "why", "steps", "effect", "risk"],
        )
        .covers(&["assist.update_option"]),
        Act::new(
            "make_task",
            "Makes a task from one option or idea.",
            &["id", "n"],
            &[],
        )
        .covers(&["assist.make_task"]),
        Act::new(
            "delete",
            "Deletes a response or a list of ideas.",
            &["id"],
            &[],
        )
        .covers(&["assist.delete_rec"])
        .asks(),
    ],
    props: || {
        json!({
            "id": text("Response id from customer_service_responses"),
            "n": { "type": "integer", "minimum": 1, "description": "Number of the option or idea" },
            "question": text(""),
            "metric": text("Metric id or name"),
            "extra_metrics": texts("More metrics to look at"),
            "title": text(""), "why": text(""), "effect": text(""), "risk": text(""),
            "steps": texts("Every step, in order"),
        })
    },
    plan: |hub, act, args, say| {
        if act == "delete" {
            return delete_response(hub, str_of(args, "id"), say);
        }
        let method = match act {
            "ask_ideas" => "ideas",
            "change_option" => "update_option",
            _ => "make_task",
        };
        let mut a = without_action(args);
        a["rec"] = args["id"].clone();
        Plan::now(move |hub| done("Done.", ask(hub, "assist", method, a)?))
    },
};

fn delete_response(hub: &Hub, id: &str, say: &Say) -> Out<Plan> {
    let old = ask(hub, "assist", "rec", json!({ "id": id }))?;
    let id = json!({ "id": old["id"] });
    let about = [&old["source"]["question"], &old["context"]["title"]];
    let about = about.into_iter().filter_map(Value::as_str);
    let about = about.into_iter().find(|x| !x.is_empty());
    let mut rows = vec![(
        say.t("assist.ui.title"),
        about.unwrap_or(str_of(&old, "at")).to_string(),
    )];
    let of: Vec<&Value> = ["options", "ideas"]
        .iter()
        .flat_map(|k| list_of(&old, k))
        .collect();
    for o in of {
        let name = [str_of(o, "title"), str_of(o, "idea")].concat();
        rows.push((o["n"].to_string(), name));
    }
    Plan::ask(say.t("card.delete_response"), rows, move |hub| {
        ask(hub, "assist", "delete_rec", id.clone())?;
        done("Deleted.", id)
    })
}

pub const DECISION: Edit = Edit {
    name: "edit_customer_service_decision",
    about: "Changes decisions that repeat for every new record, and records what the user chose.",
    acts: &[
        Act::new(
            "save",
            "Adds a decision, or changes the one in `id`: only what is in `decision` changes.",
            &["decision"],
            &["id"],
        )
        .covers(&["assist.save_decision"]),
        Act::new(
            "add_choice",
            "Adds one choice to a decision.",
            &["id", "choice"],
            &[],
        )
        .covers(&["assist.add_choice"]),
        Act::new(
            "choose",
            "Records the user's choice for one record. Only a choice the user made.",
            &["id", "key", "choice"],
            &[],
        )
        .covers(&["assist.judge"]),
        Act::new("look_again", "Looks for new records now.", &["id"], &[]).covers(&["assist.scan"]),
        Act::new(
            "delete",
            "Deletes a decision with what was chosen.",
            &["id"],
            &[],
        )
        .covers(&["assist.delete_decision"])
        .asks(),
    ],
    props: || {
        json!({
            "id": text("Decision id or name from customer_service_decisions"),
            "key": text("Key of the record"),
            "choice": text(""),
            "decision": object("", json!({
                "name": text(""),
                "object": text("Object id or name from customer_service_setup"),
                "filters": filters(),
                "title_field": text("Column shown as the title of a record"),
                "show": texts("Up to three more columns to show"),
                "choices": texts("Two to twelve choices"),
                "guide": text("What to weigh, in the user's words"),
            }), &[]),
        })
    },
    plan: decision,
};

fn decision(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let key = str_of(args, "id");
    let old = if key.is_empty() {
        json!({})
    } else {
        let all = ask(hub, "assist", "decisions", json!({}))?;
        pick(list_of(&all, "decisions"), key, "decision")?.clone()
    };
    let id = old["id"].clone();
    if act == "delete" {
        let name = str_of(&old, "name");
        let rows = vec![(say.t("alert.ui.name"), name.to_string())];
        return Plan::ask(
            say.named("assist.ui.delete_decision_q", name),
            rows,
            move |hub| {
                let v = ask(hub, "assist", "delete_decision", json!({ "id": id }))?;
                done("Deleted.", v)
            },
        );
    }
    let (method, a, said) = match act {
        "add_choice" => (
            "add_choice",
            json!({ "decision": id, "choice": args["choice"] }),
            "Saved.",
        ),
        "choose" => (
            "judge",
            json!({ "decision": id, "key": args["key"], "choice": args["choice"] }),
            "Saved.",
        ),
        "look_again" => ("scan", json!({ "decision": id }), "Started."),
        _ => {
            let mut d = over(&old, &args["decision"]);
            // The labels are the names of the columns in the lists the person picks from.
            if args["decision"]["show"].is_array() {
                d["show_labels"] = labels(hub, &d)?;
            }
            ("save_decision", json!({ "decision": d }), "Saved.")
        }
    };
    Plan::now(move |hub| {
        let v = ask(hub, "assist", method, a)?;
        if v["started"].is_boolean() {
            return begun(v);
        }
        done(said, v)
    })
}

fn labels(hub: &Hub, d: &Value) -> Out<Value> {
    let all = ask(hub, "data", "objects", json!({}))?;
    let o = pick(list_of(&all, "objects"), str_of(d, "object"), "object")?;
    let name = |c: &Value| {
        list_of(o, "properties")
            .iter()
            .find(|p| p["column"] == *c)
            .map_or_else(|| c.clone(), |p| p["name"].clone())
    };
    Ok(list_of(d, "show").iter().map(name).collect())
}
