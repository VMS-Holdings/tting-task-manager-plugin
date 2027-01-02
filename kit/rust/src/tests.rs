use crate::app::{App, Plugin, Table, listen};
use crate::mcp::Server;
use crate::rpc::{NOT_FOUND, Out, Rpc};
use crate::tools::{Act, Asked, Edit, Plan, Tool, done};
use crate::{db, find_app_env, net};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

const SQL: &[&str] = &["CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT; CREATE TABLE rows (n INTEGER) STRICT;"];
const READ: Tool = Tool { name: "t_rows", does: "Counts.", reads: true, props: || json!({}), need: &[], covers: &["state"] };
const ACTS: &[Act] = &[
    Act { name: "add", does: "Adds one.", needs: &["n"], asks: false, covers: &["add"] },
    Act { name: "clear", does: "Removes all.", needs: &[], asks: true, covers: &["clear"] },
];
const EDIT: Edit = Edit { name: "t_edit", does: "Changes rows.", props: || json!({ "n": { "type": "integer" } }), acts: ACTS };

const DATA: &[Table] = &[Table { name: "rows", reads: &["t_rows"], changes: &["t_edit"], why: "" }];

struct Small {
    methods: &'static [&'static str],
    migrations: &'static [&'static str],
    data: &'static [Table],
    gives: &'static [&'static str],
}
const GOOD: Small = Small { methods: &["state", "add", "clear", "send", "rev"], migrations: SQL, data: DATA, gives: &["t_rows"] };

fn rows(c: &rusqlite::Connection) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM rows", [])?)
}

impl Plugin for Small {
    fn id(&self) -> &'static str {
        "small_one"
    }
    fn migrations(&self) -> &'static [&'static str] {
        self.migrations
    }
    fn methods(&self) -> &'static [&'static str] {
        self.methods
    }
    fn call(&self, app: &App, method: &str, _: &Value) -> Rpc {
        Ok(json!({ "method": method, "rows": rows(&app.db()?)? }))
    }
    fn tools(&self) -> &'static [Tool] {
        &[READ]
    }
    fn tool(&self, app: &App, _: &str, _: &Value) -> Rpc {
        done("Counted.", json!({ "rows": rows(&app.db()?)? }))
    }
    fn edits(&self) -> &'static [Edit] {
        &[EDIT]
    }
    fn plan(&self, asked: &Asked) -> Out<Plan> {
        if asked.action == "add" {
            let n = asked.args["n"].as_i64();
            return Ok(Plan::quiet(move |c| {
                c.execute("INSERT INTO rows VALUES (?1)", [n])?;
                done("Added.", json!({}))
            }));
        }
        let n = rows(asked.db)?;
        Ok(Plan::card("Clear".into(), vec![("Rows".into(), n.to_string())], &n, |c| {
            c.execute("DELETE FROM rows", [])?;
            done("Cleared.", json!({}))
        }))
    }
    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        &[("send", "Only a person sends."), ("rev", "The screen's own check.")]
    }
    fn also_asks(&self) -> &'static [&'static str] {
        &["send"]
    }
    fn data(&self) -> &'static [Table] {
        self.data
    }
    fn gives(&self) -> &'static [&'static str] {
        self.gives
    }
}

fn small(plugin: Small) -> Arc<App> {
    App::test(plugin, env!("CARGO_MANIFEST_DIR"), "en")
}

#[test]
fn answers_activate_with_the_whole_contract() {
    let app = small(GOOD);
    assert_eq!(app.problems(), Vec::<String>::new());
    let c = app.contract();
    assert_eq!(c["asks"], json!(["clear", "send"]));
    assert_eq!(c["left_out"]["rev"], "The screen's own check.");
    assert_eq!(c["tools"][0]["covers"], json!(["state"]));
    assert_eq!((&c["tools"][1]["covers"], &c["tools"][1]["ask"]), (&json!(["add", "clear"]), &json!(["clear"])));
    assert_eq!(c["data"]["rows"], json!({ "reads": ["t_rows"], "changes": ["t_edit"], "why": "" }));
    assert!(!c["data"]["settings"]["why"].as_str().unwrap().is_empty(), "the kit's own table has its reason");
}

#[test]
fn gives_another_plugin_a_tool() {
    let app = small(GOOD);
    assert_eq!(app.contract()["methods"], json!(["state", "add", "clear", "send", "rev", "t_rows"]));
    assert_eq!(app.handle("call", &json!({ "method": "t_rows", "args": {} })).unwrap(), json!({ "summary": "Counted.", "result": { "rows": 0 } }));
    let said = small(Small { gives: &["t_edit"], ..GOOD }).problems().join("\n");
    assert!(said.contains("`t_edit` is not a tool that only reads"), "{said}");
}

