//! Tools that only read, and the one that writes a file for the person.
use super::*;
use crate::cx::model::{AXES, CHANNELS};
use crate::cx::util::{mask_name, mask_phone, mask_text};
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

fn tool(name: &str, about: &str, props: Value, need: &[&str], covers: &[&str]) -> Value {
    json!({ "name": name, "description": about, "inputSchema": schema(props, need), "annotations": { "readOnlyHint": true }, "covers": covers })
}

/// The methods of the screens a tool the assistants outside the app have too does the work of.
fn covered(name: &str) -> &'static [&'static str] {
    match name {
        "customer_service_metrics" => &["data.metrics", "data.metric", "board.metrics"],
        "customer_service_query" => &["data.query", "board.ask"],
        "customer_service_records" => &[
            "data.records",
            "data.ai_results",
            "board.records",
            "board.record_stats",
            "board.nl_filter",
        ],
        "customer_service_alerts" => &["alert.alerts", "alert.alert"],
        "customer_service_recommend" => &["assist.recommend", "assist.latest"],
        "customer_service_ask_documents" => &["docs.ask", "docs.question", "docs.passage"],
        "customer_service_search_documents" => &["docs.search"],
        _ => &[],
    }
}

pub fn tools() -> Vec<Value> {
    let limit = |max: i64| json!({ "type": "integer", "minimum": 1, "maximum": max });
    let mut all = crate::mcp::tools();
    for t in all.iter_mut() {
        // A recommendation that is not there yet is asked for.
        t["annotations"] = json!({ "readOnlyHint": t["name"] != "customer_service_recommend" });
        t["covers"] = json!(covered(str_of(t, "name")));
    }
    all.extend([
        tool(
            "customer_service_tasks",
            "The To do tab: open inquiries that are the user's turn (reply), wait for the customer (wait) or are finished (done), with counts. With `id`, one of them with its conversation, reply draft, memo and the link to the original. Contact details of customers are hidden.",
            json!({ "id": text("Inquiry id"), "state": one_of(&["reply", "wait", "done"], "Default: reply"), "limit": limit(200) }),
            &[],
            &["cx.inbox", "cx.task", "cx.auto_tasks", "cx.glance"],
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
            &["cx.tickets", "cx.ticket", "cx.agent_tickets"],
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
            &["cx.summary", "cx.voc", "cx.keywords", "cx.compare", "cx.agents", "cx.staffing", "cx.kpis", "cx.periods", "board.analyze", "board.drill"],
        ),
        tool(
            "customer_service_dashboards",
            "Dashboards, saved views and pinned metrics. With `id`, one dashboard with its panels and their values in a period.",
            join(&[period(), json!({ "id": text("Dashboard id or name") })]),
            &[],
            &["board.overview", "board.board", "board.panel", "board.views", "board.today"],
        ),
        tool(
            "customer_service_alert_rules",
            "Alert rules with their condition, schedule, where they send and how the last run went, and whether Slack is connected. With `try`, how often a rule would have told the user lately, without saving it.",
            json!({ "try": alerts::rule_schema() }),
            &[],
            &["alert.overview", "alert.rules", "alert.rule", "alert.preview_rule", "alert.slack_status"],
        ),
        tool(
            "customer_service_decisions",
            "Decisions that repeat for every new record, such as whether to refund. With `id`, its records with the choice the model suggests and why.",
            json!({ "id": text("Decision id or name"), "status": one_of(&["pending", "decided"], "Default: pending"), "limit": limit(200) }),
            &[],
            &["assist.overview", "assist.decisions", "assist.decision", "assist.judgments"],
        ),
        tool(
            "customer_service_responses",
            "Saved responses to alerts and metrics (recommend) and ideas (ideas). With `id`, one with its options, steps and evidence. customer_service_recommend asks for a new one.",
            json!({ "id": text("Response id"), "kind": one_of(&["recommend", "ideas"], ""), "limit": limit(100) }),
            &[],
            &["assist.recs", "assist.rec"],
        ),
        tool(
            "customer_service_documents",
            "Folders and files answers are looked up in, the FAQ and reply scripts made from inquiries, and earlier questions. With `folders`, the folders of the vaults that can be added.",
            json!({ "folders": { "type": "boolean" } }),
            &[],
            &["docs.overview", "docs.scopes", "docs.vault_folders", "docs.kms_items", "docs.questions"],
        ),
        tool(
            "customer_service_setup",
            "What is connected and how it is set: help desks and their last sync, data sources, objects with their columns, AI properties, agents, inquiry types, quality criteria, rules that make tasks, and approvals that wait.",
            json!({}),
            &[],
            &["cx.overview", "cx.task_rules", "cx.qa_criteria", "cx.types", "cx.template", "cx.jobs", "data.overview", "data.objects", "data.ai_properties", "data.ai_property", "data.approvals", "data.jobs", "assist.object_fields", "docs.kms_sources"],
        ),
        tool(
            "customer_service_settings",
            "How the numbers are counted and the plugin is set: working time and cost of an agent, minutes per inquiry, response targets, words that mean a risk, who the user is among the agents, and where answers and responses look. `plugin` is set in the app's settings. `connected` only says whether a key is there: no assistant reads or changes a key.",
            json!({}),
            &[],
            &["cx.settings"],
        ),
        tool(
            "customer_service_agents",
            "The people who answer inquiries, with their help desk accounts, and the accounts nobody is linked to. Mail addresses are left out.",
            json!({}),
            &[],
            &["cx.people"],
        ),
        tool(
            "customer_service_help_desks",
            "The help desks that can be connected: whether each is, how many inquiries came from it, when it was read and its last runs. Also how many inquiries and orders came from files.",
            json!({}),
            &[],
            &["cx.connectors", "cx.runs", "cx.orders"],
        ),
        tool(
            "customer_service_marks",
            "Days the user marked on the charts of inquiry types, with the note, such as a release or a campaign.",
            json!({}),
            &[],
            &["cx.marks"],
        ),
        tool(
            "customer_service_sources",
            "Data sources: where each comes from, its tables with their columns and rows, and when it was read. With `id`, the first rows of one table, with contact details hidden.",
            json!({ "id": text("Data source id or name"), "table": text("Default: the first one"), "limit": limit(200) }),
            &[],
            &["data.sources", "data.preview"],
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
            "covers": ["cx.export", "board.export_dashboard_csv", "board.export_records_csv", "board.export_panel_csv", "board.exports"],
        }),
    ]);
    all
}

