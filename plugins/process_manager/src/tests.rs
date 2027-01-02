//! The whole way through, with a stand-in for the app.
use crate::app::App;
use crate::group::groups;
use crate::history::{self, forget, keep};
use crate::look::{Machine, Proc, Seen, Snapshot, whole_path};
use crate::rpc::{Out, lock};
use crate::{LANGS, mcp, tools};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const T: u64 = 1_766_300_000_000;
const GB: u64 = 1 << 30;

fn proc(pid: u32, parent: u32, path: &str) -> Proc {
    let name = path.rsplit(['/', '\\']).next().unwrap().to_string();
    Proc { pid, parent: Some(parent), started: T / 1000 - 1000, name, path: Some(path.into()), cmd: path.into(), mine: true, cpu_ms: Some(0), mem: Some(GB), read: Some(0), written: Some(0), ..Default::default() }
}

fn names(items: &[Proc]) -> Vec<String> {
    groups(items).into_iter().map(|g| g.name).collect()
}

fn item(pid: u32, parent: u32, name: &str, cpu_ms: u64, guarded: bool) -> Value {
    json!({ "pid": pid, "parent": parent, "started": T / 1000 - 1000, "name": name, "path": format!("/opt/{name}/{name}"), "cwd": "/work", "cmd": format!("{name} --run"), "user": "me", "mine": true,
        "cpu_ms": cpu_ms, "mem": GB, "read": 0, "written": 0, "guarded": guarded })
}

/// Every call that reached the app.
type Said = Arc<Mutex<Vec<(String, Value)>>>;

/// An app of two cores where `busy` uses one of them.
fn with_app() -> (Arc<App>, Said) {
    let (app, said) = (App::test(), Arc::new(Mutex::new(vec![])));
    let (kept, reads) = (said.clone(), AtomicU64::new(0));
    *lock(&app.host.stand_in) = Some(Arc::new(move |method, args| {
        lock(&kept).push((method.to_string(), args.clone()));
        Ok(match method {
            "process.list" => {
                let n = reads.fetch_add(1, Ordering::Relaxed);
                json!({ "at": T + n * 1000, "machine": { "os": "macOS", "cores": [80.0, 20.0], "mem_total": 16 * GB, "mem_used": 8 * GB, "net_in": n * 2000 },
                    "items": [item(1, 0, "init", 0, true), item(10, 1, "busy", n * 1000, false), item(11, 10, "helper", 0, false), item(12, 11, "deep", 0, false)] })
            }
            "process.detail" => json!({ "slow": false, "slow_sticks": false }),
            "process.ports" => json!({ "items": [{ "proto": "tcp", "addr": "127.0.0.1", "port": 3000, "pid": 10, "listening": true }, { "proto": "tcp", "addr": "10.0.0.2", "port": 5000, "pid": null, "listening": false }] }),
            "process.holders" if args["path"] == "/gone" => return Err("/gone: not found".into()),
            "process.holders" => json!({ "pids": [11, 999] }),
            "process.end" => json!({ "items": [{ "pid": 10, "name": "busy", "outcome": "ended" }, { "pid": 11, "name": "helper", "outcome": "running" }] }),
            "process.slow" => json!({ "changed": 1 }),
            _ => return Err(format!("unknown: {method}")),
        })
    }));
    (app, said)
}

fn call(app: &Arc<App>, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method} {args}: {}", e.1))
}

fn told(r: Out<Value>) -> String {
    r.expect_err("should fail").1
}

