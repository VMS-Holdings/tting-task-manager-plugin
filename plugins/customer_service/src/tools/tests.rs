use super::*;
use crate::cx::model::{Message, Ticket};
use crate::cx::util::{fmt, now_local};
use std::collections::HashSet;

/// Every method the screens call, under the tool (and action) that does the same.
const COVERED: [(&str, &[&str]); 57] = [
    (
        "customer_service_tasks",
        &["cx.inbox", "cx.task", "cx.auto_tasks"],
    ),
    (
        "customer_service_inquiries",
        &["cx.tickets", "cx.ticket", "cx.agent_tickets"],
    ),
    (
        "customer_service_analysis",
        &[
            "cx.summary",
            "cx.voc",
            "cx.keywords",
            "cx.compare",
            "cx.agents",
            "cx.staffing",
            "cx.kpis",
            "cx.marks",
            "cx.periods",
            "board.analyze",
            "board.drill",
        ],
    ),
    (
        "customer_service_dashboards",
        &[
            "board.overview",
            "board.board",
            "board.panel",
            "board.views",
            "board.today",
        ],
    ),
    ("customer_service_alerts", &["alert.alerts", "alert.alert"]),
    (
        "customer_service_alert_rules",
        &[
            "alert.overview",
            "alert.rules",
            "alert.rule",
            "alert.preview_rule",
            "alert.slack_status",
        ],
    ),
    (
        "customer_service_decisions",
        &[
            "assist.overview",
            "assist.decisions",
            "assist.decision",
            "assist.judgments",
        ],
    ),
    ("customer_service_responses", &["assist.recs", "assist.rec"]),
    (
        "customer_service_recommend",
        &["assist.recommend", "assist.latest"],
    ),
    (
        "customer_service_documents",
        &[
            "docs.overview",
            "docs.scopes",
            "docs.vault_folders",
            "docs.kms_items",
            "docs.questions",
        ],
    ),
    (
        "customer_service_ask_documents",
        &["docs.ask", "docs.question", "docs.passage"],
    ),
    ("customer_service_search_documents", &["docs.search"]),
    (
        "customer_service_metrics",
        &["data.metrics", "data.metric", "board.metrics"],
    ),
    ("customer_service_query", &["data.query", "board.ask"]),
    (
        "customer_service_records",
        &[
            "data.records",
            "board.records",
            "board.record_stats",
            "board.nl_filter",
            "data.ai_results",
        ],
    ),
    (
        "customer_service_setup",
        &[
            "cx.overview",
            "cx.settings",
            "cx.connectors",
            "cx.runs",
            "cx.people",
            "cx.task_rules",
            "cx.qa_criteria",
            "cx.types",
            "cx.orders",
            "cx.jobs",
            "data.overview",
            "data.sources",
            "data.objects",
            "data.ai_properties",
            "data.ai_property",
            "data.approvals",
            "data.jobs",
            "assist.object_fields",
            "docs.kms_sources",
        ],
    ),
    (
        "export_customer_service",
        &[
            "cx.export",
            "board.export_dashboard_csv",
            "board.export_records_csv",
            "board.export_panel_csv",
            "board.exports",
        ],
    ),
    ("edit_customer_service_task save_draft", &["cx.save_task"]),
    ("edit_customer_service_task done", &["cx.task_action"]),
    (
        "edit_customer_service_task save_rule",
        &["cx.save_task_rules"],
    ),
    ("edit_customer_service_inquiry set_label", &["cx.fix_ai"]),
    (
        "edit_customer_service_inquiry check_quality",
        &["cx.run_qa"],
    ),
    ("edit_customer_service_inquiry set_score", &["cx.edit_qa"]),
    ("update_customer_service_data sync_help_desk", &["cx.sync"]),
    (
        "update_customer_service_data sync_sources",
        &["data.refresh_source"],
    ),
    (
        "update_customer_service_data read_again",
        &["cx.retry_ai", "cx.classify"],
    ),
    (
        "update_customer_service_data run_ai_property",
        &["data.run_ai_property"],
    ),
    (
        "edit_customer_service_alert save_rule",
        &["alert.save_rule"],
    ),
    (
        "edit_customer_service_alert delete_rule",
        &["alert.delete_rule"],
    ),
    ("edit_customer_service_alert run_rule", &["alert.run_rule"]),
    ("edit_customer_service_alert acknowledge", &["alert.ack"]),
    ("edit_customer_service_alert send_slack", &["alert.resend"]),
    (
        "edit_customer_service_response ask_ideas",
        &["assist.ideas"],
    ),
    (
        "edit_customer_service_response change_option",
        &["assist.update_option"],
    ),
    (
        "edit_customer_service_response make_task",
        &["assist.make_task"],
    ),
    (
        "edit_customer_service_decision save",
        &["assist.save_decision"],
    ),
    (
        "edit_customer_service_decision add_choice",
        &["assist.add_choice"],
    ),
    ("edit_customer_service_decision choose", &["assist.judge"]),
    (
        "edit_customer_service_decision look_again",
        &["assist.scan"],
    ),
    (
        "edit_customer_service_decision delete",
        &["assist.delete_decision"],
    ),
    (
        "edit_customer_service_dashboard add",
        &["board.new_dashboard", "board.default_panels"],
    ),
    (
        "edit_customer_service_dashboard save_panel",
        &["board.save_dashboard"],
    ),
    (
        "edit_customer_service_dashboard duplicate",
        &["board.duplicate_dashboard"],
    ),
    (
        "edit_customer_service_dashboard delete",
        &["board.delete_dashboard"],
    ),
    ("edit_customer_service_dashboard pin", &["board.pin"]),
    (
        "edit_customer_service_dashboard save_view",
        &["board.save_view"],
    ),
    (
        "edit_customer_service_dashboard delete_view",
        &["board.delete_view"],
    ),
    ("edit_customer_service_metric change", &["data.save_metric"]),
    (
        "edit_customer_service_metric delete",
        &["data.delete_metric"],
    ),
    (
        "edit_customer_service_document add_folder",
        &["docs.add_scope"],
    ),
    (
        "edit_customer_service_document turn_off",
        &["docs.set_scope"],
    ),
    (
        "edit_customer_service_document read_again",
        &["docs.reindex"],
    ),
    (
        "edit_customer_service_document remove",
        &["docs.remove_scope"],
    ),
    (
        "edit_customer_service_document make_articles",
        &["docs.kms_generate"],
    ),
    (
        "edit_customer_service_document change_article",
        &["docs.kms_update", "docs.kms_regenerate"],
    ),
    (
        "edit_customer_service_document save_articles",
        &["docs.kms_save"],
    ),
    (
        "edit_customer_service_document remove_article",
        &["docs.kms_delete", "docs.kms_to_task"],
    ),
];