#[test]
fn finds_data_no_tool_reaches() {
    let said = |data| small(Small { data, ..GOOD }).problems().join("\n");
    assert_eq!(said(&[]), "", "a plugin of the first contract declares none");
    assert!(said(&[Table { name: "gone", reads: &["t_rows"], changes: &["t_edit"], why: "" }]).contains("does not name the table `rows`"));
    assert!(said(&[Table { name: "rows", reads: &["t_rows"], changes: &[], why: "" }]).contains("no tool changes `rows`"));
    assert_eq!(said(&[Table { name: "rows", reads: &["t_rows"], changes: &[], why: "Filled by the plugin itself." }]), "");
    assert!(said(&[Table { name: "rows", reads: &["t_edit"], changes: &["t_edit"], why: "" }]).contains("`t_edit` is not a tool that reads"));
}

#[test]
fn finds_what_is_not_declared() {
    let app = small(Small { methods: &["state", "add", "clear", "send", "export"], migrations: &["CREATE TABLE rows (n INTEGER) STRICT;"], ..GOOD });
    let said = app.problems().join("\n");
    assert!(said.contains("no tool covers `export`"), "{said}");
    assert!(said.contains("`rev` is not in methods()"), "{said}");
    assert!(said.contains("create the table `settings"), "{said}");
}

#[test]
fn refuses_a_method_that_is_not_declared() {
    let app = small(GOOD);
    assert_eq!(app.call("state", &json!({})).unwrap()["rows"], 0);
    assert_eq!(app.call("nothing", &json!({})).unwrap_err().0, NOT_FOUND);
    assert_eq!(app.handle("nothing", &json!({})).unwrap_err().0, NOT_FOUND);
}

#[test]
fn runs_only_what_the_card_showed() {
    let app = small(GOOD);
    let add = json!({ "action": "add", "n": 1 });
    let clear = json!({ "action": "clear" });
    app.tool("t_edit", &add, None, false).unwrap();
    assert!(app.tool("t_edit", &clear, None, false).unwrap_err().1.contains("approval"));
    let card = app.card("t_edit", &clear, "en").unwrap();
    assert_eq!(card["rows"][0], json!({ "label": "Rows", "value": "1" }));
    app.tool("t_edit", &add, None, false).unwrap();
    assert!(app.tool("t_edit", &clear, Some(&card["stamp"]), false).unwrap_err().1.contains("no longer"));
    assert_eq!(app.call("state", &json!({})).unwrap()["rows"], 2);
    let card = app.card("t_edit", &clear, "en").unwrap();
    app.tool("t_edit", &clear, Some(&card["stamp"]), false).unwrap();
    assert_eq!(app.call("state", &json!({})).unwrap()["rows"], 0);
}

#[test]
fn gives_nothing_that_asks_outside_the_app() {
    let server = Server(small(GOOD));
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!((&init["result"]["protocolVersion"], &init["result"]["serverInfo"]["name"]), (&json!("2024-11-05"), &json!("small-one")));
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let listed = server.handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
    let edit = &listed["result"]["tools"][1];
    assert_eq!(edit["inputSchema"]["properties"]["action"]["enum"], json!(["add"]));
    assert!(edit["ask"].is_null() && edit["covers"].is_null());
    assert_eq!(server.call("t_edit", &json!({ "action": "clear" }))["isError"], true);
    assert_eq!(server.call("t_nothing", &json!({}))["isError"], true);
    assert_eq!(server.call("t_rows", &json!({}))["content"][0]["text"], "Counted.");
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    let empty_first = |key: &str| Some(if key.starts_with("TTING_OS_") { "os" } else { "" }.to_string());
    assert_eq!(find_app_env("PLUGIN_DB", empty_first).as_deref(), Some("os"));
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}

fn with_write_ahead_log(app: &App) -> PathBuf {
    let db = app.env().db;
    db::open(&db, SQL).unwrap().pragma_update(None, "journal_mode", "WAL").unwrap();
    db
}

fn logs(db: &Path) -> usize {
    ["-wal", "-shm"].iter().filter(|end| PathBuf::from(format!("{}{end}", db.display())).exists()).count()
}

const READS: &str = "PLUGIN_KIT_TEST_READS";