#[test]
fn rates_are_what_was_used_between_two_reads() {
    let machine = |read, cores| Machine { cores, disk_read: read, ..Default::default() };
    let mut p = proc(5, 1, "/opt/a/a");
    (p.cpu_ms, p.read) = (Some(9000), Some(1000));
    let before = Snapshot { at: T, machine: machine(100, vec![0.0; 4]), items: vec![p.clone()] };
    (p.cpu_ms, p.read, p.written) = (Some(11_000), Some(5000), None);
    let mut young = proc(6, 1, "/opt/b/b");
    (young.started, young.cpu_ms) = (T / 1000 + 1, Some(1000));
    // Another process that got the number 5, and one that ran all along but was not seen before.
    let mut late = proc(7, 1, "/opt/c/c");
    (late.cpu_ms, late.read) = (Some(500_000), Some(GB));
    let now = Snapshot { at: T + 2000, machine: machine(4100, vec![50.0, 0.0, 0.0, 0.0]), items: vec![p, young, late] };
    let seen = Seen::between(&before, now);
    assert_eq!((seen.uses[0].cpu, seen.uses[0].read, seen.uses[0].written), (Some(25.0), Some(2000), None));
    assert_eq!(seen.uses[1].cpu, Some(12.5));
    assert_eq!((seen.uses[2].cpu, seen.uses[2].read), (Some(0.0), Some(0)));
    assert_eq!((seen.flow.disk_read, seen.now.machine.cpu()), (2000, 12.5));
}

#[test]
fn a_look_right_after_another_compares_with_the_one_before() {
    let (app, times) = (App::test(), Mutex::new(vec![0u64, 2000, 2010]));
    *lock(&app.host.stand_in) = Some(Arc::new(move |_, _| {
        let at = lock(&times).remove(0);
        Ok(json!({ "at": T + at, "machine": { "cores": [0.0] }, "items": [item(10, 1, "half", at / 20 * 10, false)] }))
    }));
    for _ in 0..2 {
        assert_eq!(call(&app, "processes.list", json!({}))["rows"][0]["cpu"].as_f64().map(f64::round), Some(50.0));
    }
}

#[test]
fn a_program_and_its_helpers_are_one_app() {
    let mac = [
        proc(1, 0, "/sbin/launchd"),
        proc(2, 1, "/Applications/Web.app/Contents/MacOS/Web"),
        proc(3, 2, "/Applications/Web.app/Contents/Frameworks/Web Helper.app/Contents/MacOS/Web Helper"),
        proc(4, 1, "/usr/libexec/one"),
        proc(5, 4, "/usr/libexec/two"),
    ];
    assert_eq!(names(&mac), ["launchd", "Web", "Web", "one", "two"]);
    let windows = [
        proc(1, 0, r"C:\Windows\explorer.exe"),
        proc(2, 1, r"C:\Program Files\Web\web.exe"),
        proc(3, 2, r"C:\Program Files\Web\96.0\gpu.exe"),
        proc(4, 1, r"C:\Windows\System32\svchost.exe"),
        proc(5, 2, r"C:\Program Files\Webber\other.exe"),
    ];
    assert_eq!(names(&windows), ["explorer", "web", "web", "svchost", "other"]);
    let linux = [proc(1, 0, "/usr/lib/systemd/systemd"), proc(2, 1, "/usr/lib/web/web"), proc(3, 2, "/usr/lib/web/web-content"), proc(4, 1, "/usr/bin/bash"), proc(5, 4, "/usr/bin/vim")];
    assert_eq!(names(&linux), ["systemd", "web", "web", "bash", "vim"]);
    // The parent's number was given to a process that started later.
    let mut stolen = [proc(2, 1, "/opt/web/web"), proc(3, 2, "/opt/web/helper")];
    stolen[0].started += 10;
    assert_eq!(names(&stolen), ["web", "helper"]);
}