const LEFT_OUT: [(&str, &[&str]); 5] = [
    (
        "connecting data: the person picks a file, a key or a column",
        &[
            "cx.save_connector",
            "cx.disconnect",
            "cx.import_csv",
            "cx.import_orders",
            "cx.remove_tickets",
            "cx.template",
            "data.peek",
            "data.add_source",
            "data.update_source",
            "data.remove_source",
            "data.xlsx_sheets",
            "data.save_manual",
            "data.preview",
            "data.draft_object",
            "data.save_object",
            "data.delete_object",
        ],
    ),
    (
        "how the desk is run: set once on the screen",
        &[
            "cx.set_me",
            "cx.save_person",
            "cx.link_account",
            "cx.merge_person",
            "cx.save_settings",
            "cx.save_types",
            "cx.suggest_types",
            "cx.save_qa_criteria",
            "cx.save_mark",
            "cx.delete_mark",
            "data.save_ai_property",
            "data.delete_ai_property",
            "data.test_ai_property",
            "assist.set_scope",
            "assist.delete_rec",
            "docs.set_option",
            "alert.test_slack",
        ],
    ),
    (
        "a check of the model's work that has to be a person's",
        &["data.approve", "data.reject", "data.feedback"],
    ),
    (
        "the model writing for the screen: the assistant does it itself",
        &[
            "board.explain",
            "board.analysis_summary",
            "data.suggest_metrics",
        ],
    ),
    (
        "lists and formats a screen needs",
        &[
            "board.fields",
            "board.distinct",
            "board.save_png",
            "board.format_value",
            "data.distinct",
            "data.format_value",
            "alert.filter_options",
            "alert.format_value",
            "assist.format_value",
            "cx.run_tasks",
            "cx.alert_facts",
            "cx.report_lines",
        ],
    ),
];

