use crate::app::{App, METHODS};
use crate::bbot::{self, PASSIVE, WEB};
use crate::mcp::Server;
use crate::rpc::lock;
use crate::{logs, store, tools};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Real BBOT 3.1.1 events of a scan of a test site made for this, with the planted token replaced.
const SCAN: &str = include_str!("fixtures/web.jsonl");
const SITE: &str = "http://127.0.0.1:8899/";

fn call(app: &Arc<App>, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &Arc<App>, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

/// Plays the app: BBOT prints `out` and `err`, the model answers `model`. Returns what was asked.
fn play(app: &App, out: &str, err: &str, model: Result<Value, String>) -> Arc<Mutex<Vec<Value>>> {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (seen, out, err) = (asked.clone(), out.to_string(), err.to_string());
    *lock(&app.host.stand_in) = Some(Arc::new(move |method, p| {
        lock(&seen).push(json!({ "method": method, "params": p }));
        match method {
            "host.run" => Ok(json!({ "code": 0, "stdout": out, "stderr": err })),
            "host.model_json" => model.clone().map(|v| json!({ "value": v })),
            _ => Ok(json!({ "ref": "task:T-1" })),
        }
    }));
    asked
}

/// The scan itself, without its thread.
fn scan(app: &Arc<App>, target: i64, level: &str) {
    let c = app.db().unwrap();
    let id = store::start_scan(&c, target, level).unwrap();
    app.scan(id, &store::target(&c, target).unwrap().1, level);
}

fn site(app: &Arc<App>) -> i64 {
    call(app, "target.add", json!({ "value": SITE, "confirmed": true }))["id"].as_i64().unwrap()
}

fn states(app: &Arc<App>) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().unwrap().to_string();
    call(app, "state", json!({}))["findings"].as_array().unwrap().iter().map(|f| (text(&f["severity"]), text(&f["state"]))).collect()
}

#[test]
fn takes_one_host_and_nothing_wider() {
    for (typed, kept) in [("Example.COM.", "example.com"), ("https://Shop.example.com", "https://shop.example.com/"), (SITE, SITE), ("10.0.0.5:8080", "10.0.0.5:8080"), ("localhost", "localhost"), ("한글.kr", "한글.kr")] {
        assert_eq!(bbot::target(typed).unwrap(), kept);
    }
    for bad in ["", "com", "-t", "--proxy=x.com", "10.0.0.0/8", "*.example.com", "a.com b.com", "ftp://a.com", "999.1.1.1", "a.com:99999", "https://a.com/x y", "user@a.com", "example.com/path"] {
        assert_eq!(bbot::target(bad).unwrap_err().1, "error.bad_target", "{bad}");
    }
}

#[test]
fn runs_only_quiet_checks() {
    let web = bbot::args(SITE, WEB, Path::new("/data/scans"), "scan-1").join(" ");
    assert!(web.starts_with(&format!("-t {SITE} -p web -ef loud invasive --strict-scope -em oauth bucket_amazon ")), "{web}");
    let passive = bbot::args("https://shop.example.com/a", PASSIVE, Path::new("/data/scans"), "scan-1").join(" ");
    assert!(passive.starts_with("-t shop.example.com -p subdomain-enum -rf passive "), "{passive}");
}

#[test]
fn reads_a_real_scan_and_keeps_no_secret() {
    let report = bbot::read(WEB, SCAN, "").unwrap();
    let found: Vec<_> = report.found.iter().map(|f| (f.severity, f.module.as_str())).collect();
    assert_eq!(found, [(2, "git"), (0, "excavate"), (3, "badsecrets")]);
    for f in &report.found {
        assert!(!f.detail.contains("part1234567890") && !f.detail.contains("[secret]") && !f.detail.contains("demo"), "{}", f.detail);
    }
    assert_eq!(bbot::masked("see https://a.com/x?token=abc now"), "see https://a.com/x now");
}

#[test]
fn never_takes_a_stopped_scan_for_a_clean_one() {
    let started = SCAN.lines().next().unwrap();
    assert_eq!(bbot::read(WEB, "", "[ERRR] Error loading module baddns: No module named 'baddns'").unwrap_err().1, "error.setup");
    assert_eq!(bbot::read(WEB, started, "").unwrap_err().1, "error.unfinished");
    let silent: String = SCAN.lines().filter(|l| l.contains("\"SCAN\"")).collect::<Vec<_>>().join("\n");
    assert_eq!(bbot::read(WEB, &silent, "").unwrap_err().1, "error.unreachable");
    let broken = silent.replace('\n', "\n{\"type\": \"URL\", \"tags\": [\"status-503\"], \"scope_distance\": 0}\n");
    assert_eq!(bbot::read(WEB, &broken, "").unwrap_err().1, "error.unreachable");
    assert_eq!(bbot::read(PASSIVE, &silent, "").unwrap().names, Vec::<String>::new());
    let app = App::test("en");
    let id = site(&app);
    play(&app, SCAN, "", Err("off".into()));
    scan(&app, id, WEB);
    play(&app, started, "", Err("off".into()));
    scan(&app, id, WEB);
    let last = call(&app, "state", json!({}))["targets"][0]["scans"][0].clone();
    assert_eq!((&last["status"], &last["error"]), (&json!("failed"), &json!("error.unfinished")));
    assert!(states(&app).iter().all(|(_, s)| s == "open"));
}