/// The arguments the screens send for a period and a filter. A type, an agent or a product nobody has is refused: an empty
/// list would read as no inquiries.
fn screen(hub: &Hub, args: &Value) -> Out<Value> {
    let mut a = args.clone();
    let today = chrono::Local::now().date_naive();
    match (str_of(args, "from"), str_of(args, "to")) {
        ("", "") => {}
        ("", _) => return Err(tell("`to` needs `from`.")),
        (_, to) => {
            a["preset"] = json!("custom");
            if to.is_empty() {
                a["to"] = json!(today.to_string());
            }
        }
    }
    let used = |key: &str, value: &Value| -> Out<bool> {
        let from = today - chrono::Duration::days(3650);
        let mut all = json!({ "preset": "custom", "from": from.to_string(), "to": today.to_string(), "limit": 1 });
        all[key] = value.clone();
        Ok(ask(hub, "cx", "tickets", all)?["total"]
            .as_i64()
            .is_some_and(|n| n > 0))
    };
    let t = str_of(args, "type");
    if !t.is_empty() {
        let types = json!([["q_type", t]]);
        let list = ask(hub, "cx", "types", json!({}))?["q_type"].clone();
        let listed = list.as_array().is_some_and(|l| l.contains(&json!(t)));
        if !listed && !used("types", &types)? {
            return Err(tell(format!(
                "There is no inquiry type {t}. The types are: {list}"
            )));
        }
        a["types"] = types;
    }
    let who = str_of(args, "person");
    if !who.is_empty() {
        let people = ask(hub, "cx", "people", json!({}))?;
        a["person"] = pick(list_of(&people, "people"), who, "agent")?["id"].clone();
    }
    let product = str_of(args, "product");
    if !product.is_empty() && !used("product", &args["product"])? {
        return Err(tell(format!("No inquiry is about a product {product}.")));
    }
    Ok(a)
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

/// The cells of a table as the user brought it: contact details in any column, and the names in a column of customers.
fn hide_cells(v: &mut Value) {
    // Names of columns in lower case, without spaces and marks.
    const WHO_ENDS: &str = "고객 고객명 이름 성함 성명 구매자 구매자명 주문자 주문자명 수령인 수취인 받는사람 받는분 회원명 예금주 \
        顧客 顧客名 お客様 お客様名 氏名 名前 購入者 注文者 受取人 客户 客户名 客户名称 姓名 顾客 买家 收件人 收货人 联系人 \
        customer customername clientname buyer buyername recipient recipientname contactname fullname firstname lastname";
    const WHO_IS: &str = "name client cliente nombre nombrecompleto nombredelcliente nombredecliente nombrecliente apellido apellidos \
        comprador destinatario nom nomcomplet prénom nomduclient nomclient acheteur destinataire nome nomecompleto nomedocliente \
        nomecliente sobrenome destinatário";
    const PHONE_HAS: &str = "전화 연락처 휴대 핸드폰 폰번호 계좌 카드번호 주민 電話 携帯 口座 电话 手机 \
        phone mobile telef teléf celular móvil accountnumber cardnumber";
    const PHONE_IS: &str = "tel telno fax portable";
    let any = |list: &str, fits: &dyn Fn(&str) -> bool| list.split_whitespace().any(fits);
    let whole = |x: &Value| {
        let n = x.as_f64().filter(|n| *n > 0.0 && n.fract() == 0.0)?;
        Some(format!("{n:.0}"))
    };
    // 010-2… to 010-9… without the 0 that is lost when it is read as a number.
    let mobile = |n: &String| n.len() == 10 && ("102".."11").contains(&n.as_str());

    let names: Vec<String> = list_of(v, "columns")
        .iter()
        .map(|c| {
            let name = c["name"].as_str().or(c.as_str()).unwrap_or_default();
            let name = name.to_lowercase();
            name.chars().filter(|c| c.is_alphanumeric()).collect()
        })
        .collect();
    let hidden: Vec<(bool, bool)> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let who = any(WHO_ENDS, &|w| name.ends_with(w)) || any(WHO_IS, &|w| name == w);
            let phone = any(PHONE_HAS, &|w| name.contains(w)) || any(PHONE_IS, &|w| name == w);
            let rows = list_of(v, "rows").iter();
            let numbers: Vec<String> = rows.filter_map(|r| whole(&r[i])).collect();
            let mobiles = numbers.iter().filter(|n| mobile(n)).count();
            (who, phone || mobiles * 2 > numbers.len())
        })
        .collect();
    let long = |s: &str| s.chars().filter(char::is_ascii_digit).count() >= 7;
    for row in v["rows"].as_array_mut().into_iter().flatten() {
        for (x, (who, phone)) in row.as_array_mut().into_iter().flatten().zip(&hidden) {
            let shown = match x {
                Value::String(s) if *who => mask_name(s),
                Value::String(s) => match mask_text(s) {
                    same if *phone && same == *s && long(s) => mask_phone(s),
                    masked => masked,
                },
                _ => match whole(x) {
                    Some(n) if *phone && long(&n) => mask_phone(&n),
                    _ => continue,
                },
            };
            *x = json!(shown);
        }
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
    let mut a = screen(hub, args)?;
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
    let a = screen(hub, args)?;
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
    let template = ask(hub, "cx", "template", json!({}))?;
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
            "inquiries": cx["tickets"], "help_desks": connectors, "files": cx["files"], "types": cx["types"], "ai": cx["ai"], "labels": template["ai"], "today": cx["flow"],
            "people": people["people"], "me": people["me"], "quality": qa, "task_rules": list_of(&rules, "rules").iter().map(|r| r["rule"].clone()).collect::<Vec<_>>(),
            "sources": data["sources"], "objects": data["objects"], "ai_properties": data["ai_properties"], "approvals": wait["approvals"], "jobs": data["jobs"],
        }),
    )
}