#[test]
fn the_screen_reads_processes_ports_and_files() {
    let (app, said) = with_app();
    let v = call(&app, "processes.list", json!({}));
    let busy = v["rows"].as_array().unwrap().iter().find(|r| r["pid"] == 10).unwrap().clone();
    assert_eq!((busy["cpu"].as_f64(), &busy["app_name"], &v["machine"]["cpu"], &v["machine"]["flow"]["net_in"]), (Some(50.0), &json!("busy"), &json!(50.0), &json!(2000)));
    let d = call(&app, "processes.detail", json!({ "pid": 10, "started": busy["started"] }));
    assert_eq!((&d["cwd"], d["ports"].as_array().unwrap().len()), (&json!("/work"), 1));
    assert_eq!(told(app.call("processes.detail", &json!({ "pid": 10, "started": 1 }))), "error.gone");
    let ports = call(&app, "ports.list", json!({}));
    assert_eq!((&ports["rows"][0]["name"], &ports["rows"][1]["name"]), (&json!("busy"), &Value::Null));
    let users = call(&app, "files.users", json!({ "path": " \"/work/a b.txt\" " }));
    assert_eq!((&users["path"], &users["rows"][0]["name"], users["rows"].as_array().unwrap().len()), (&json!("/work/a b.txt"), &json!("helper"), 1));
    assert_eq!(told(app.call("files.users", &json!({ "path": "a.txt" }))), "error.path_full");
    assert_eq!(told(app.call("files.users", &json!({ "path": "/gone" }))), "error.path_missing");
    assert!(!lock(&said).iter().any(|c| c.0 == "process.end"));
    *lock(&app.host.stand_in) = Some(Arc::new(|_, _| Err("process:read is turned off for this plugin".into())));
    assert_eq!(told(app.call("ports.list", &json!({}))), "error.no_permission");
}

#[test]
fn paths_are_taken_as_people_paste_them() {
    let p = |s| whole_path(s, Some("/home/me"));
    assert_eq!(p("~/a.txt").as_deref(), Some("/home/me/a.txt"));
    assert_eq!(p("'/a/b'").as_deref(), Some("/a/b"));
    assert_eq!(p(r"C:\a").as_deref(), Some(r"C:\a"));
    assert_eq!(p(r"\\server\share").as_deref(), Some(r"\\server\share"));
    assert_eq!((p("a/b"), p("~you/a"), p(""), p("C:a")), (None, None, None, None));
}

/// The app counts what a plugin asks after it answered `tick` as use, and does not update a plugin in use.
#[test]
fn the_past_is_written_before_tick_is_answered() {
    let app = App::test();
    let at = Arc::new(AtomicU64::new(T));
    let (clock, reads) = (at.clone(), Arc::new(AtomicU64::new(0)));
    let asked = reads.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_, _| {
        asked.fetch_add(1, Ordering::Relaxed);
        let at = clock.load(Ordering::Relaxed);
        Ok(json!({ "at": at, "machine": { "os": "macOS", "cores": [50.0], "mem_total": 16 * GB, "mem_used": 8 * GB }, "items": [item(10, 1, "busy", at - T, false)] }))
    }));
    let rows = |after_ms: u64| {
        at.fetch_add(after_ms, Ordering::Relaxed);
        app.handle("tick", &json!({})).unwrap();
        crate::db::count(&app.db().unwrap(), "SELECT count(*) FROM samples", []).unwrap()
    };
    // The first look has nothing to compare with, and one 5 seconds later is too soon.
    assert_eq!([rows(0), rows(5_000), rows(55_000), rows(60_000)], [0, 0, 1, 2]);
    // The computer slept: no row, and the next minute has one again.
    assert_eq!([rows(3_600_000), rows(60_000)], [2, 3]);
    assert_eq!(reads.load(Ordering::Relaxed), 6);
    let v = app.handle("activate", &json!({ "host": { "data_dir": std::env::temp_dir(), "db_path": app.env().db } })).unwrap();
    assert_eq!(v["tick"], true);
}

