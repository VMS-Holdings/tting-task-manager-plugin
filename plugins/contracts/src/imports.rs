//! Many files at once, each to a contract of its own, read one after another behind the screen.
use crate::app::Cx;
use crate::contracts::{self, set_state};
use crate::db::{all as rows, count, one};
use crate::jobs::{self, Job};
use crate::read::{How, fill_contract};
use crate::rpc::{Out, Rpc, s, user};
use crate::{fields, files, read};
use rusqlite::Row;
use serde_json::{Value, json};

const MOST: usize = 100;
const KEPT: i64 = 50;

fn start(x: &Cx, a: &Value) -> Rpc {
    let given = a["files"].as_array().filter(|f| !f.is_empty()).ok_or_else(|| user("error.file_empty"))?;
    if given.len() > MOST {
        return Err(user("error.too_many"));
    }
    let folder = match &a["folder"] {
        Value::Number(n) => {
            fields::folder(x, n.as_i64().unwrap_or(0))?;
            json!(n)
        }
        Value::String(ai) if ai == "ai" => json!("ai"),
        _ => json!(contracts::basic_folder(x)?),
    };
    let options = json!({ "folder": folder, "naming": if a["naming"] == "file" { "file" } else { "ai" }, "check": a["check"] != false });
    x.c.execute("INSERT INTO imports (at, options) VALUES (?1, ?2)", (x.now, options.to_string()))?;
    let id = x.c.last_insert_rowid();
    for f in given {
        let state = if f["skip"] == true { "skip" } else { "run" };
        x.c.execute("INSERT INTO import_files (import, up, name, state) VALUES (?1, ?2, ?3, ?4)", (id, f["up"].as_i64(), files::whole(&s(f, "name")), state))?;
    }
    x.c.execute("DELETE FROM imports WHERE id NOT IN (SELECT id FROM imports ORDER BY id DESC LIMIT ?1)", [KEPT])?;
    go(x, id)?;
    Ok(json!({ "id": id }))
}

fn working(x: &Cx, import: i64) -> Out<bool> {
    Ok(count(x.c, "SELECT count(*) FROM jobs WHERE kind = 'import' AND ref = ?1 AND state = 'run'", [import])? > 0)
}

/// Reads what is left. Work that already goes on takes up what was added to it.
fn go(x: &Cx, import: i64) -> Out<()> {
    let left = count(x.c, "SELECT count(*) FROM import_files WHERE import = ?1 AND state = 'run'", [import])?;
    if left > 0 && !working(x, import)? {
        jobs::start(x, "import", Some(import), left, json!({ "import": import }), run)?;
    }
    Ok(())
}

struct Next {
    id: i64,
    up: Option<i64>,
    contract: Option<i64>,
}

fn run(job: &Job) -> Rpc {
    let import = job.input["import"].as_i64().unwrap_or(0);
    let mut options = Value::Null;
    job.app.read(|x| {
        let text = one(x.c, "SELECT options FROM imports WHERE id = ?1", [import], |r| r.get::<_, String>(0))?.unwrap_or_default();
        options = serde_json::from_str(&text).unwrap_or_default();
        Ok(Value::Null)
    })?;
    let (mut done, mut failed) = (0, 0);
    loop {
        let mut next = None;
        job.app.read(|x| {
            let row = |r: &Row<'_>| Ok(Next { id: r.get(0)?, up: r.get(1)?, contract: r.get(2)? });
            next = one(x.c, "SELECT id, up, contract FROM import_files WHERE import = ?1 AND state = 'run' ORDER BY id LIMIT 1", [import], row)?;
            Ok(Value::Null)
        })?;
        let Some(f) = next else { break };
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| if job.stopped() { Err(user("error.stopped")) } else { take(job, &f, &options) }));
        let (state, why) = match out.unwrap_or_else(|_| Err(user("error.failed"))) {
            Ok(why) => ("ok", why),
            Err(e) => ("fail", e.1),
        };
        if state == "ok" { done += 1 } else { failed += 1 }
        job.app.write(|x| {
            x.c.execute("UPDATE import_files SET state = ?2, why = ?3 WHERE id = ?1", (f.id, state, &why))?;
            // The file is kept, so its contract stays too: it can be read again or written by hand.
            let busy = rows(x.c, "SELECT c.id FROM contracts c JOIN import_files f ON f.contract = c.id WHERE f.id = ?1 AND c.state = 'busy'", [f.id], |r| r.get::<_, i64>(0))?;
            for id in busy {
                set_state(x, id, "fail", &why)?;
            }
            Ok(Value::Null)
        })?;
        job.step(done + failed);
    }
    if !job.stopped() {
        let key = if failed > 0 { "notice.imported_part".into() } else { crate::alerts::by_count("notice.imported", done as usize) };
        job.app.host.notify(&key, json!({ "n": done, "fail": failed }));
    }
    Ok(json!({ "ok": done, "fail": failed }))
}

