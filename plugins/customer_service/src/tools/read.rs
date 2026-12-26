//! Tools that only read, and the one that writes a file for the person.
use super::*;
use crate::cx::model::{AXES, CHANNELS};
use crate::cx::util::{mask_name, mask_text};
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

const EXPORT: &str = "export_customer_service";
const EXPORT_WAIT: Duration = Duration::from_secs(90);

fn period() -> Value {
    json!({
        "from": text("First day, YYYY-MM-DD"),
        "to": text("Last day, YYYY-MM-DD (inclusive)"),
        "grain": one_of(&["day", "week", "month"], "Without `from` and `to`: day is the last 7 finished days, week the last 8 weeks, month the last 6 months"),
    })
}

fn scope() -> Value {
    json!({
        "channel": one_of(&CHANNELS, "Only this channel"),
        "person": text("Only this agent: person id from customer_service_setup"),
        "type": text("Only this inquiry type"),
        "product": text("Only this product"),
        "keyword": text("Only inquiries with this word"),
        "angry_only": { "type": "boolean" },
    })
}

fn join(parts: &[Value]) -> Value {
    parts.iter().fold(json!({}), |all, p| over(&all, p))
}

fn tool(name: &str, about: &str, props: Value, need: &[&str]) -> Value {
    json!({ "name": name, "description": about, "inputSchema": schema(props, need), "annotations": { "readOnlyHint": true } })
}

pub fn tools() -> Vec<Value> {
    let limit = |max: i64| json!({ "type": "integer", "minimum": 1, "maximum": max });
    let mut all = crate::mcp::tools();
    for t in all.iter_mut() {
        // A recommendation that is not there yet is asked for.
        t["annotations"] = json!({ "readOnlyHint": t["name"] != "customer_service_recommend" });
    }
    all.extend([
        tool(
            "customer_service_tasks",
            "The To do tab: open inquiries that are the user's turn (reply), wait for the customer (wait) or are finished (done), with counts. With `id`, one of them with its conversation, reply draft, memo and the link to the original. Contact details of customers are hidden.",
            json!({ "id": text("Inquiry id"), "state": one_of(&["reply", "wait", "done"], "Default: reply"), "limit": limit(200) }),
            &[],
        ),
        tool(
            "customer_service_inquiries",
            "Inquiries of a period, newest first, with filters. With `id`, one of them: conversation, labels the model gave, response times and quality score. Contact details of customers are hidden.",
            join(&[
                period(),
                scope(),
                json!({ "id": text("Inquiry id"), "sort": one_of(&["newest", "oldest", "handle", "csat", "qa"], "handle: longest first. csat, qa: lowest first"), "limit": limit(100), "offset": { "type": "integer", "minimum": 0 } }),
            ]),
            &[],
        ),
        tool(
            "customer_service_analysis",
            "One view of the Analysis, VOC and Agents tabs for a period and the one before. summary: what stands out. types: inquiry types and how much each grew. keywords: words that grew. agents: per person. staffing: load and agents needed. why: what a change of one metric came from (needs `metric`).",
            join(&[
                period(),
                scope(),
                json!({ "view": one_of(&["summary", "types", "keywords", "agents", "staffing", "why"], ""), "metric": text("For why: metric id or name"),
                    "axis": one_of(&AXES, "For types. Default: q_type"), "sort": one_of(&["surge", "tickets", "handle", "ltv"], "For types. Default: surge") }),
            ]),
            &["view"],
        ),
        tool(
            "customer_service_dashboards",
            "Dashboards, saved views and pinned metrics. With `id`, one dashboard with its panels and their values in a period.",
            join(&[period(), json!({ "id": text("Dashboard id or name") })]),
            &[],
        ),
        tool(
            "customer_service_alert_rules",
            "Alert rules with their condition, schedule, where they send and how the last run went, and whether Slack is connected. With `try`, how often a rule would have told the user lately, without saving it.",
            json!({ "try": alerts::rule_schema() }),
            &[],
        ),
        tool(
            "customer_service_decisions",
            "Decisions that repeat for every new record, such as whether to refund. With `id`, its records with the choice the model suggests and why.",
            json!({ "id": text("Decision id or name"), "status": one_of(&["pending", "decided"], "Default: pending"), "limit": limit(200) }),
            &[],
        ),
        tool(
            "customer_service_responses",
            "Saved responses to alerts and metrics (recommend) and ideas (ideas). With `id`, one with its options, steps and evidence. customer_service_recommend asks for a new one.",
            json!({ "id": text("Response id"), "kind": one_of(&["recommend", "ideas"], ""), "limit": limit(100) }),
            &[],
        ),
        tool(
            "customer_service_documents",
            "Folders and files answers are looked up in, the FAQ and reply scripts made from inquiries, and earlier questions. With `folders`, the folders of the vaults that can be added.",
            json!({ "folders": { "type": "boolean" } }),
            &[],
        ),
        tool(
            "customer_service_setup",
            "What is connected and how it is set: help desks and their last sync, data sources, objects with their columns, AI properties, agents, inquiry types, quality criteria, rules that make tasks, and approvals that wait.",
            json!({}),
            &[],
        ),
        json!({
            "name": EXPORT,
            "description": "Saves a CSV file in the user's download folder. inquiries: conversations of a period with contact details hidden. dashboard: every panel of one dashboard (a zip, needs `id`). records: rows of one object (needs `object`).",
            "inputSchema": schema(
                join(&[
                    period(),
                    scope(),
                    json!({ "what": one_of(&["inquiries", "dashboard", "records"], ""), "id": text("Dashboard id or name"), "object": text("Object id or name"), "q": text("Only records with this text") }),
                ]),
                &["what"],
            ),
            "annotations": { "readOnlyHint": false, "destructiveHint": false },
        }),
    ]);
    all
}