#[test]
fn moves_what_is_fixed_and_brings_back_what_returns() {
    let app = App::test("en");
    let id = site(&app);
    play(&app, SCAN, "", Err("off".into()));
    scan(&app, id, WEB);
    assert_eq!(states(&app).iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["high", "medium", "info"]);
    let ignored = call(&app, "state", json!({}))["findings"][2]["id"].clone();
    call(&app, "finding.state", json!({ "id": ignored, "state": "ignored" }));
    std::thread::sleep(std::time::Duration::from_millis(5));
    let without_git: String = SCAN.lines().filter(|l| !l.contains(".git config")).collect::<Vec<_>>().join("\n");
    play(&app, &without_git, "", Err("off".into()));
    scan(&app, id, WEB);
    let state = |sev: &str| states(&app).into_iter().find(|s| s.0 == sev).unwrap().1;
    assert_eq!((state("high"), state("medium"), state("info")), ("open".into(), "gone".into(), "ignored".into()));
    play(&app, SCAN, "", Err("off".into()));
    scan(&app, id, WEB);
    assert_eq!((state("medium"), state("info")), ("open".into(), "ignored".into()));
}

#[test]
fn adds_a_site_only_with_a_promise() {
    let app = App::test("en");
    assert_eq!(fails(&app, "target.add", json!({ "value": "example.com" })), "error.not_confirmed");
    let id = site(&app);
    assert_eq!(fails(&app, "scan.start", json!({ "id": id, "level": PASSIVE })), "error.no_public_records");
    assert_eq!(fails(&app, "scan.start", json!({ "id": id, "level": "kitchen-sink" })), "error.failed");
    assert_eq!(fails(&app, "scan.start", json!({ "id": 99, "level": WEB })), "error.no_target");
    store::start_scan(&app.db().unwrap(), id, WEB).unwrap();
    assert_eq!(fails(&app, "scan.start", json!({ "id": id, "level": WEB })), "error.busy");
    assert_eq!(fails(&app, "target.delete", json!({ "id": id })), "error.busy");
    store::fail_interrupted(&app.db().unwrap()).unwrap();
    call(&app, "target.delete", json!({ "id": id }));
    assert_eq!(call(&app, "state", json!({}))["targets"], json!([]));
}

#[test]
fn knows_when_the_scanner_is_missing() {
    let app = App::test("en");
    *lock(&app.host.stand_in) = Some(Arc::new(|_, _| Err("bbot failed to start".into())));
    assert_eq!(call(&app, "engine.check", json!({}))["version"], Value::Null);
    let id = site(&app);
    scan(&app, id, WEB);
    assert_eq!(call(&app, "state", json!({}))["targets"][0]["scans"][0]["error"], "error.no_engine");
    play(&app, "BBOT\nwww.blacklanternsecurity.com/bbot\n3.1.1\n", "", Err("off".into()));
    assert_eq!(call(&app, "engine.check", json!({}))["version"], "3.1.1");
}

#[test]
fn explains_makes_a_task_and_remembers_what_helped() {
    let app = App::test("ko");
    let id = site(&app);
    let advice = json!({ "meaning": "m", "steps": ["one", "two"], "check": "c" });
    let asked = play(&app, SCAN, "", Ok(advice.clone()));
    scan(&app, id, WEB);
    let finding = call(&app, "state", json!({}))["findings"][0]["id"].clone();
    call(&app, "finding.note", json!({ "id": finding, "text": "키를 바꿨다" }));
    assert_eq!(call(&app, "finding.explain", json!({ "id": finding }))["advice"], advice);
    assert_eq!(call(&app, "finding.task", json!({ "id": finding }))["task"], "task:T-1");
    let asked = lock(&asked).clone();
    let of = |m: &str| asked.iter().find(|a| a["method"] == m).unwrap()["params"].clone();
    let input = of("host.model_json")["input"].as_str().unwrap().to_string();
    assert!(input.contains("키를 바꿨다") && !input.contains("part1234567890"), "{input}");
    let task = of("host.call");
    assert_eq!(task["method"], "app.capture");
    assert_eq!(task["args"]["title"], "고치기: BadSecrets - Known Secret (127.0.0.1)");
    assert!(task["args"]["body"].as_str().unwrap().contains("- [ ] two"));
    play(&app, "", "", Err("off".into()));
    assert_eq!(fails(&app, "finding.explain", json!({ "id": finding })), "error.no_ai");
}