/// One file. Gives why its contract still has nothing in it, if so.
fn take(job: &Job, f: &Next, options: &Value) -> Out<String> {
    let (by_name, by_folder) = (options["naming"] == "ai", options["folder"] == "ai");
    let mut contract = f.contract.unwrap_or(0);
    if f.contract.is_none() {
        let up = f.up.ok_or_else(|| user("error.file_read"))?;
        // Reading may take long, so nobody waits for it.
        let mut read = None;
        job.app.read(|x| {
            read = Some(files::read_up(x, up)?);
            Ok(Value::Null)
        })?;
        let (name, doc) = read.ok_or_else(|| user("error.file_read"))?;
        job.app.write(|x| {
            let folder = match options["folder"].as_i64() {
                // The folder may be gone by now.
                Some(id) if fields::folder(x, id).is_ok() => id,
                _ => contracts::basic_folder(x)?,
            };
            let named: String = files::stem(&name).chars().take(120).collect();
            contract = contracts::add(x, &named, folder, fields::type_in(x, &named)?, "busy")?;
            files::keep_up(x, contract, up, "", &doc)?;
            contracts::log(x, contract, "me", &x.t("srv1.log.imported", &[("name", name.clone())]))?;
            x.c.execute("UPDATE import_files SET contract = ?2, up = NULL WHERE id = ?1", (f.id, contract))?;
            Ok(Value::Null)
        })?;
    } else {
        job.app.write(|x| set_state(x, contract, "busy", "").map(|()| Value::Null))?;
    }
    let (mut readable, mut why) = (false, "");
    let mut before = String::new();
    job.app.read(|x| {
        before = contracts::get(x, contract)?.name;
        readable = files::list(x, contract)?.iter().any(|f| f["has_text"] == true);
        why = if readable { "" } else { read::no_words(&files::of(x, contract)?.iter().map(|f| f.doc.text()).collect::<String>()) };
        Ok(Value::Null)
    })?;
    let how = if readable { Some(fill_contract(job, contract, &How { name: by_name, folder: by_folder })?) } else { None };
    job.app.write(|x| {
        let c = contracts::get(x, contract)?;
        // Registered at once only when the model read it and found a name for it.
        let sure = options["check"] == false && how == Some("ai") && (!by_name || c.name != before);
        set_state(x, contract, if sure { "ok" } else { "wait" }, why)?;
        Ok(Value::Null)
    })?;
    Ok(why.into())
}

fn list(x: &Cx) -> Rpc {
    let mut out = vec![];
    for (id, at) in rows(x.c, "SELECT id, at FROM imports ORDER BY id DESC LIMIT ?1", [KEPT], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        let file = |r: &Row<'_>| {
            let name: String = r.get(1)?;
            Ok(json!({ "id": r.get::<_, i64>(0)?, "name": name, "state": r.get::<_, String>(2)?, "why": r.get::<_, String>(3)?, "contract": r.get::<_, Option<i64>>(4)? }))
        };
        let files = rows(x.c, "SELECT id, name, state, why, contract FROM import_files WHERE import = ?1 ORDER BY id", [id], file)?;
        let n = |state: &str| files.iter().filter(|f| f["state"] == state).count();
        let state = if working(x, id)? { "run" } else if n("run") > 0 { "lost" } else { "done" };
        out.push(json!({ "id": id, "at": at, "first": files.first().map_or("", |f| f["name"].as_str().unwrap_or_default()), "total": files.len(), "ok": n("ok"), "fail": n("fail"), "skip": n("skip"), "state": state, "files": files }));
    }
    Ok(json!({ "rows": out }))
}