/// The arguments the screens send for a period and a filter.
fn screen(args: &Value) -> Value {
    let mut a = args.clone();
    if a["from"].is_string() || a["to"].is_string() {
        a["preset"] = json!("custom");
    }
    if let Some(t) = args["type"].as_str() {
        a["types"] = json!([["q_type", t]]);
    }
    a
}

/// Names and contact details as the plugin hides them in the tasks it makes. The user's own draft and memo stay.
fn hide(v: &mut Value) {
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                match (k.as_str(), x) {
                    ("draft" | "memo", _) => {}
                    ("customer", Value::String(s)) => *s = mask_name(s),
                    (
                        "text" | "subject" | "title" | "summary" | "ask" | "quote",
                        Value::String(s),
                    ) => *s = mask_text(s),
                    (_, x) => hide(x),
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(hide),
        _ => {}
    }
}

fn without(mut v: Value, keys: &[&str]) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.retain(|k, _| !keys.contains(&k.as_str()));
    }
    v
}

fn count(v: &Value) -> usize {
    v.as_array().map_or(0, Vec::len)
}

/// A tool the assistants outside the app have too: the same answer.
fn shared(hub: &Hub, name: &str, args: &Value) -> Out<Done> {
    let r = crate::mcp::Server::inside(hub.engine(), &hub.home().db).call(name, args);
    let part = |n: usize| r["content"][n]["text"].as_str().unwrap_or_default();
    if r["isError"] == true {
        return Err(tell(part(0)));
    }
    let mut v = serde_json::from_str(part(1)).unwrap_or(Value::Null);
    let section = if name == "customer_service_recommend" {
        "assist"
    } else {
        "alert"
    };
    readable(&hub.home().texts, section, &mut v);
    done(part(0), v)
}

fn dashboards(hub: &Hub, args: &Value) -> Out<Done> {
    let all = ask(hub, "board", "overview", json!({}))?;
    let key = str_of(args, "id");
    if key.is_empty() {
        let list: Vec<Value> = list_of(&all, "dashboards")
            .iter()
            .map(|d| json!({ "id": d["id"], "name": d["name"], "panels": count(&d["panels"]), "updated_at": d["updated_at"] }))
            .collect();
        let said = format!("{} dashboards", list.len());
        return done(
            said,
            json!({ "dashboards": list, "views": all["views"], "pins": all["pins"], "error": all["error"] }),
        );
    }
    let d = pick(list_of(&all, "dashboards"), key, "dashboard")?;
    let mut a = screen(args);
    a["id"] = d["id"].clone();
    let v = ask(hub, "board", "board", a)?;
    done(
        format!(
            "{} {}..{}",
            str_of(d, "name"),
            str_of(&v["range"], "from"),
            str_of(&v["range"], "to")
        ),
        v,
    )
}