#[test]
fn the_past_is_kept_averaged_and_deleted() {
    let app = App::test();
    let mut c = app.db().unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64 / 60_000;
    for i in 0..10 {
        let mut items: Vec<Proc> = (0..20).map(|n| proc(100 + n, 1, &format!("/opt/p{n}/p{n}"))).collect();
        items[3].cpu_ms = Some(if i == 9 { 60_000 } else { 0 });
        let before = Snapshot { at: (now - 10 + i) * 60_000 - 60_000, items: items.iter().map(|p| Proc { cpu_ms: Some(0), ..p.clone() }).collect(), ..Default::default() };
        let machine = Machine { cores: vec![i as f64 * 10.0], mem_total: 16 * GB, mem_used: 8 * GB, ..Default::default() };
        let seen = Seen::between(&before, Snapshot { at: before.at + 60_000, machine, items });
        keep(&mut c, &seen, None).unwrap();
        keep(&mut c, &seen, None).unwrap();
    }
    let v = call(&app, "history.line", json!({ "range": "hour" }));
    let points = v["points"].as_array().unwrap();
    assert_eq!((points.len(), points[9]["cpu"].as_f64(), v["days"].as_i64()), (10, Some(90.0), Some(30)));
    let day = call(&app, "history.line", json!({ "range": "day" }));
    assert!(day["points"].as_array().unwrap().len() <= 3);
    let at = call(&app, "history.at", json!({ "range": "hour", "at": points[9]["at"] }));
    assert_eq!((&at["rows"][0]["name"], at["rows"][0]["cpu"].as_f64()), (&json!("p3"), Some(100.0)));
    assert_eq!(told(app.call("history.line", &json!({ "range": "year" }))), "error.bad_range");
    let (_, told_v) = history::told(&app, &json!({ "range": "hour" })).unwrap();
    assert_eq!((&told_v["apps"][0]["name"], told_v["apps"][0]["cpu"].as_f64()), (&json!("p3"), Some(10.0)));
    let clock = told_v["points"].as_array().unwrap().last().unwrap()["at"].clone();
    assert!(history::told(&app, &json!({ "at": clock })).unwrap().1["computer"].as_array().is_some_and(|x| !x.is_empty()));
    assert_eq!(history::told(&app, &json!({ "at": "2001-01-01 09:30" })).unwrap().1["computer"], json!([]));
    assert_eq!(history::told(&app, &json!({ "at": "yesterday" })).unwrap_err().1, "error.bad_time");
    forget(&c, i64::MAX).unwrap();
    for table in ["samples", "busy", "apps"] {
        assert_eq!(crate::db::count(&c, &format!("SELECT count(*) FROM {table}"), []).unwrap(), 0, "{table}");
    }
}

#[test]
fn settings_decide_how_long_and_how_often() {
    let (app, _) = with_app();
    assert_eq!(call(&app, "base.meta", json!({})), json!({ "refresh": 2, "days": 30 }));
    app.handle("config_changed", &json!({ "config": { "history_days": "off", "refresh": "5" } })).unwrap();
    assert_eq!(call(&app, "base.meta", json!({})), json!({ "refresh": 5, "days": null }));
}

#[test]
fn ending_runs_only_what_the_card_named() {
    let (app, said) = with_app();
    let args = json!({ "action": "end", "pids": [10], "children": true });
    let card = app.handle("tool_card", &json!({ "name": "edit_process", "args": args, "lang": "ko" })).unwrap();
    assert_eq!((card["title"].as_str(), card["rows"][0]["label"].as_str()), (Some("프로세스를 끝낼까요?"), Some("busy (10)")));
    assert!(card["rows"].as_array().unwrap().iter().any(|r| r["value"] == "2") && card["rows"].as_array().unwrap().len() <= 12, "{card}");
    let run = |args: &Value, stamp: &Value| app.handle("tool", &json!({ "name": "edit_process", "args": args, "stamp": stamp }));
    let other = json!({ "action": "force_end", "pids": [10], "children": true });
    assert!(told(run(&other, &card["stamp"])).contains("not what runs now"));
    assert!(told(run(&args, &Value::Null)).contains("not what runs now"));
    assert!(!lock(&said).iter().any(|c| c.0 == "process.end"));
    let done = run(&args, &card["stamp"]).unwrap();
    assert!(done["summary"].as_str().unwrap().starts_with("1 ended. 1 still running"), "{done}");
    let sent = lock(&said).iter().find(|c| c.0 == "process.end").unwrap().1.clone();
    assert_eq!(sent, json!({ "targets": [{ "pid": 10, "started": T / 1000 - 1000 }], "children": true, "force": false }));
    for (args, why) in [(json!({ "action": "end", "pids": [1] }), "protected"), (json!({ "action": "end", "pids": [77] }), "No process has the id 77"), (json!({ "action": "end" }), "at least one"), (json!({ "action": "pause", "pids": [10] }), "must be one of")] {
        assert!(told(app.handle("tool_card", &json!({ "name": "edit_process", "args": args }))).contains(why), "{why}");
    }
}