/// Everything that failed or was left when the app closed; of one import, one file or one contract when it is given.
fn retry(x: &Cx, a: &Value) -> Rpc {
    let (id, file, contract) = (a["id"].as_i64(), a["file"].as_i64(), a["contract"].as_i64());
    let sql = "SELECT id, import FROM import_files WHERE state IN ('fail', 'run') AND (?1 IS NULL OR import = ?1) AND (?2 IS NULL OR id = ?2) AND (?3 IS NULL OR contract = ?3)";
    let mut imports = vec![];
    for (file, import) in rows(x.c, sql, (id, file, contract), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        x.c.execute("UPDATE import_files SET state = 'run', why = '' WHERE id = ?1", [file])?;
        if !imports.contains(&import) {
            imports.push(import);
        }
    }
    for import in &imports {
        go(x, *import)?;
    }
    Ok(json!({ "n": imports.len() }))
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        "imports.start" => start(x, a),
        "imports.list" => list(x),
        "imports.retry" => retry(x, a),
        _ => Err(user("error.failed")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::contracts::tests::{app, bad, put_in, wait};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const BODY: &str = "용역계약서\n주식회사 누리상사(이하 “갑”)와 모아디자인(이하 “을”)은 다음과 같이 계약한다.\n제1조 (목적)\n이 계약은 갑이 모아디자인에게 디자인 일을 맡기는 조건을 정한다.\n제2조 (대금)\n대금은 9,000,000원으로 한다.";

    fn says(a: &Arc<App>, f: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) {
        *crate::rpc::lock(&a.host.stand_in) = Some(Arc::new(f));
    }
    fn begin(a: &Arc<App>, files: &[(&str, Vec<u8>, bool)], more: Value) -> Value {
        let files: Vec<Value> = files.iter().map(|(n, b, skip)| json!({ "up": a.call("up.done", &json!({ "up": put_in(a, n, b) })).unwrap()["up"], "name": n, "skip": skip })).collect();
        let mut v = json!({ "files": files, "folder": null, "naming": "ai", "check": true });
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        a.call("imports.start", &v).unwrap()["id"].clone()
    }
    fn first(a: &Arc<App>) -> Value {
        a.call("imports.list", &json!({})).unwrap()["rows"][0].clone()
    }
    fn ended(a: &Arc<App>) -> Value {
        wait(|| first(a)["state"] != "run" && a.call("rev", &json!({})).unwrap()["jobs"].as_array().unwrap().is_empty());
        first(a)
    }
    fn contract(a: &Arc<App>, id: &Value) -> Value {
        a.call("contracts.get", &json!({ "id": id })).unwrap()
    }

    #[test]
    fn makes_a_contract_of_each_file() {
        let a = app("ko");
        says(&a, |_| Ok(json!({ "value": { "title": "디자인 용역계약", "values": [{ "key": "party", "value": "모아디자인", "quote": "모아디자인에게" }] } })));
        begin(&a, &[("업무위탁_모아.txt", BODY.into(), false), ("깨진.pdf", b"%PDF-1.7 nothing".to_vec(), false), ("스캔.png", b"\x89PNG\r\n\x1a\n0000IHDR\0\0\0\x01\0\0\0\x01".to_vec(), false), ("같은.txt", BODY.into(), true)], json!({}));
        let r = ended(&a);
        assert_eq!((&r["total"], &r["ok"], &r["fail"], &r["skip"], &r["state"], &r["first"]), (&json!(4), &json!(2), &json!(1), &json!(1), &json!("done"), &json!("업무위탁_모아.txt")));
        assert_eq!((&r["files"][1]["why"], &r["files"][1]["contract"], &r["files"][2]["why"]), (&json!("error.file_broken"), &Value::Null, &json!("error.no_text")));
        let c = contract(&a, &r["files"][0]["contract"]);
        assert_eq!((&c["name"], &c["state"], &c["type"], &c["files"][0]["title"], &c["vals"]["party"]["by"]), (&json!("디자인 용역계약"), &json!("wait"), &json!(2), &json!("업무위탁_모아"), &json!("ai")));
        let scan = contract(&a, &r["files"][2]["contract"]);
        assert_eq!((&scan["name"], &scan["state"], &scan["why"], &scan["has_text"], &scan["files"][0]["view"]), (&json!("스캔"), &json!("wait"), &json!("error.no_text"), &json!(false), &json!("image")));
        assert_eq!(std::fs::read_dir(a.env().data.join("up")).unwrap().count(), 2, "what failed or was left out stays");
    }

    #[test]
    fn registers_at_once_only_what_was_read_well() {
        let a = app("ko");
        says(&a, |_| Ok(json!({ "value": { "title": "좋은 이름", "values": [{ "key": "party", "value": "모아디자인", "quote": "모아디자인에게" }] } })));
        begin(&a, &[("a.txt", BODY.into(), false)], json!({ "check": false }));
        assert_eq!(contract(&a, &ended(&a)["files"][0]["contract"])["state"], "ok");
        // No name found, though one was asked for.
        says(&a, |_| Ok(json!({ "value": { "values": [{ "key": "party", "value": "모아디자인", "quote": "모아디자인에게" }] } })));
        begin(&a, &[("b.txt", BODY.into(), false)], json!({ "check": false }));
        assert_eq!(contract(&a, &ended(&a)["files"][0]["contract"])["state"], "wait");
        begin(&a, &[("c.txt", BODY.into(), false)], json!({ "check": false, "naming": "file" }));
        assert_eq!(contract(&a, &ended(&a)["files"][0]["contract"])["state"], "ok");
        // The model says nothing: rules fill in and a person looks.
        says(&a, |_| Err("down".into()));
        begin(&a, &[("d.txt", BODY.into(), false)], json!({ "check": false, "naming": "file" }));
        let r = ended(&a);
        let c = contract(&a, &r["files"][0]["contract"]);
        assert_eq!((&r["ok"], &c["state"], &c["vals"]["amount"]["by"]), (&json!(1), &json!("wait"), &json!("rule")));
        assert_eq!(bad(&a, "imports.start", json!({ "files": [] })), "error.file_empty");
        let many: Vec<Value> = (0..101).map(|_| json!({ "up": 1, "name": "x" })).collect();
        assert_eq!(bad(&a, "imports.start", json!({ "files": many })), "error.too_many");
    }

    #[test]
    fn stops_and_goes_on_without_doing_a_file_twice() {
        let a = app("ko");
        let n = Arc::new(AtomicUsize::new(0));
        let (seen, app2) = (n.clone(), Arc::downgrade(&a));
        says(&a, move |_| {
            if seen.fetch_add(1, Ordering::SeqCst) == 0 {
                let a = app2.upgrade().unwrap();
                let job = a.call("rev", &json!({})).unwrap()["jobs"][0]["id"].clone();
                a.call("jobs.stop", &json!({ "id": job })).unwrap();
            }
            Ok(json!({ "value": { "name": "읽은 이름", "values": [{ "key": "party", "value": "모아디자인", "quote": "모아디자인에게" }] } }))
        });
        begin(&a, &[("a.txt", BODY.into(), false), ("b.txt", BODY.into(), false)], json!({}));
        wait(|| first(&a)["fail"] == 2);
        let r = ended(&a);
        assert_eq!((&r["files"][0]["why"], &r["files"][1]["contract"]), (&json!("error.stopped"), &Value::Null));
        assert_eq!(contract(&a, &r["files"][0]["contract"])["state"], "fail");
        a.call("imports.retry", &json!({ "file": r["files"][0]["id"] })).unwrap();
        wait(|| first(&a)["ok"] == 1);
        ended(&a);
        a.call("imports.retry", &json!({})).unwrap();
        wait(|| first(&a)["ok"] == 2);
        let after = ended(&a);
        assert_eq!(after["files"][0]["contract"], r["files"][0]["contract"]);
        assert_eq!(a.call("contracts.list", &json!({ "state": "wait" })).unwrap()["total"], 2);
    }

    #[test]
    fn an_app_that_was_closed_leaves_the_rest_to_do() {
        let a = app("ko");
        says(&a, |_| Ok(json!({ "value": { "name": "이름", "values": [{ "key": "party", "value": "모아디자인", "quote": "모아디자인에게" }] } })));
        begin(&a, &[("a.txt", BODY.into(), false), ("b.txt", BODY.into(), false)], json!({}));
        ended(&a);
        a.write(|x| {
            x.c.execute("UPDATE import_files SET state = 'run'", [])?;
            x.c.execute("UPDATE contracts SET state = 'busy'", [])?;
            jobs::lose(x.c)?;
            crate::settings::first(x)?;
            Ok(Value::Null)
        })
        .unwrap();
        let r = first(&a);
        assert_eq!((&r["state"], &contract(&a, &r["files"][0]["contract"])["why"]), (&json!("lost"), &json!("error.lost")));
        a.call("imports.retry", &json!({ "id": r["id"] })).unwrap();
        wait(|| first(&a)["ok"] == 2);
        assert_eq!(a.call("contracts.list", &json!({ "state": "wait" })).unwrap()["total"], 2);
    }
}