fn analysis(hub: &Hub, args: &Value) -> Out<Done> {
    let view = str_of(args, "view");
    let a = screen(args);
    let v = match view {
        "summary" | "agents" | "staffing" | "keywords" => ask(hub, "cx", view, a)?,
        "types" => ask(hub, "cx", "voc", a)?,
        "why" if str_of(args, "metric").is_empty() => return Err(tell("`why` needs `metric`")),
        "why" => ask(hub, "board", "analyze", a)?,
        _ => return Err(tell("`view` is not one this tool has.")),
    };
    let mut v = without(v, &["settings", "bands", "products", "marks", "axes"]);
    hide(&mut v);
    let range = &v["range"];
    let when = if range.is_object() {
        format!(" {}..{}", str_of(range, "from"), str_of(range, "to"))
    } else {
        String::new()
    };
    done(format!("{view}{when}"), v)
}

fn setup(hub: &Hub) -> Out<Done> {
    let cx = ask(hub, "cx", "overview", json!({}))?;
    let data = ask(hub, "data", "overview", json!({}))?;
    let people = ask(hub, "cx", "people", json!({}))?;
    let rules = ask(hub, "cx", "task_rules", json!({}))?;
    let qa = ask(hub, "cx", "qa_criteria", json!({}))?;
    let wait = ask(hub, "data", "approvals", json!({ "status": "pending" }))?;
    let connectors: Vec<Value> = list_of(&cx, "connectors")
        .iter()
        .filter(|c| c["enabled"] == true)
        .map(|c| without(c.clone(), &["secrets", "email", "runs"]))
        .collect();
    let said = format!(
        "{} inquiries, {} help desks, {} data sources, {} approvals wait",
        cx["tickets"],
        connectors.len(),
        count(&data["sources"]),
        data["approvals"]["pending"]
    );
    done(
        said,
        json!({
            "inquiries": cx["tickets"], "help_desks": connectors, "files": cx["files"], "types": cx["types"], "ai": cx["ai"], "today": cx["flow"],
            "people": people["people"], "me": people["me"], "quality": qa, "task_rules": list_of(&rules, "rules").iter().map(|r| r["rule"].clone()).collect::<Vec<_>>(),
            "sources": data["sources"], "objects": data["objects"], "ai_properties": data["ai_properties"], "approvals": wait["approvals"], "jobs": data["jobs"],
        }),
    )
}

fn decisions(hub: &Hub, args: &Value) -> Out<Done> {
    let all = ask(hub, "assist", "overview", json!({}))?;
    let list = list_of(&all, "decisions");
    let key = str_of(args, "id");
    if key.is_empty() {
        return done(
            format!("{} decisions", list.len()),
            json!({ "decisions": list }),
        );
    }
    let d = pick(list, key, "decision")?;
    let mut v = ask(
        hub,
        "assist",
        "judgments",
        json!({ "decision": d["id"], "status": args["status"], "limit": args["limit"].as_u64().unwrap_or(30) }),
    )?;
    hide(&mut v["items"]);
    done(
        format!("{}: {} wait", str_of(d, "name"), v["counts"]["pending"]),
        v,
    )
}

/// Waits for a file the board writes in the background.
fn finished(hub: &Hub, id: &str) -> Out<String> {
    let until = Instant::now() + EXPORT_WAIT;
    loop {
        let all = ask(hub, "board", "exports", json!({}))?;
        let e = list_of(&all, "exports").iter().find(|e| e["id"] == id);
        let e = e.ok_or_else(|| tell("The file was not made."))?;
        if let Some(path) = e["path"].as_str() {
            return Ok(path.into());
        }
        if let Some(why) = e["error"].as_str() {
            return Err(tell(why));
        }
        if Instant::now() > until {
            return Err(tell(
                "The file is still being made. It will be in the exports of the Overview tab.",
            ));
        }
        sleep(Duration::from_millis(200));
    }
}

