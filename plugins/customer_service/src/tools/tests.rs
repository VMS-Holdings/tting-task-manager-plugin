use super::*;
use crate::cx::model::{Message, Ticket};
use crate::cx::util::{fmt, now_local};
use std::collections::{BTreeSet, HashSet};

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
fn every_method_has_a_tool_or_a_reason_and_no_tool_names_another() {
    let all: BTreeSet<String> = Hub::methods().into_iter().collect();
    let text = |v: &Value| v.as_str().unwrap().to_string();
    let covered: BTreeSet<String> = list()
        .iter()
        .flat_map(|t| list_of(t, "covers"))
        .map(text)
        .collect();
    let left: BTreeSet<String> = left_out().as_object().unwrap().keys().cloned().collect();
    assert_eq!(covered.intersection(&left).count(), 0);
    assert_eq!(&covered | &left, all);
    for m in asking() {
        assert!(all.contains(m), "{m}");
    }
}

#[test]
fn every_table_is_read_and_changed_by_tools_that_exist() {
    let hub = hub("tables");
    let conn = crate::db::open(&hub.home().db).unwrap();
    let sql = "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite%' AND name NOT LIKE 'paras%'";
    let mut st = conn.prepare(sql).unwrap();
    let there: BTreeSet<String> = st
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let all = data(&hub);
    let named: BTreeSet<String> = all.as_object().unwrap().keys().cloned().collect();
    assert_eq!(named, there);
    let tools = list();
    for (table, d) in all.as_object().unwrap() {
        for (side, reads) in [("reads", true), ("changes", false)] {
            for name in list_of(d, side) {
                let t = tools.iter().find(|t| t["name"] == *name);
                let t = t.unwrap_or_else(|| panic!("{table} {name}"));
                assert_eq!(t["annotations"]["readOnlyHint"], reads, "{table} {name}");
            }
            assert!(
                !list_of(d, side).is_empty() || d["why"].is_string(),
                "{table}"
            );
        }
    }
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
fn a_filter_nobody_has_is_not_an_empty_list() {
    let hub = hub("filters");
    let list = "customer_service_inquiries";
    for (name, args, says) in [
        (list, json!({ "type": "없는 유형" }), "no inquiry type"),
        (list, json!({ "person": "없는 사람" }), "no agent"),
        (list, json!({ "product": "없는 상품" }), "No inquiry"),
        (list, json!({ "to": "2026-12-20" }), "needs `from`"),
        (
            "customer_service_metrics",
            json!({ "object": "없는 것" }),
            "No object",
        ),
        (
            "customer_service_alerts",
            json!({ "rule": "없는 규칙" }),
            "no rule",
        ),
    ] {
        let why = no(&hub, name, args.clone());
        assert!(why.contains(says), "{args} {why}");
    }
    let from = json!({ "person": "김하늘", "from": "2026-12-01" });
    assert_eq!(run(&hub, list, from)["total"], 1);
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
    let edit = "edit_customer_service_task_rule";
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
    let tool = "edit_customer_service_alert_rule";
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
    let on = json!({ "action": "turn_on", "id": id });
    assert!(no(&hub, tool, on).contains("save_slack_rule"));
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
    let pin = json!({ "action": "pin", "id": name });
    assert_eq!(
        run(&hub, "edit_customer_service_metric", pin)["pins"],
        json!([metrics[0]["id"]])
    );
    let (shown, r) = allowed(&hub, tool, json!({ "action": "delete", "id": "교환" }));
    assert_eq!(shown["title"], "‘교환’ 대시보드를 삭제할까요?");
    r.unwrap();
    let object = run(&hub, "customer_service_setup", json!({}))["objects"][0]["name"].clone();
    let tool = "edit_customer_service_view";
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
    let clear = json!({ "action": "change", "id": made["id"], "clear": ["target"] });
    let (_, r) = allowed(&hub, tool, clear);
    assert_eq!(r.unwrap()["result"]["target"], Value::Null);
    let ratio = json!({ "action": "change", "id": made["id"], "metric": { "derived": { "op": "ratio", "a": metrics[0]["id"], "b": metrics[1]["id"] } } });
    let (_, r) = allowed(&hub, tool, ratio);
    assert_eq!(r.unwrap()["result"]["calc"], "derived");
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
    let tool = "edit_customer_service_article";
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

#[test]
fn takes_only_what_the_schema_says() {
    let hub = hub("fit");
    let tool = "edit_customer_service_metric";
    let id = id_of(&run(&hub, "customer_service_metrics", json!({}))["metrics"]);
    for (args, says) in [
        (json!({ "action": "pin", "id": 7 }), "must be text"),
        (
            json!({ "action": "pin", "id": id, "colour": "red" }),
            "does not take `colour`",
        ),
        (json!({ "action": "nope", "id": id }), "one of"),
        (json!({ "id": id }), "needs `action`"),
        (
            json!({ "action": "change", "id": id, "metric": "x" }),
            "must be an object",
        ),
        (
            json!({ "action": "change", "id": id, "metric": { "target": "ten" } }),
            "must be a number",
        ),
        (
            json!({ "action": "change", "id": id, "metric": { "goal": 1 } }),
            "does not take `goal`",
        ),
    ] {
        let why = no(&hub, tool, args.clone());
        assert!(why.contains(says), "{args} {why}");
    }
    let late = json!({ "action": "save_rule", "rule": { "name": "x", "kind": "threshold", "time": "9 o'clock" } });
    let why = no(&hub, "edit_customer_service_alert_rule", late);
    assert!(why.contains("such as 07:30"), "{why}");
    // Null stands for an argument that was not meant.
    run(
        &hub,
        tool,
        json!({ "action": "pin", "id": id, "metric": null, "clear": null }),
    );
    run(
        &hub,
        "customer_service_tasks",
        json!({ "id": null, "state": null }),
    );
}

#[test]
fn reads_and_changes_the_settings_but_no_secret() {
    let hub = hub("settings");
    let read = "customer_service_settings";
    let tool = "edit_customer_service_settings";
    let before = run(&hub, read, json!({}));
    let change = json!({ "action": "change", "settings": { "labor_cost": 3000000, "sla_minutes": { "chat": 10 }, "risk_words": ["환불"] } });
    let (shown, r) = allowed(&hub, tool, change.clone());
    r.unwrap();
    assert!(shown["rows"].to_string().contains("3000000"), "{shown}");
    let after = run(&hub, read, json!({}));
    assert_ne!(before, after);
    assert!(no(&hub, tool, change).contains("like that already"));
    let (_, r) = allowed(&hub, tool, json!({ "action": "built_in_words" }));
    r.unwrap();
    for key in ["postgres_url", "slack_webhook", "zendesk_token"] {
        let mut secret = json!({ "action": "change", "settings": {} });
        secret["settings"][key] = json!("x");
        assert!(no(&hub, tool, secret).contains("does not take"));
    }
    let over = json!({ "action": "change", "settings": { "hours_per_day": 30 } });
    assert!(no(&hub, tool, over).contains("from 0.1 to 24"));
    run(&hub, tool, json!({ "action": "app_knowledge", "on": true }));
    let scope = json!({ "action": "response_scope", "scope": { "knowledge": true } });
    run(&hub, tool, scope);
}

/// 0.4 kept these for the person; the assistant may not press them on a screen without a card either.
#[test]
fn what_is_kept_for_the_person_has_no_tool() {
    let kept: BTreeSet<&str> = KEPT.iter().flat_map(|(_, m)| m.iter().copied()).collect();
    let left = left_out();
    for m in kept
        .iter()
        .chain(["assist.delete_rec", "alert.test_slack"].iter())
    {
        assert!(left[*m].is_string(), "{m}");
        let (_, what) = m.split_once('.').unwrap();
        let goes = ["delete", "remove", "merge", "disconnect", "test_slack"];
        if goes.iter().any(|w| what.starts_with(w)) {
            assert!(asking().contains(m), "{m}");
        }
    }
    let hub = hub("kept");
    for name in [
        "agent",
        "inquiry_types",
        "quality_criteria",
        "mark",
        "object",
    ] {
        let name = format!("edit_customer_service_{name}");
        assert!(no(&hub, &name, json!({ "action": "save" })).contains("unknown tool"));
    }
}

#[test]
fn shows_who_answers_and_what_is_counted() {
    let hub = hub("desk");
    let add = |name: &str| {
        let a = json!({ "person": { "name": name } });
        screen(&hub, "cx.save_person", a)["id"].clone()
    };
    let (one, two) = (add("김가을"), add("김가을 2"));
    let all = |hub: &Arc<Hub>| run(hub, "customer_service_agents", json!({}))["agents"].clone();
    let of = |hub: &Arc<Hub>, id: &Value| {
        let all = all(hub);
        let mut list = all.as_array().unwrap().iter();
        list.find(|p| p["id"] == *id).cloned().unwrap_or_default()
    };
    let account = all(&hub)[0]["accounts"][0]["id"].clone();
    let link = json!({ "account": account, "person": one, "kind": "agent", "excluded": true });
    screen(&hub, "cx.link_account", link);
    let a = of(&hub, &one)["accounts"][0].clone();
    assert_eq!(
        (a["id"].clone(), a["excluded"].clone()),
        (account.clone(), json!(true))
    );
    let settings = "edit_customer_service_settings";
    run(&hub, settings, json!({ "action": "set_me", "agent": one }));
    // Who the user is goes along with the agent that is merged.
    let merge = json!({ "from": one, "into": two });
    screen(&hub, "cx.merge_person", merge);
    let v = of(&hub, &two);
    assert_eq!(
        (v["me"].clone(), v["accounts"][0]["id"].clone()),
        (json!(true), account)
    );
    assert_eq!(of(&hub, &one), Value::Null);
    run(&hub, settings, json!({ "action": "set_me", "agent": "" }));
    let wrong = json!({ "method": "cx.merge_person", "args": { "from": "nobody", "into": two } });
    hub.handle("call", &wrong).unwrap_err();

    let mark = json!({ "axis": "q_type", "value": "배송", "day": "2026-12-14", "note": "공지" });
    screen(&hub, "cx.save_mark", mark);
    let marks = run(&hub, "customer_service_marks", json!({}))["marks"].clone();
    assert_eq!(marks[0]["note"], "공지");
    let setup = run(&hub, "customer_service_setup", json!({}));
    assert!(setup["quality"]["criteria"]["items"].is_array(), "{setup}");
    let sync = json!({ "action": "sync_help_desk", "help_desk": "zendesk" });
    no(&hub, "edit_customer_service_help_desk", sync);
    run(&hub, "customer_service_help_desks", json!({}));
}

#[test]
fn reads_data_sources_and_fills_ai_properties() {
    let hub = hub("sources");
    let columns = json!([{ "name": "사유", "kind": "text" }, { "name": "건수", "kind": "number" }]);
    let add = json!({ "kind": "manual", "name": "반품 사유", "columns": columns, "rows": [["파손", "3"]] });
    let id = screen(&hub, "data.add_source", add)["id"].clone();
    let many: Vec<Value> = (0..250)
        .map(|n| json!([format!("사유 {n}"), n.to_string()]))
        .collect();
    let save = json!({ "id": id, "columns": columns, "rows": many });
    screen(&hub, "data.save_manual", save);
    let one = json!({ "id": "반품 사유", "limit": 3 });
    let v = run(&hub, "customer_service_sources", one);
    assert_eq!(
        (v["total"].clone(), list_of(&v, "rows").len()),
        (json!(250), 3)
    );

    let all = json!({ "id": "반품 사유", "limit": 5000 });
    let v = run(&hub, "customer_service_sources", all);
    assert_eq!(list_of(&v, "rows").len(), 200);

    // A table that is renamed stays the table of its objects.
    let of = json!({ "source": id, "table": "반품 사유" });
    let mut draft = screen(&hub, "data.draft_object", of);
    draft["name"] = json!("반품");
    screen(&hub, "data.save_object", json!({ "object": draft }));
    let rename = json!({ "id": id, "name": "반품 표" });
    screen(&hub, "data.update_source", rename);
    let save = json!({ "id": id, "columns": columns, "rows": [["분실", "1"]] });
    screen(&hub, "data.save_manual", save);
    let records = json!({ "object": "반품" });
    let v = run(&hub, "customer_service_records", records);
    assert_eq!(v["total"], 1, "{v}");

    let tool = "edit_customer_service_source";
    let nothing = json!({ "action": "sync_sources", "id": "없는 것" });
    assert!(no(&hub, tool, nothing).contains("no data source"));
    let tool = "edit_customer_service_ai_property";
    let nothing = json!({ "action": "run_ai_property", "id": "없는 것" });
    assert!(no(&hub, tool, nothing).contains("no AI property"));
}

#[test]
fn a_source_is_read_with_contact_details_hidden() {
    let hub = hub("contacts");
    let columns = json!([{ "name": "고객명", "kind": "text" }, { "name": "연락처", "kind": "text" }, { "name": "상품", "kind": "text" }]);
    let rows = json!([
        ["김하늘", "010-1234-5678", "우산"],
        ["이준", "kim@shop.kr", "컵"]
    ]);
    let add = json!({ "kind": "manual", "name": "주문", "columns": columns, "rows": rows });
    screen(&hub, "data.add_source", add);
    let v = run(&hub, "customer_service_sources", json!({ "id": "주문" }));
    assert_eq!(
        v["rows"],
        json!([
            ["김*늘", "010-****-5678", "우산"],
            ["이*", "k**@shop.kr", "컵"]
        ])
    );

    let of = |name: &str, kind: &str| json!({ "name": name, "kind": kind });
    let columns = json!([
        of("Customer Name", "text"),
        of("顧客名", "text"),
        of("전화번호", "number"),
        of("no", "number"),
        of("Hotel", "number"),
        of("매출", "number"),
        of("Product name", "text")
    ]);
    let rows = json!([
        [
            "Kim Haneul",
            "山田太郎",
            "01012345678",
            "01098765432",
            "3",
            "1250000000",
            "Umbrella"
        ],
        ["Lee", "", "0212345678", "", "4", "1020000000", "Cup"]
    ]);
    let add = json!({ "kind": "manual", "name": "orders", "columns": columns, "rows": rows });
    screen(&hub, "data.add_source", add);
    let v = run(&hub, "customer_service_sources", json!({ "id": "orders" }));
    assert_eq!(
        v["rows"],
        json!([
            [
                "K********l",
                "山**郎",
                "101***5678",
                "109***5432",
                3,
                1_250_000_000,
                "Umbrella"
            ],
            ["L*e", null, "212**5678", null, 4, 1_020_000_000, "Cup"]
        ])
    );
}

#[test]
fn what_was_removed_meanwhile_does_not_come_back() {
    let hub = hub("gone");
    let home = hub.home();
    let docs = crate::docs::store::Store::new(&home.db);
    let folder = json!({ "action": "add_folder", "vault": "default", "folder": "policy" });
    let id = run(&hub, "edit_customer_service_document", folder)["id"].clone();
    let scope = docs.scope(id.as_str().unwrap()).unwrap();
    screen(&hub, "docs.remove_scope", json!({ "id": id }));
    assert_eq!(docs.put_scope_state(&scope), Ok(false));
    let doc = crate::docs::model::Doc {
        scope: scope.id.clone(),
        path: "x.md".into(),
        ..Default::default()
    };
    docs.put_doc(&doc, &[]).unwrap_err();
    assert!(docs.scopes().is_empty() && docs.docs(&scope.id).is_empty());

    let cx = crate::cx::store::Store::new(&home.data, &home.db);
    let desk = crate::cx::model::Connector {
        kind: "freshdesk".into(),
        enabled: true,
        ..Default::default()
    };
    cx.put_connector(&desk).unwrap();
    assert_eq!(cx.keep_connector(&desk), Ok(true));
    screen(&hub, "cx.disconnect", json!({ "kind": "freshdesk" }));
    assert_eq!(cx.keep_connector(&desk), Ok(false));
    assert!(!cx.connector("freshdesk").enabled);

    let data = crate::data::store::Store::new(&home.data, &home.db);
    data.ai_save("gone", "1", "x", 1.0, "").unwrap();
    assert!(data.ai_values("gone", None).is_empty());

    let assist = crate::assist::store::Store::new(&home.db);
    let rec = crate::assist::model::Rec {
        id: "gone".into(),
        ..Default::default()
    };
    assert_eq!(assist.put_rec_back(&rec), Ok(false));
    let j = crate::assist::model::Judgment {
        decision: "gone".into(),
        key: "1".into(),
        ..Default::default()
    };
    assist.suggest(&j).unwrap();
    assert!(assist.rec("gone").is_none() && assist.judgment("gone", "1").is_none());

    let rule = crate::alert::model::Rule {
        id: "gone".into(),
        kind: "report".into(),
        ..Default::default()
    };
    let out = hub.alert.run(rule, false, None, chrono::Utc::now());
    assert_eq!(out["alert"], Value::Null);
    let alerts = crate::alert::store::Store::new(&home.db);
    assert!(alerts.rules().is_empty() && alerts.count(None) == 0);
}

#[test]
fn a_file_the_person_wrote_is_not_replaced_by_an_article() {
    let hub = hub("article");
    let vault = hub.home().data.parent().unwrap().join("vault");
    let store = crate::docs::store::Store::new(&hub.home().db);
    for id in ["k1", "k2"] {
        let item = crate::docs::model::KmsItem {
            id: id.into(),
            kind: "faq".into(),
            title: "환불 기간".into(),
            status: "draft".into(),
            ..Default::default()
        };
        store.put_kms(&item).unwrap();
    }
    let tool = "edit_customer_service_article";
    let save = |id: &str| {
        run(
            &hub,
            tool,
            json!({ "action": "save_articles", "ids": [id] }),
        )
    };
    save("k1");
    let path = |id: &str| store.kms_item(id).unwrap().saved_path.unwrap();
    let first = path("k1");
    std::fs::write(vault.join(first.strip_prefix("default/").unwrap()), "mine").unwrap();
    save("k2");
    assert_ne!(path("k2"), first);
    let kept = std::fs::read_to_string(vault.join(first.strip_prefix("default/").unwrap()));
    assert_eq!(kept.unwrap(), "mine");
    save("k1");
    assert_eq!(path("k1"), first);
}