/// The settings of the app's own page, without the ones that are a secret.
const PLUGIN: [&str; 5] = [
    "model",
    "use_app_knowledge",
    "auto_index",
    "save_vault",
    "save_folder",
];

pub(super) fn settings(hub: &Hub) -> Out<Done> {
    let mut v = ask(hub, "cx", "settings", json!({}))?;
    // Null is the list that comes with the plugin.
    let built_in = v["risk_words"].is_null();
    if built_in {
        v["risk_words"] = hub.risk_words().into();
    }
    let people = ask(hub, "cx", "people", json!({}))?;
    let me = list_of(&people, "people")
        .iter()
        .find(|p| p["id"] == people["me"]);
    let docs = ask(hub, "docs", "overview", json!({}))?;
    let responses = ask(hub, "assist", "overview", json!({}))?;
    let slack = ask(hub, "alert", "slack_status", json!({}))?;
    let desks = ask(hub, "cx", "connectors", json!({}))?;
    let mut keys = json!({ "slack": slack["set"] == true && slack["valid"] == true, "postgres": hub.has_postgres() });
    for d in list_of(&desks, "connectors") {
        keys[str_of(d, "kind")] = json!(list_of(d, "secrets").iter().all(|s| s["set"] == true));
    }
    let config = hub.home().config;
    let plugin: Map<String, Value> = PLUGIN
        .iter()
        .filter(|k| !config[**k].is_null())
        .map(|k| (k.to_string(), config[*k].clone()))
        .collect();
    done(
        "The settings.",
        json!({
            "counting": v, "risk_words_built_in": built_in, "me": me.map(|p| json!({ "id": p["id"], "name": p["name"] })),
            "app_knowledge": docs["use_knowledge"], "response_scope": responses["scope"], "plugin": plugin, "connected": keys,
        }),
    )
}