#[test]
fn an_assistant_reads_with_words_it_can_use() {
    let (app, _) = with_app();
    let tool = |name: &str, args: Value| tools::call(&app, name, &args, None, false).unwrap()["result"].clone();
    let apps = tool("process_list", json!({}));
    assert_eq!((&apps["rows"][0]["app"], apps["rows"][0]["cpu_percent"].as_f64(), &apps["rows"][0]["main_pids"]), (&json!("busy"), Some(50.0), &json!([10])));
    let one = tool("process_list", json!({ "by": "process", "query": "HELP", "limit": 5 }));
    assert_eq!((one["rows"].as_array().unwrap().len(), &one["rows"][0]["pid"]), (1, &json!(11)));
    let system = tool("process_system", json!({}));
    assert_eq!((&system["most_cpu"][0]["app"], system["mem_total_gb"].as_f64()), (&json!("busy"), Some(16.0)));
    assert_eq!(tool("process_ports", json!({}))["rows"].as_array().unwrap().len(), 1);
    assert_eq!(tool("process_ports", json!({ "all": true, "port": 5000 }))["rows"].as_array().unwrap().len(), 1);
    assert!(told(tools::call(&app, "process_file_users", &json!({ "path": "x" }), None, false)).starts_with("Enter the full path"));
    for t in tools::list(false) {
        assert_eq!(t["annotations"]["readOnlyHint"] == false, t["name"] == "edit_process");
    }
}