#[test]
fn chooses_a_check_and_starts_nothing() {
    let app = App::test("en");
    let id = site(&app);
    let shop = call(&app, "target.add", json!({ "value": "shop.example.com", "confirmed": true }))["id"].clone();
    play(&app, "", "", Ok(json!({ "target_id": shop, "level": PASSIVE, "why": "w" })));
    assert_eq!(call(&app, "route", json!({ "text": "old pages" })), json!({ "by": "model", "target_id": shop, "level": PASSIVE, "why": "w" }));
    play(&app, "", "", Ok(json!({ "target_id": id, "level": PASSIVE, "why": "w" })));
    assert_eq!(call(&app, "route", json!({ "text": "x" }))["level"], WEB);
    play(&app, "", "", Ok(json!({ "target_id": 999, "level": WEB, "why": "w" })));
    assert_eq!(call(&app, "route", json!({ "text": "x" }))["target_id"], Value::Null);
    play(&app, "", "", Err("off".into()));
    let ruled = call(&app, "route", json!({ "text": "is shop.example.com fine?" }));
    assert_eq!((&ruled["by"], &ruled["target_id"]), (&json!("rules"), &shop));
    assert!(call(&app, "state", json!({}))["targets"].as_array().unwrap().iter().all(|t| t["scans"] == json!([])));
}

#[test]
fn finds_attackers_in_a_log() {
    let line = |ip: &str, path: &str, status: u16, agent: &str| format!("{ip} - - [29/Dec/2026:10:00:00 +0900] \"GET {path} HTTP/1.1\" {status} 5 \"-\" \"{agent}\"");
    let mut log = vec![line("192.0.2.1", "/", 200, "Mozilla/5.0"), line("192.0.2.1", "/missing", 404, "Mozilla/5.0"), line("192.0.2.9", "/.env", 404, "sqlmap/1.9"), "noise".into()];
    log.extend((0..130).map(|n| line("192.0.2.5", &format!("/p{n}"), 404, "Mozilla/5.0")));
    let r = logs::check(&log.join("\n")).unwrap();
    assert_eq!((&r["lines"], &r["visitors"], &r["suspects"]), (&json!(133), &json!(3), &json!(2)));
    let kinds = |n: usize| r["rows"][n]["signs"].as_array().unwrap().iter().map(|s| s["kind"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!((kinds(0), kinds(1)), (vec!["guess".to_string(), "burst".into()], vec!["scanner".to_string(), "probe".into()]));
    assert_eq!(logs::check("hello").unwrap_err().1, "error.not_a_log");
}

#[test]
fn asks_before_reaching_a_site() {
    let app = App::test("en");
    let add = json!({ "action": "add_target", "value": "Example.com" });
    assert!(tools::call(&app, "security_scan_edit", &add, None, false).unwrap_err().1.contains("approval"));
    let card = tools::card(&app, "security_scan_edit", &add, "ko").unwrap();
    assert!(card["rows"][1]["value"].as_str().unwrap().contains("허락"));
    let id = tools::call(&app, "security_scan_edit", &add, Some(&card["stamp"]), false).unwrap()["result"]["id"].clone();
    let scan = json!({ "action": "scan", "id": id, "level": PASSIVE });
    let card = tools::card(&app, "security_scan_edit", &scan, "en").unwrap();
    let other = json!({ "action": "scan", "id": id, "level": WEB });
    assert!(tools::call(&app, "security_scan_edit", &other, Some(&card["stamp"]), false).is_err());
    let server = Server(app.clone());
    assert_eq!(server.call("security_scan_edit", &scan)["isError"], true);
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null()));
    assert_eq!(tools::list(false)[1]["ask"], json!(["add_target", "scan"]));
    let read = server.call("security_scan_findings", &json!({}));
    assert!(read["content"][1]["text"].as_str().unwrap().contains("example.com"));
}

/// Every method of the screen is a tool of the assistant, or says why not.
#[test]
fn leaves_no_method_without_a_tool_or_a_reason() {
    let of = |m: &str| match m {
        "state" => "security_scan_findings",
        "target.add" | "scan.start" | "finding.state" | "finding.note" => "security_scan_edit",
        "rev" => "- only tells the screen to read again",
        "engine.check" => "- a scan says by itself when BBOT is missing",
        "target.delete" => "- the person removes a site with its history",
        "finding.explain" | "route" => "- the assistant does this itself",
        "finding.task" => "- the assistant has the app's own task tools",
        "logs.check" => "- the log stays on the screen and is not kept",
        "sample.load" | "sample.clear" => "- a look around for a person",
        _ => "",
    };
    let names: Vec<Value> = tools::list(false).iter().map(|t| t["name"].clone()).collect();
    for m in METHODS {
        assert!(of(m).starts_with("- ") || names.contains(&json!(of(m))), "{m}");
    }
}

#[test]
fn shows_a_sample_and_removes_only_it() {
    let app = App::test("ko");
    site(&app);
    assert_eq!(call(&app, "sample.load", json!({}))["added"], 3);
    assert_eq!(call(&app, "state", json!({}))["sample"], true);
    call(&app, "sample.clear", json!({}));
    let s = call(&app, "state", json!({}));
    assert_eq!((s["targets"].as_array().unwrap().len(), &s["findings"], &s["sample"]), (1, &json!([]), &json!(false)));
}