fn export(hub: &Hub, args: &Value) -> Out<Done> {
    let started = |v: Value| finished(hub, str_of(&v["export"], "id"));
    let mut a = screen(args);
    let path = match str_of(args, "what") {
        "inquiries" => str_of(&ask(hub, "cx", "export", a)?, "path").to_string(),
        "dashboard" => {
            let all = ask(hub, "board", "overview", json!({}))?;
            let key = str_of(args, "id");
            a["id"] = pick(list_of(&all, "dashboards"), key, "dashboard")?["id"].clone();
            started(ask(hub, "board", "export_dashboard_csv", a)?)?
        }
        "records" => {
            let all = ask(hub, "data", "objects", json!({}))?;
            let o = pick(list_of(&all, "objects"), str_of(args, "object"), "object")?;
            let a = json!({ "object": o["id"], "name": o["name"], "q": args["q"] });
            started(ask(hub, "board", "export_records_csv", a)?)?
        }
        _ => return Err(tell("`what` is not one this tool has.")),
    };
    let home = hub.home();
    let file = Path::new(&path)
        .strip_prefix(&home.data)
        .map_err(|_| tell("The file was not made in the plugin's folder."))?;
    Ok(Done {
        said: "Saved.".into(),
        data: json!({}),
        files: vec![file.to_string_lossy().replace('\\', "/")],
    })
}

/// `None` for the tools that change something.
pub fn read(hub: &Hub, name: &str, args: &Value) -> Out<Option<Done>> {
    let id = str_of(args, "id");
    let r = match name {
        "customer_service_tasks" if id.is_empty() => {
            let limit = args["limit"].as_i64().unwrap_or(30);
            let mut v = ask(
                hub,
                "cx",
                "inbox",
                json!({ "state": args["state"], "limit": limit }),
            )?;
            hide(&mut v);
            let n = &v["counts"];
            let said = format!(
                "{} to reply, {} waiting for the customer, {} done",
                n["reply"], n["wait"], n["done"]
            );
            done(said, v)
        }
        "customer_service_tasks" => {
            let mut v = ask(hub, "cx", "task", json!({ "ticket": id }))?;
            hide(&mut v);
            done(str_of(&v, "title").to_string(), v)
        }
        "customer_service_inquiries" if id.is_empty() => {
            let mut v = ask(hub, "cx", "tickets", screen(args))?;
            hide(&mut v);
            done(format!("{} of {}", count(&v["rows"]), v["total"]), v)
        }
        "customer_service_inquiries" => {
            let mut v = ask(hub, "cx", "ticket", json!({ "id": id }))?;
            hide(&mut v);
            done(str_of(&v["ticket"], "subject").to_string(), v)
        }
        "customer_service_analysis" => analysis(hub, args),
        "customer_service_dashboards" => dashboards(hub, args),
        "customer_service_alert_rules" if args["try"].is_object() => {
            let rule = alerts::rule_of(hub, &args["try"])?;
            let v = ask(hub, "alert", "preview_rule", json!({ "rule": rule }))?;
            done(format!("It would have told {} times.", v["count"]), v)
        }
        "customer_service_alert_rules" => {
            let v = ask(hub, "alert", "overview", json!({}))?;
            let slack = &v["slack"];
            done(
                format!(
                    "{} rules, {} new alerts",
                    count(&v["rules"]),
                    v["counts"]["new"]
                ),
                json!({ "rules": v["rules"], "counts": v["counts"], "timezone": v["timezone"],
                    "slack": { "connected": slack["set"] == true && slack["valid"] == true } }),
            )
        }
        "customer_service_decisions" => decisions(hub, args),
        "customer_service_responses" if !id.is_empty() => {
            let v = ask(hub, "assist", "rec", json!({ "id": id }))?;
            done(str_of(&v, "status").to_string(), v)
        }
        "customer_service_responses" => {
            let limit = args["limit"].as_u64().unwrap_or(20);
            let v = ask(
                hub,
                "assist",
                "recs",
                json!({ "kind": args["kind"], "limit": limit }),
            )?;
            done(format!("{} responses", count(&v["recs"])), v)
        }
        "customer_service_documents" => {
            let mut v = ask(hub, "docs", "overview", json!({}))?;
            v["articles"] = ask(hub, "docs", "kms_items", json!({}))?;
            if args["folders"] == true {
                let vaults: Vec<Value> = list_of(&v, "vaults").to_vec();
                v["folders"] = vaults
                    .iter()
                    .map(|n| ask(hub, "docs", "vault_folders", json!({ "vault": n })))
                    .collect::<Result<Vec<_>, _>>()?
                    .into();
            }
            done(
                format!(
                    "{} folders and files, {} articles",
                    count(&v["scopes"]),
                    count(&v["articles"]["items"])
                ),
                v,
            )
        }
        "customer_service_setup" => setup(hub),
        EXPORT => export(hub, args),
        _ if crate::mcp::tools().iter().any(|t| t["name"] == name) => shared(hub, name, args),
        _ => return Ok(None),
    };
    r.map(Some)
}