#[test]
fn outside_the_app_only_the_past_can_be_read() {
    let app = App::test();
    let ask = |method: &str, params: Value| mcp::handle(&app, &json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })).unwrap()["result"].clone();
    let list = ask("tools/list", json!({}));
    assert_eq!(list["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect::<Vec<_>>(), ["process_history"]);
    assert_eq!(ask("tools/call", json!({ "name": "edit_process", "arguments": {} }))["isError"], true);
    assert!(ask("tools/call", json!({ "name": "process_history", "arguments": {} }))["isError"].is_null());
}

#[test]
fn every_key_the_process_uses_is_in_every_language() {
    let texts = App::test().env().texts;
    let code = [include_str!("look.rs"), include_str!("history.rs"), include_str!("app.rs"), include_str!("db.rs"), include_str!("rpc.rs"), include_str!("tools.rs")].concat();
    let mut keys: Vec<String> = code.split('"').filter(|s| (s.starts_with("error.") || s.starts_with("card.")) && s.len() > 6 && s.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_') && !s.ends_with(['_', '.'])).map(String::from).collect();
    for a in ["end", "force_end", "slow_down", "full_speed"] {
        keys.extend([format!("card.{a}"), format!("card.note_{a}")]);
    }
    assert!(keys.len() > 15);
    for lang in LANGS {
        for k in &keys {
            assert_ne!(&texts.t(lang, k, &[]), k, "{lang} {k}");
        }
    }
}

#[test]
fn every_method_and_table_is_reached_by_a_tool_or_says_why_not() {
    let (app, _) = with_app();
    let answer = app.handle("activate", &json!({ "host": { "data_dir": std::env::temp_dir(), "db_path": app.env().db } })).unwrap();
    let tools = answer["tools"].as_array().unwrap();
    let covered: Vec<&str> = tools.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in crate::app::METHODS {
        assert!(covered.contains(&m) != answer["left_out"][m].is_string(), "{m}");
    }
    let c = app.db().unwrap();
    for table in crate::db::all(&c, "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get::<_, String>(0)).unwrap() {
        assert!(answer["data"][&table]["why"].is_string(), "{table}");
    }
    assert_eq!(answer["asks"], json!([]));
}

/// The app asks a person for these when the assistant presses for them, and the tool has its card.
#[test]
fn what_the_screen_has_the_app_do_has_a_tool_that_asks() {
    let (app, said) = with_app();
    let screen = [include_str!("../ui/end.js"), include_str!("../ui/processes.js"), include_str!("../ui/find.js"), include_str!("../ui/main.js")].concat();
    let mut pressed: Vec<&str> = screen.split("hostCall('").skip(1).map(|s| s.split('\'').next().unwrap()).collect();
    pressed.sort_unstable();
    for action in ["end", "slow_down"] {
        let args = json!({ "action": action, "pids": [10] });
        let card = tools::card(&app, "edit_process", &args, "en").unwrap();
        tools::call(&app, "edit_process", &args, Some(&card["stamp"]), false).unwrap();
    }
    let done: Vec<String> = lock(&said).iter().map(|c| c.0.clone()).filter(|m| ["process.end", "process.slow"].contains(&m.as_str())).collect();
    assert_eq!(done, pressed);
    assert!(tools::list(false).iter().all(|t| (t["name"] == "edit_process") == (t["ask"] == true)));
}

#[test]
fn arguments_that_do_not_fit_are_refused_and_null_is_none() {
    let (app, _) = with_app();
    let tool = |name: &str, args: Value| tools::call(&app, name, &args, None, false);
    let all = tool("process_list", json!({ "by": null, "sort": null, "query": null, "limit": null, "colour": null })).unwrap();
    assert_eq!((&all["result"]["total"], &all["result"]["rows"][0]["app"]), (&json!(4), &json!("busy")));
    for (name, args, why) in [
        ("process_list", json!({ "sort": "gpu" }), "`sort` must be one of: cpu, memory, disk"),
        ("process_list", json!({ "user": "me" }), "does not take `user`. It takes: by, limit, query, sort"),
        ("process_list", json!({ "limit": 201 }), "a whole number from 1 to 200"),
        ("process_system", json!({ "x": 1 }), "It takes: nothing"),
        ("process_ports", json!({ "port": "3000" }), "a whole number from 1 to 65535"),
        ("process_ports", json!({ "all": "yes" }), "true or false"),
        ("process_detail", json!({}), "`pid` needs"),
        ("process_detail", json!({ "pid": 77 }), "No process has the id 77"),
        ("process_history", json!({ "range": "year" }), "one of: hour, day, week, month"),
        ("process_history", json!({ "at": 930 }), "`at` must be a text"),
        ("edit_process", json!({ "action": "end", "pids": [10, "11"] }), "a list of 1 to 100 process ids"),
        ("edit_process", json!({ "action": "slow_down", "pids": [10], "children": true }), "only for `end` and `force_end`"),
    ] {
        assert!(told(tool(name, args.clone())).contains(why), "{name} {args}");
    }
    let args = json!({ "action": "slow_down", "pids": [10], "children": null });
    let card = tools::card(&app, "edit_process", &args, "en").unwrap();
    assert!(tools::call(&app, "edit_process", &args, Some(&card["stamp"]), false).is_ok());
}

#[test]
fn one_process_is_told_in_full() {
    let (app, _) = with_app();
    let v = tools::call(&app, "process_detail", &json!({ "pid": 10 }), None, false).unwrap()["result"].clone();
    assert_eq!((&v["name"], &v["working_folder"], &v["slowed_down"], &v["ports"][0]["port"]), (&json!("busy"), &json!("/work"), &json!(false), &json!(3000)));
    assert_eq!(v["started"].as_str().map(str::len), Some(16));
}

#[test]
fn ports_that_cannot_be_read_are_not_told_as_none() {
    let app = App::test();
    let refuse = Arc::new(AtomicBool::new(false));
    let down = refuse.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |method, _| match method {
        "process.list" => {
            let mut other = item(20, 1, "root's", 0, false);
            other["mine"] = json!(false);
            Ok(json!({ "at": T, "machine": { "cores": [0.0] }, "items": [item(10, 1, "quiet", 0, false), other] }))
        }
        "process.ports" if down.load(Ordering::Relaxed) => Err("ports: unavailable".into()),
        "process.ports" => Ok(json!({ "items": [] })),
        _ => Ok(json!({ "slow": false, "slow_sticks": false })),
    }));
    let ports = |pid: u32| tools::call(&app, "process_detail", &json!({ "pid": pid }), None, false).unwrap()["result"]["ports"].clone();
    assert_eq!((ports(10), ports(20)), (json!([]), Value::Null));
    refuse.store(true, Ordering::Relaxed);
    assert_eq!(ports(10), Value::Null);
}