fn agents(hub: &Hub) -> Out<Done> {
    let v = ask(hub, "cx", "people", json!({}))?;
    let accounts: Vec<Value> = list_of(&v, "accounts")
        .iter()
        .map(|a| without(a.clone(), &["email", "ext_id"]))
        .collect();
    let of = |person: &Value| -> Vec<Value> {
        let own = accounts.iter().filter(|a| a["person"] == *person);
        own.map(|a| without(a.clone(), &["person"])).collect()
    };
    let people: Vec<Value> = list_of(&v, "people")
        .iter()
        .map(|p| {
            over(
                p,
                &json!({ "accounts": of(&p["id"]), "me": p["id"] == v["me"] }),
            )
        })
        .collect();
    let free = of(&json!(""));
    done(
        format!(
            "{} agents, {} accounts nobody is linked to",
            people.len(),
            free.len()
        ),
        json!({ "agents": people, "unlinked": free }),
    )
}

fn help_desks(hub: &Hub) -> Out<Done> {
    let v = ask(hub, "cx", "overview", json!({}))?;
    let list: Vec<Value> = list_of(&v, "connectors")
        .iter()
        .map(|c| without(c.clone(), &["secrets", "email"]))
        .collect();
    let on = list.iter().filter(|c| c["enabled"] == true).count();
    done(
        format!("{on} connected"),
        json!({ "help_desks": list, "files": v["files"], "orders": v["orders"] }),
    )
}

pub(super) fn all_marks(hub: &Hub) -> Out<Vec<Value>> {
    let mut all = vec![];
    for axis in AXES {
        let v = ask(hub, "cx", "marks", json!({ "axis": axis }))?;
        let of = list_of(&v, "marks").iter();
        all.extend(of.map(|m| over(m, &json!({ "axis": axis }))));
    }
    Ok(all)
}

fn marks(hub: &Hub) -> Out<Done> {
    let all = all_marks(hub)?;
    done(format!("{} marks", all.len()), json!({ "marks": all }))
}

fn sources(hub: &Hub, args: &Value) -> Out<Done> {
    let all = ask(hub, "data", "sources", json!({}))?;
    let list = list_of(&all, "sources");
    let key = str_of(args, "id");
    if key.is_empty() {
        return done(
            format!("{} data sources", list.len()),
            json!({ "sources": list }),
        );
    }
    let s = pick(list, key, "data source")?;
    let table = match str_of(args, "table") {
        "" => list_of(s, "tables").first(),
        t => list_of(s, "tables").iter().find(|x| x["name"] == t),
    };
    let table = table.ok_or_else(|| tell("This source has no such table."))?;
    let of = json!({ "source": s["id"], "table": table["name"], "limit": args["limit"].as_i64().unwrap_or(20).clamp(1, 200) });
    let mut rows = ask(hub, "data", "preview", of)?;
    hide_cells(&mut rows);
    done(
        format!("{} of {} rows", count(&rows["rows"]), rows["total"]),
        json!({ "source": s, "table": table["name"], "columns": rows["columns"], "rows": rows["rows"], "total": rows["total"] }),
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
    let mut a = screen(hub, args)?;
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
            let mut v = ask(hub, "cx", "tickets", screen(hub, args)?)?;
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
        "customer_service_settings" => settings(hub),
        "customer_service_agents" => agents(hub),
        "customer_service_help_desks" => help_desks(hub),
        "customer_service_marks" => marks(hub),
        "customer_service_sources" => sources(hub, args),
        EXPORT => export(hub, args),
        _ if crate::mcp::tools().iter().any(|t| t["name"] == name) => shared(hub, name, args),
        _ => return Ok(None),
    };
    r.map(Some)
}