fn hub(name: &str) -> Arc<Hub> {
    let d = std::env::temp_dir().join(format!("cs-tools-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let vault = d.join("vault");
    std::fs::create_dir_all(vault.join("policy")).unwrap();
    std::fs::write(
        vault.join("policy/refund.md"),
        "# Refund\n\nRefunds take three days.\n",
    )
    .unwrap();
    let hub = Hub::new();
    let host = json!({ "dir": env!("CARGO_MANIFEST_DIR"), "data_dir": d.join("data"), "db_path": d.join("data/customer_service.sqlite"), "lang": "ko",
        "config": { "model": "auto" }, "vaults": { "default": vault } });
    hub.handle("activate", &json!({ "host": host })).unwrap();
    let ago = |m: i64| fmt(now_local() - chrono::Duration::minutes(m));
    let said = |who: &str, m: i64, text: &str| Message {
        at: ago(m),
        sender: who.into(),
        account: String::new(),
        text: text.into(),
    };
    let list = vec![
        said(
            "customer",
            60,
            "환불해 주세요. 010-1234-5678 로 전화 주세요",
        ),
        said("customer", 50, "빨리요"),
    ];
    let t = Ticket {
        source: "channeltalk".into(),
        ext_id: "1".into(),
        channel: "chat".into(),
        status: "open".into(),
        created_at: ago(60),
        updated_at: ago(50),
        last_message_at: Some(ago(50)),
        first_speaker: "customer".into(),
        customer_name: Some("홍길동".into()),
        body: crate::cx::connect::channeltalk::body_of(&list),
        ..Default::default()
    };
    let home = hub.home();
    crate::cx::store::Store::new(&home.data, &home.db)
        .upsert(&[(t, list)], now_local())
        .unwrap();
    screen(
        &hub,
        "cx.import_csv",
        json!({ "text": "통화ID,통화시작,구분,부재,통화시간(초),상담원,고객명,전화번호,녹취텍스트,만족도\nP1,2026-12-14 09:00,수신,,300,김하늘,홍길동,010-1234-5678,고객: 배송이 늦어요|상담원: 확인하겠습니다,5\n", "source": "phone" }),
    );
    screen(&hub, "cx.run_tasks", json!({}));
    hub
}

fn screen(hub: &Arc<Hub>, method: &str, args: Value) -> Value {
    hub.handle("call", &json!({ "method": method, "args": args }))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn run(hub: &Arc<Hub>, name: &str, args: Value) -> Value {
    call(hub, name, &args, None).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))["result"]
        .clone()
}

fn no(hub: &Arc<Hub>, name: &str, args: Value) -> String {
    call(hub, name, &args, None).expect_err(name).1
}

/// Shows the card in every language, then does it as if the person had allowed it.
fn allowed(hub: &Arc<Hub>, name: &str, args: Value) -> (Value, Rpc) {
    assert!(
        no(hub, name, args.clone()).contains("approval on a card"),
        "{name}"
    );
    let mut stamps = HashSet::new();
    for lang in crate::LANGS {
        let c = card(hub, name, &args, lang).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"));
        let words: Vec<String> = list_of(&c, "rows")
            .iter()
            .flat_map(|r| [r["label"].clone(), r["value"].clone()])
            .chain([c["title"].clone()])
            .map(|v| v.as_str().unwrap().into())
            .collect();
        for w in &words {
            assert!(
                !w.contains(['{', '}'])
                    && !w.contains(".ui.")
                    && !w.starts_with("card.")
                    && !w.starts_with("alert."),
                "{lang} {w}"
            );
        }
        assert!(!list_of(&c, "rows").is_empty(), "{name}");
        stamps.insert(c["stamp"].to_string());
    }
    assert_eq!(stamps.len(), 1);
    let shown = card(hub, name, &args, "ko").unwrap();
    let r = call(hub, name, &args, Some(&shown["stamp"]));
    (shown, r)
}

fn id_of(list: &Value) -> String {
    list[0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{list}"))
        .into()
}

#[test]
fn every_method_of_the_screens_has_a_tool_or_a_reason() {
    let named = COVERED
        .iter()
        .chain(&LEFT_OUT)
        .flat_map(|x| x.1.iter().map(|m| m.to_string()));
    let mut named: Vec<String> = named.collect();
    let mut all = Hub::methods();
    named.sort();
    all.sort();
    assert_eq!(named, all);
    let tools = list();
    let mut left: HashSet<&str> = tools.iter().map(|t| str_of(t, "name")).collect();
    for (by, _) in COVERED {
        let (name, act) = by.split_once(' ').unwrap_or((by, ""));
        let t = tools.iter().find(|t| t["name"] == name).expect(by);
        let acts = list_of(&t["inputSchema"]["properties"]["action"], "enum");
        assert!(act.is_empty() || acts.contains(&json!(act)), "{by}");
        left.remove(name);
    }
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn tools_say_what_they_take() {
    fn whole(at: &str, v: &Value) {
        assert!(v.is_object() && !v.as_object().unwrap().is_empty(), "{at}");
        let props = v["properties"].as_object();
        props
            .into_iter()
            .flatten()
            .for_each(|(k, x)| whole(&format!("{at}.{k}"), x));
    }
    for t in list() {
        let name = str_of(&t, "name");
        assert!(
            name.len() <= 64
                && name.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                && !name.contains("__"),
            "{name}"
        );
        assert!(t["annotations"]["readOnlyHint"].is_boolean(), "{name}");
        whole(name, &t["inputSchema"]);
        let acts = list_of(&t["inputSchema"]["properties"]["action"], "enum");
        assert!(
            list_of(&t, "ask").iter().all(|a| acts.contains(a)),
            "{name}"
        );
    }
}

#[test]
fn reads_what_the_screens_show() {
    let hub = hub("read");
    let v = run(&hub, "customer_service_setup", json!({}));
    assert_eq!(v["inquiries"], 2);
    assert!(!v.to_string().contains("secrets"));
    let object = id_of(&v["objects"]);
    for (name, args) in [
        ("customer_service_dashboards", json!({})),
        ("customer_service_alert_rules", json!({})),
        ("customer_service_decisions", json!({})),
        ("customer_service_responses", json!({})),
        ("customer_service_documents", json!({ "folders": true })),
        ("customer_service_alerts", json!({})),
        ("customer_service_metrics", json!({})),
        ("customer_service_records", json!({ "object": object })),
    ] {
        run(&hub, name, args);
    }
    for view in ["summary", "types", "keywords", "agents", "staffing"] {
        let v = run(
            &hub,
            "customer_service_analysis",
            json!({ "view": view, "from": "2026-12-14", "to": "2026-12-14" }),
        );
        assert!(
            view == "staffing" || v["range"]["from"] == "2026-12-14",
            "{view} {v}"
        );
    }
    let metric = id_of(&run(&hub, "customer_service_metrics", json!({}))["metrics"]);
    run(
        &hub,
        "customer_service_analysis",
        json!({ "view": "why", "metric": metric }),
    );
    let v = run(
        &hub,
        "customer_service_inquiries",
        json!({ "from": "2026-12-14", "to": "2026-12-14" }),
    );
    assert_eq!(
        (v["total"].clone(), v["rows"][0]["customer"].clone()),
        (json!(1), json!("홍*동"))
    );
    assert!(
        no(&hub, "customer_service_dashboards", json!({ "id": "nope" })).contains("no dashboard")
    );
}

#[test]
fn works_on_a_task_without_showing_the_customer() {
    let hub = hub("task");
    let v = run(&hub, "customer_service_tasks", json!({}));
    let id = v["rows"][0]["ticket"]
        .as_str()
        .unwrap_or_else(|| panic!("{v}"))
        .to_string();
    let v = run(&hub, "customer_service_tasks", json!({ "id": id }));
    assert_eq!(v["customer"], "홍*동");
    assert!(!v.to_string().contains("1234-5678"), "{v}");
    let edit = "edit_customer_service_task";
    let v = run(
        &hub,
        edit,
        json!({ "action": "save_draft", "id": id, "draft": "010-1234-5678 로 전화드릴게요." }),
    );
    assert_eq!(v["draft"]["text"], "010-1234-5678 로 전화드릴게요.");
    assert!(no(&hub, edit, json!({ "action": "new_draft", "id": id })).contains("by hand"));
    let nobody = json!({ "action": "save_draft", "id": "Q-1", "draft": "x" });
    assert!(no(&hub, edit, nobody).contains("customer_service_tasks lists"));
    assert_eq!(
        run(
            &hub,
            edit,
            json!({ "action": "save_draft", "id": id, "draft": "" })
        )["draft"]["text"],
        ""
    );
    assert_eq!(
        run(&hub, edit, json!({ "action": "done", "id": id }))["state"],
        "done"
    );
    assert_eq!(
        run(&hub, edit, json!({ "action": "reopen", "id": id }))["state"],
        "reply"
    );
    assert_eq!(
        no(
            &hub,
            edit,
            json!({ "action": "done", "id": id, "memo": "x" })
        ),
        "`done` does not take `memo`. It takes: id"
    );
    let rules = run(
        &hub,
        edit,
        json!({ "action": "save_rule", "rule": { "name": "환불", "angry": "yes" } }),
    )["rules"]
        .clone();
    let rule = rules.as_array().unwrap().last().unwrap()["rule"].clone();
    let v = run(
        &hub,
        edit,
        json!({ "action": "save_rule", "id": rule["id"], "rule": { "enabled": false } }),
    );
    let last = v["rules"].as_array().unwrap().last().unwrap()["rule"].clone();
    assert_eq!(
        (
            last["angry"].clone(),
            last["enabled"].clone(),
            v["rules"].as_array().unwrap().len()
        ),
        (json!("yes"), json!(false), rules.as_array().unwrap().len())
    );
    let label = json!({ "action": "set_label", "id": id, "label": "q_type", "value": "없는 유형" });
    assert!(no(&hub, "edit_customer_service_inquiry", label).contains("must be one of"));
    let v = run(
        &hub,
        "edit_customer_service_inquiry",
        json!({ "action": "set_label", "id": id, "label": "angry", "value": "true" }),
    );
    assert_eq!(v["angry"], true);
}

#[test]
fn a_rule_that_posts_to_slack_waits_for_the_card() {
    let hub = hub("rule");
    let tool = "edit_customer_service_alert";
    let metric = run(&hub, "customer_service_metrics", json!({}))["metrics"][0]["name"].clone();
    let rule = json!({ "name": "문의 급증", "kind": "threshold", "metrics": [metric], "op": "gt", "value": 10, "check": "weekly", "weekday": 1, "time": "09:00" });
    let v = run(&hub, tool, json!({ "action": "save_rule", "rule": rule }));
    let id = v["id"].clone();
    run(&hub, "customer_service_alert_rules", json!({ "try": rule }));
    let slack = json!({ "action": "save_rule", "id": id, "rule": { "dest": { "slack": true } } });
    assert!(no(&hub, tool, slack).contains("save_slack_rule"));
    for (op, says) in [("in", "유형 배송"), ("not_in", "유형 · 제외 · 배송")] {
        let filters = json!([{ "field": "유형", "op": op, "values": ["배송"] }]);
        let args = json!({ "action": "save_slack_rule", "id": id, "rule": { "filters": filters } });
        let shown = card(&hub, tool, &args, "ko").unwrap();
        assert!(shown["rows"].to_string().contains(says), "{shown}");
    }
    let args = json!({ "action": "save_slack_rule", "id": id, "rule": { "value": 20 } });
    let (shown, r) = allowed(&hub, tool, args.clone());
    assert_eq!(shown["title"], "슬랙으로 알리는 규칙을 저장할까요?");
    let rows = shown["rows"].to_string();
    assert!(
        rows.contains("월요일 09:00") && rows.contains("앱 알림, 슬랙") && rows.contains("20"),
        "{rows}"
    );
    let r = r.unwrap()["result"].clone();
    assert_eq!(
        (
            r["dest"]["slack"].clone(),
            r["value"].clone(),
            r["op"].clone()
        ),
        (json!(true), json!(20.0), json!("gt"))
    );

    // What the card said is no longer what would be saved.
    let old = card(&hub, tool, &args, "ko").unwrap();
    run(&hub, tool, json!({ "action": "turn_off", "id": id }));
    screen(
        &hub,
        "alert.save_rule",
        json!({ "rule": over(&r, &json!({ "name": "다른 이름" })) }),
    );
    assert!(
        call(&hub, tool, &args, Some(&old["stamp"]))
            .unwrap_err()
            .1
            .contains("changed after")
    );

    let (_, r) = allowed(&hub, tool, json!({ "action": "run_rule", "id": id }));
    r.unwrap();
    assert!(
        no(
            &hub,
            tool,
            json!({ "action": "save_rule", "rule": { "name": "x", "kind": "threshold" } })
        )
        .starts_with(char::is_uppercase)
    );
    allowed(&hub, tool, json!({ "action": "delete_rule", "id": id }))
        .1
        .unwrap();
    assert_eq!(
        run(&hub, "customer_service_alert_rules", json!({}))["rules"],
        json!([])
    );
}

#[test]
fn an_alert_goes_to_slack_only_from_a_card() {
    let hub = hub("alert");
    let a: crate::alert::model::Alert = serde_json::from_value(json!({ "id": "a1", "rule": "r", "title": "문의 급증", "kind": "threshold", "text": "문의 20건", "status": "new", "at": "2026-12-14T00:00:00Z" })).unwrap();
    crate::alert::store::Store::new(&hub.home().db)
        .add_alert(&a)
        .unwrap();
    let tool = "edit_customer_service_alert";
    let (shown, r) = allowed(&hub, tool, json!({ "action": "send_slack", "id": "a1" }));
    assert_eq!(shown["rows"][1]["value"], "문의 20건");
    // No webhook here: the reason comes back as a sentence.
    let why = r.unwrap_err().1;
    assert!(why.contains("Slack") && why.contains(' '), "{why}");
    assert_eq!(
        run(&hub, tool, json!({ "action": "acknowledge" }))["acked"],
        1
    );
}

#[test]
fn changes_dashboards_and_metrics() {
    let hub = hub("board");
    let tool = "edit_customer_service_dashboard";
    let metrics = run(&hub, "customer_service_metrics", json!({}))["metrics"].clone();
    let name = metrics[0]["name"].clone();
    let id = run(&hub, tool, json!({ "action": "add", "name": "환불" }))["dashboard"]["id"].clone();
    let before =
        run(&hub, "customer_service_dashboards", json!({ "id": id }))["dashboard"]["panels"]
            .as_array()
            .unwrap()
            .len();
    let v = run(
        &hub,
        tool,
        json!({ "action": "save_panel", "id": id, "panel": { "kind": "trend", "metric": name } }),
    );
    let p = v["dashboard"]["panels"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(
        (
            v["dashboard"]["panels"].as_array().unwrap().len(),
            p["metric"].clone()
        ),
        (before + 1, metrics[0]["id"].clone())
    );
    let v = run(
        &hub,
        tool,
        json!({ "action": "save_panel", "id": id, "panel": { "id": p["id"], "opts": { "chart": "bar" } } }),
    );
    let same = v["dashboard"]["panels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == p["id"])
        .unwrap()
        .clone();
    assert_eq!(
        (same["opts"]["chart"].clone(), same["metric"].clone()),
        (json!("bar"), p["metric"].clone())
    );
    run(
        &hub,
        tool,
        json!({ "action": "remove_panel", "id": id, "panel_id": p["id"] }),
    );
    run(
        &hub,
        tool,
        json!({ "action": "rename", "id": id, "name": "교환" }),
    );
    run(&hub, tool, json!({ "action": "duplicate", "id": id }));
    assert_eq!(
        run(&hub, tool, json!({ "action": "pin", "metric": name }))["pins"],
        json!([metrics[0]["id"]])
    );
    let (shown, r) = allowed(&hub, tool, json!({ "action": "delete", "id": "교환" }));
    assert_eq!(shown["title"], "‘교환’ 대시보드를 삭제할까요?");
    r.unwrap();
    let object = run(&hub, "customer_service_setup", json!({}))["objects"][0]["name"].clone();
    let view = run(
        &hub,
        tool,
        json!({ "action": "save_view", "view": { "name": "모두", "object": object } }),
    )["view"]["id"]
        .clone();
    allowed(&hub, tool, json!({ "action": "delete_view", "id": view }))
        .1
        .unwrap();

    let tool = "edit_customer_service_metric";
    let made = run(
        &hub,
        tool,
        json!({ "action": "add", "metric": { "name": "전체 문의", "object": object, "agg": "count" } }),
    );
    assert!(
        no(
            &hub,
            tool,
            json!({ "action": "change", "id": made["id"], "metric": { "name": "전체 문의" } })
        )
        .contains("Nothing")
    );
    let (shown, r) = allowed(
        &hub,
        tool,
        json!({ "action": "change", "id": made["id"], "metric": { "unit": "건", "target": 5 } }),
    );
    assert_eq!(
        shown["rows"][0],
        json!({ "label": "단위", "value": "- → 건" })
    );
    assert_eq!(r.unwrap()["result"]["target"], 5.0);
    allowed(&hub, tool, json!({ "action": "delete", "id": made["id"] }))
        .1
        .unwrap();
}

#[test]
fn keeps_decisions_and_documents() {
    let hub = hub("docs");
    let object = run(&hub, "customer_service_setup", json!({}))["objects"][0].clone();
    let tool = "edit_customer_service_decision";
    let column = object["properties"][0]["column"].clone();
    let d = run(
        &hub,
        tool,
        json!({ "action": "save", "decision": { "name": "환불", "object": object["name"], "choices": ["승인", "거절"], "show": [column] } }),
    );
    assert_eq!(d["show_labels"][0], object["properties"][0]["name"]);
    let v = run(
        &hub,
        tool,
        json!({ "action": "add_choice", "id": "환불", "choice": "보류" }),
    );
    assert_eq!(v["choices"], json!(["승인", "거절", "보류"]));
    run(&hub, "customer_service_decisions", json!({ "id": d["id"] }));
    allowed(&hub, tool, json!({ "action": "delete", "id": d["id"] }))
        .1
        .unwrap();

    let tool = "edit_customer_service_document";
    let s = run(
        &hub,
        tool,
        json!({ "action": "add_folder", "vault": "default", "folder": "policy" }),
    );
    assert_eq!(
        run(&hub, tool, json!({ "action": "turn_off", "id": s["id"] }))["enabled"],
        false
    );
    let (_, r) = allowed(&hub, tool, json!({ "action": "remove", "id": s["id"] }));
    r.unwrap();
    assert_eq!(
        run(&hub, "customer_service_documents", json!({}))["scopes"],
        json!([])
    );

    let item = crate::docs::model::KmsItem {
        id: "k1".into(),
        kind: "faq".into(),
        title: "환불 기간".into(),
        status: "draft".into(),
        ..Default::default()
    };
    crate::docs::store::Store::new(&hub.home().db)
        .put_kms(&item)
        .unwrap();
    run(
        &hub,
        tool,
        json!({ "action": "change_article", "id": "k1", "text": "사흘 걸려요." }),
    );
    assert!(
        no(
            &hub,
            tool,
            json!({ "action": "make_article_again", "id": "k1" })
        )
        .contains("by hand")
    );
    assert_eq!(
        run(
            &hub,
            tool,
            json!({ "action": "save_articles", "ids": ["k1"] })
        )["saved"],
        1
    );
    let (shown, r) = allowed(
        &hub,
        tool,
        json!({ "action": "remove_article", "id": "k1" }),
    );
    assert!(
        shown["rows"][1]["value"]
            .as_str()
            .unwrap()
            .contains("그대로 남아요")
    );
    r.unwrap();
}

#[test]
fn a_file_is_handed_to_the_app() {
    let hub = hub("file");
    let object = run(&hub, "customer_service_setup", json!({}))["objects"][0]["id"].clone();
    let board = id_of(&run(&hub, "customer_service_dashboards", json!({}))["dashboards"]);
    for args in [
        json!({ "what": "inquiries", "from": "2026-12-14", "to": "2026-12-14" }),
        json!({ "what": "records", "object": object }),
        json!({ "what": "dashboard", "id": board }),
    ] {
        let r = call(&hub, "export_customer_service", &args, None)
            .unwrap_or_else(|e| panic!("{args}: {e:?}"));
        let file = hub.home().data.join(r["files"][0].as_str().unwrap());
        assert!(file.is_file(), "{r}");
        if args["what"] == "inquiries" {
            assert!(
                !std::fs::read_to_string(file)
                    .unwrap()
                    .contains("010-1234-5678")
            );
        }
    }
}