#[test]
fn what_is_cut_off_is_counted() {
    let app = App::test();
    *lock(&app.host.stand_in) = Some(Arc::new(|_, _| {
        // 120 programs of one app that nothing of the app started, and one below the first.
        let mut items: Vec<Value> = (100..220).map(|pid| item(pid, 1, "many", 0, false)).collect();
        items.push(item(900, 100, "below", 0, false));
        Ok(json!({ "at": T, "machine": { "cores": [0.0] }, "items": items }))
    }));
    let v = tools::call(&app, "process_list", &json!({ "by": "process", "limit": 5 }), None, false).unwrap();
    assert_eq!((v["result"]["rows"].as_array().unwrap().len(), &v["result"]["total"]), (5, &json!(121)));
    let apps = tools::call(&app, "process_list", &json!({ "query": "many" }), None, false).unwrap()["result"].clone();
    assert_eq!((apps["rows"][0]["main_pids"].as_array().unwrap().len(), &apps["rows"][0]["main_pids_in_all"]), (100, &json!(120)));
    let pids: Vec<u32> = (100..112).collect();
    let card = tools::card(&app, "edit_process", &json!({ "action": "end", "pids": pids, "children": true }), "en").unwrap();
    let rows = card["rows"].as_array().unwrap();
    let values: Vec<&str> = rows[8..].iter().map(|r| r["value"].as_str().unwrap()).collect();
    assert_eq!((rows.len(), &values[..3]), (12, &["4", "1", "13312 MB"][..]));
}

#[test]
fn the_widget_gets_the_last_minute_and_nothing_older() {
    let app = App::test();
    let mut c = app.db().unwrap();
    let minute = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() / 60;
    let mut write = |at: u64, cpu: f64| {
        let machine = || Machine { cores: vec![cpu], mem_total: 16 * GB, mem_used: 8 * GB, ..Default::default() };
        let before = Snapshot { at: at * 60_000 - 60_000, machine: machine(), items: vec![proc(5, 1, "/opt/paint/paint")] };
        let mut items = before.items.clone();
        items[0].cpu_ms = Some(30_000);
        keep(&mut c, &Seen::between(&before, Snapshot { at: at * 60_000, machine: machine(), items }), None).unwrap();
    };
    write(minute - 10, 90.0);
    assert_eq!(call(&app, "history.last", json!({})), json!({ "days": 30, "refused": false, "now": null }));
    write(minute - 1, 40.0);
    let v = call(&app, "history.last", json!({}));
    assert_eq!((v["now"]["cpu"].as_f64(), &v["now"]["apps"][0]["name"], v["now"]["apps"][0]["cpu"].as_f64()), (Some(40.0), &json!("paint"), Some(50.0)));
    *lock(&app.host.stand_in) = Some(Arc::new(|_, _| Err("process:read is turned off for this plugin".into())));
    app.handle("tick", &json!({})).unwrap();
    assert_eq!(call(&app, "history.last", json!({}))["refused"], true);
}

#[test]
fn the_history_tool_tells_how_long_the_past_is_kept() {
    let (app, _) = with_app();
    let kept = || tools::call(&app, "process_history", &json!({}), None, false).unwrap()["result"]["kept_days"].clone();
    assert_eq!(kept(), 30);
    app.handle("config_changed", &json!({ "config": { "history_days": "off" } })).unwrap();
    assert_eq!(kept(), Value::Null);
}