/// Another program that opens the storage again and again. It runs on its own only when the test below starts it.
#[test]
fn reads_from_outside() {
    let Ok(db) = std::env::var(READS) else { return };
    let look = || {
        let c = rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        // Most programs do not wait, and rusqlite does by itself.
        c.busy_timeout(std::time::Duration::ZERO)?;
        c.query_row("SELECT count(*) FROM rows", [], |r| r.get::<_, i64>(0))
    };
    let refused: Vec<String> = (0..2000).filter_map(|_| look().err()).map(|e| e.to_string()).collect();
    assert_eq!(refused, Vec::<String>::new());
}

#[test]
fn lets_other_programs_read_while_it_answers() {
    let app = small(GOOD);
    let db = with_write_ahead_log(&app);
    app.call("state", &json!({})).unwrap();
    let mut reader = Command::new(std::env::current_exe().unwrap()).args(["--exact", "tests::reads_from_outside"]).env(READS, &db).spawn().unwrap();
    let ended = loop {
        app.call("state", &json!({})).unwrap();
        if let Some(status) = reader.try_wait().unwrap() {
            break status;
        }
    };
    assert!(ended.success());
}

#[test]
fn keeps_the_storage_open_until_it_is_stopped() {
    let app = small(GOOD);
    let db = with_write_ahead_log(&app);
    assert_eq!(logs(&db), 0);
    app.call("state", &json!({})).unwrap();
    assert_eq!(logs(&db), 2, "open between two requests");

    let moved = app.env().data.join("moved");
    app.handle("activate", &json!({ "host": { "data_dir": moved, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    assert_eq!(logs(&db), 0, "the storage it was in before is closed");

    let app = small(GOOD);
    let db = with_write_ahead_log(&app);
    let add = json!({ "method": "tool", "params": { "name": "t_edit", "args": { "action": "add", "n": 1 } } });
    let asked = format!("{add}\n{add}\n{add}\n{}\n", json!({ "method": "dispose" }));
    listen(&app, asked.as_bytes());
    assert_eq!(logs(&db), 0, "nothing is left beside it");
    assert_eq!(rows(&db::open(&db, SQL).unwrap()).unwrap(), 3, "what was asked before the end is done");
    app.call("state", &json!({})).unwrap();
    assert_eq!(logs(&db), 0, "a request that ends later does not open it for good");
}

#[test]
fn closes_the_storage_with_the_mcp_server() {
    let data = small(GOOD).env().data;
    let db = data.join("small_one.sqlite");
    db::open(&db, SQL).unwrap().pragma_update(None, "journal_mode", "WAL").unwrap();
    let server = Server(App::alone(GOOD, data, Path::new(env!("CARGO_MANIFEST_DIR"))));
    assert_eq!(server.call("t_rows", &json!({}))["content"][0]["text"], "Counted.");
    assert_eq!(logs(&db), 2);
    drop(server);
    assert_eq!(logs(&db), 0);
}

#[cfg(unix)]
#[test]
fn takes_a_storage_that_was_put_in_place_of_the_old_one() {
    let app = small(GOOD);
    let db = with_write_ahead_log(&app);
    app.tool("t_edit", &json!({ "action": "add", "n": 1 }), None, false).unwrap();
    std::fs::remove_dir_all(&app.env().data).unwrap();
    let new = with_write_ahead_log(&app);
    let other = db::open(&new, SQL).unwrap();
    other.execute("INSERT INTO rows VALUES (1), (2)", []).unwrap();
    assert_eq!(app.call("state", &json!({})).unwrap()["rows"], 2);
    assert_eq!(logs(&db), 2, "the log of the new one stays when the old one is closed");
    drop(other);
    assert_eq!(app.call("state", &json!({})).unwrap()["rows"], 2);
    assert_eq!(logs(&db), 2);
}

#[test]
fn stays_out_of_private_networks() {
    for ip in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "255.255.255.255", "224.0.0.1", "198.18.0.1", "::1", "::", "fe80::1", "fc00::1", "::ffff:127.0.0.1", "::ffff:8.8.8.8", "::127.0.0.1", "64:ff9b::a00:1", "2002:7f00:1::", "2001::1", "2001:db8::1", "ff02::1"] {
        assert!(!net::is_public(ip.parse().unwrap()), "{ip}");
    }
    for ip in ["8.8.8.8", "1.1.1.1", "2606:4700::1111", "2001:4860:4860::8888", "64:ff9b::808:808"] {
        assert!(net::is_public(ip.parse().unwrap()), "{ip}");
    }
    let why = |name: &str| net::public_only(name).unwrap_err().kind();
    assert_eq!(why("localhost:80"), std::io::ErrorKind::PermissionDenied);
    assert_eq!(why("[::ffff:10.0.0.1]:80"), std::io::ErrorKind::PermissionDenied);
    assert_eq!(net::public_only("8.8.8.8:53").unwrap().len(), 1);
}
