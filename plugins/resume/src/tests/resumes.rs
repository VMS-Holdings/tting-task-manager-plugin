use super::{call, job, jobs, make};
use crate::app::{App, METHODS};
use crate::store;
use base64::Engine as _;
use serde_json::{Value, json};

fn entry(open: &Value, kind: &str, id: i64) -> Value {
    let s = open["doc"]["sections"].as_array().unwrap().iter().find(|s| s["kind"] == kind).unwrap();
    s["entries"].as_array().unwrap().iter().find(|e| e["id"] == id).cloned().unwrap_or(Value::Null)
}

fn open(app: &App, id: i64) -> Value {
    call(app, "open", json!({ "id": id }))
}

/// As if the last change was long ago.
fn age(app: &App, id: i64, ms: i64) {
    let c = app.db().unwrap();
    c.execute("UPDATE resumes SET made = made - ?2, edited = edited - ?2 WHERE id = ?1", (id, ms)).unwrap();
    c.execute("UPDATE versions SET at = at - ?2 WHERE resume = ?1", (id, ms)).unwrap();
}

#[test]
fn makes_a_resume_and_lists_it() {
    let app = App::test("ko");
    assert_eq!(call(&app, "create", json!({ "name": "  " }))["problem"], json!({ "kind": "required", "fields": ["name"] }));
    assert_eq!(call(&app, "create", json!({ "name": "가".repeat(103) }))["problem"], json!({ "kind": "long", "field": "name", "over": 3, "max": 100 }));
    let id = call(&app, "create", json!({ "name": "김하늘 - 마케터", "level": 9, "target": { "on": true, "title": "마케터", "company": "들꽃" } }))["id"].clone();
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["list"][0]["id"], &s["list"][0]["title"], &s["list"][0]["lang"]), (&id, &json!("마케터"), &json!("ko")));
    let o = open(&app, id.as_i64().unwrap());
    assert_eq!((&o["doc"]["about"]["level"], &o["has_words"], &o["undo"]), (&json!(6), &json!(false), &json!(0)));
    call(&app, "view.set", json!({ "key": "layout", "value": "rows" }));
    assert_eq!(call(&app, "state", json!({}))["view"]["layout"], "rows");
    assert_eq!(app.call("open", &json!({ "id": 99 })).unwrap_err().1, "error.resume_gone");
    let en = call(&app, "create", json!({ "name": "CV", "lang": "en" }))["id"].as_i64().unwrap();
    assert_eq!((&open(&app, en)["doc"]["look"]["paper"], &open(&app, en)["doc"]["look"]["size"]), (&json!("letter"), &json!(9.0)));
}

#[test]
fn every_method_is_answered() {
    let app = App::test("ko");
    let id = make(&app, "a");
    for m in METHODS {
        if let Err(e) = app.call(m, &json!({ "id": id })) {
            assert!(!e.1.contains("method not found"), "{m}");
        }
    }
}

#[test]
fn saves_entries_sorts_and_checks_them() {
    let app = App::test("ko");
    let id = make(&app, "a");
    let save = |f: Value, did: Value| call(&app, "entry.save", json!({ "id": id, "section": "experience", "entry": null, "f": f, "did": did }));
    assert_eq!(save(json!({ "role": "x", "company": "  " }), json!([]))["problem"], json!({ "kind": "required", "fields": ["company"] }));
    assert_eq!(save(json!({ "company": "가".repeat(201) }), json!([]))["problem"], json!({ "kind": "long", "field": "company", "over": 1, "max": 200 }));
    assert_eq!(save(json!({ "company": "a" }), json!(["ok", "가".repeat(502)]))["problem"], json!({ "kind": "long", "field": "did", "n": 1, "over": 2, "max": 500 }));
    assert_eq!(save(json!({ "company": "a" }), json!(vec!["하나"; 21]))["problem"], json!({ "kind": "many", "max": 20 }));
    job(&app, id, "", "A", "2017.6 - 2018.6", &[]);
    job(&app, id, "", "B", "2021.6 - 현재", &[]);
    job(&app, id, "", "D", "", &[]);
    let c = job(&app, id, "", "C", "2019년 6월 ~ 2020년 6월", &["<b>굵게</b><script>x</script>", " "]);
    let o = open(&app, id);
    assert_eq!(jobs(&o), ["B", "C", "A", "D"]);
    let e = entry(&o, "experience", c);
    assert_eq!((&e["f"]["start"], &e["f"]["end"], &e["did"]), (&json!("2019-06"), &json!("2020-06"), &json!(["<b>굵게</b>x"])));
    assert_eq!(o["lint"].as_object().unwrap().len(), 4);
    assert_eq!(app.call("entry.move", &json!({ "id": id, "section": "experience", "entry": c, "to": 0 })).unwrap_err().1, "error.sorted");
    call(&app, "section.save", json!({ "id": id, "section": "experience", "by_date": false }));
    assert_eq!(jobs(&call(&app, "entry.move", json!({ "id": id, "section": "experience", "entry": c, "to": 0 }))["open"]), ["C", "B", "A", "D"]);
    assert_eq!(jobs(&call(&app, "entry.delete", json!({ "id": id, "section": "experience", "entry": c }))["open"]), ["B", "A", "D"]);
    assert_eq!(call(&app, "entry.hide", json!({ "id": id, "section": "experience", "entry": c, "hidden": true }))["problem"]["kind"], "gone");
    for _ in 0..47 {
        job(&app, id, "", "x", "", &[]);
    }
    assert_eq!(save(json!({ "company": "a" }), json!([]))["problem"], json!({ "kind": "many", "max": 50 }));
}

#[test]
fn an_old_form_does_not_write_over_a_newer_save() {
    let app = App::test("ko");
    let id = make(&app, "a");
    let e = job(&app, id, "사원", "A", "2020", &[]);
    let other = job(&app, id, "", "B", "2019", &[]);
    let rev = entry(&open(&app, id), "experience", e)["rev"].clone();
    let save = |rev: &Value, role: &str, force: bool| {
        call(&app, "entry.save", json!({ "id": id, "section": "experience", "entry": e, "rev": rev, "f": { "role": role, "company": "A", "start": "2020" }, "did": [], "force": force }))
    };
    call(&app, "entry.hide", json!({ "id": id, "section": "experience", "entry": other, "hidden": true }));
    assert_eq!(save(&rev, "대리", false)["ok"], true);
    let p = save(&rev, "과장", false)["problem"].clone();
    assert_eq!((&p["kind"], &p["part"], &p["now"]["f"]["role"]), (&json!("conflict"), &json!(format!("experience/{e}")), &json!("대리")));
    assert_eq!(save(&rev, "대리", false)["ok"], true);
    assert_eq!(entry(&save(&rev, "과장", true)["open"], "experience", e)["f"]["role"], "과장");
    call(&app, "entry.delete", json!({ "id": id, "section": "experience", "entry": e }));
    assert_eq!(save(&rev, "x", false)["problem"], json!({ "kind": "gone" }));
    let c = json!({ "id": id, "rev": 99, "contact": { "name": "김하늘" } });
    assert_eq!(call(&app, "contact.save", c)["problem"]["part"], "contact");
}

#[test]
fn goes_back_and_forth_and_numbers_only_grow() {
    let app = App::test("ko");
    let id = make(&app, "a");
    let e = job(&app, id, "", "A", "", &[]);
    let first = entry(&open(&app, id), "experience", e)["rev"].as_i64().unwrap();
    call(&app, "entry.save", json!({ "id": id, "section": "experience", "entry": e, "rev": first, "f": { "company": "B" }, "did": [] }));
    let back = call(&app, "undo", json!({ "id": id }));
    assert_eq!((jobs(&back["open"]), &back["part"], &back["open"]["redo"]), (vec!["A".into()], &json!(format!("experience/{e}")), &json!(1)));
    assert!(entry(&back["open"], "experience", e)["rev"].as_i64().unwrap() > first + 1);
    assert_eq!(jobs(&call(&app, "redo", json!({ "id": id }))["open"]), ["B"]);
    call(&app, "undo", json!({ "id": id }));
    job(&app, id, "", "C", "", &[]);
    assert_eq!(open(&app, id)["redo"], 0);
    call(&app, "undo", json!({ "id": id }));
    call(&app, "undo", json!({ "id": id }));
    assert!(jobs(&open(&app, id)).is_empty());
    assert_eq!(call(&app, "undo", json!({ "id": id }))["part"], Value::Null);
    for n in 0..55 {
        call(&app, "summary.save", json!({ "id": id, "force": true, "text": format!("글 {n}") }));
    }
    assert_eq!(open(&app, id)["undo"], 50);
}

#[test]
fn a_slide_is_one_step() {
    let app = App::test("ko");
    let id = make(&app, "a");
    let look = |v: Value, group: Option<&str>| call(&app, "look.save", json!({ "id": id, "look": v, "group": group }))["open"].clone();
    for size in [10.5, 11.0, 11.3] {
        look(json!({ "size": size }), Some("size"));
    }
    let o = look(json!({ "line": 9 }), None);
    assert_eq!((&o["doc"]["look"]["size"], &o["doc"]["look"]["line"], &o["undo"]), (&json!(11.5), &json!(1.85), &json!(2)));
    call(&app, "undo", json!({ "id": id }));
    assert_eq!(call(&app, "undo", json!({ "id": id }))["open"]["doc"]["look"]["size"], 10.0);
    look(json!({ "size": 12, "icons": false, "paper": "letter" }), None);
    let o = look(json!({ "template": "green" }), None);
    let l = &o["doc"]["look"];
    assert_eq!((&l["font"], &l["accent"], &l["size"], &l["icons"], &l["paper"]), (&json!("round"), &json!("#5cc880"), &json!(10.0), &json!(false), &json!("letter")));
    assert_eq!(call(&app, "state", json!({}))["recent"], json!(["green"]));
}

#[test]
fn keeps_versions_when_it_is_time() {
    let app = App::test("ko");
    let id = make(&app, "a");
    let write = |text: &str| call(&app, "summary.save", json!({ "id": id, "force": true, "text": text }));
    let whys = || call(&app, "versions", json!({ "id": id })).as_array().unwrap().iter().map(|v| v["why"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    write("하나");
    assert!(whys().is_empty());
    age(&app, id, 11 * 60 * 1000);
    write("둘");
    write("셋");
    assert_eq!(whys(), ["edit"]);
    let v = call(&app, "versions", json!({ "id": id }))[0]["id"].clone();
    let o = call(&app, "version.restore", json!({ "id": id, "version": v }));
    assert_eq!((&o["open"]["doc"]["summary"]["text"], whys()), (&json!("하나"), vec!["restore".into(), "edit".into()]));
    assert_eq!(call(&app, "undo", json!({ "id": id }))["open"]["doc"]["summary"]["text"], "셋");
    let c = app.db().unwrap();
    let doc = store::load(&c, id).unwrap().doc;
    store::keep(&c, id, &doc, "pdf").unwrap();
    assert_eq!(whys().len(), 2, "the same content is not kept twice");
    for n in 0..25 {
        let mut d = doc.clone();
        d.summary.text = format!("{n}");
        store::keep(&c, id, &d, "pdf").unwrap();
    }
    assert_eq!(whys().len(), 20);
}

#[test]
fn keeps_what_was_typed_until_it_is_saved() {
    let app = App::test("ko");
    let id = make(&app, "a");
    let e = job(&app, id, "", "A", "", &[]);
    let part = format!("experience/{e}");
    let body = json!({ "f": { "company": "쓰다 만 글" }, "caret": 3 });
    for p in [part.as_str(), "experience/new"] {
        call(&app, "draft.put", json!({ "id": id, "part": p, "base": 2, "body": body }));
    }
    let o = open(&app, id);
    assert_eq!((&o["drafts"][&part]["body"], &o["drafts"][&part]["base"], &o["undo"]), (&body, &json!(2), &json!(1)));
    assert_eq!(call(&app, "export.check", json!({ "id": id }))["drafts"].as_array().unwrap().len(), 2);
    call(&app, "entry.save", json!({ "id": id, "section": "experience", "entry": e, "force": true, "f": { "company": "B" }, "did": [] }));
    assert_eq!(open(&app, id)["drafts"].as_object().unwrap().len(), 1);
    job(&app, id, "", "C", "", &[]);
    assert_eq!(open(&app, id)["drafts"], json!({}));
    call(&app, "draft.put", json!({ "id": id, "part": "summary", "base": 0, "body": { "text": "x" } }));
    call(&app, "draft.drop", json!({ "id": id, "part": "summary" }));
    assert_eq!(open(&app, id)["drafts"], json!({}));
}

#[test]
fn copies_get_a_free_name() {
    let app = App::test("ko");
    let id = make(&app, "지원서");
    let jpg = base64::engine::general_purpose::STANDARD.encode([0xFF, 0xD8, 0xFF, 0]);
    assert_eq!(call(&app, "photo.put", json!({ "id": id, "jpg": jpg }))["open"]["doc"]["look"]["photo"], true);
    let copy = |id: &Value| call(&app, "duplicate", json!({ "id": id }))["id"].clone();
    let name = |id: &Value| open(&app, id.as_i64().unwrap())["doc"]["about"]["name"].clone();
    let one = copy(&json!(id));
    let two = copy(&one);
    let three = copy(&json!(id));
    assert_eq!((name(&one), name(&two), name(&three)), (json!("지원서 복사본"), json!("지원서 복사본 2"), json!("지원서 복사본 3")));
    assert_eq!(call(&app, "photo.get", json!({ "id": one }))["jpg"], json!(jpg));
    assert_eq!(call(&app, "state", json!({}))["list"][0]["id"], three);
    let long = make(&app, &"가".repeat(100));
    assert_eq!(name(&copy(&json!(long))), json!(format!("{} 복사본", "가".repeat(96))));
    let o = call(&app, "photo.delete", json!({ "id": id }))["open"].clone();
    assert_eq!((&o["has_photo"], &o["doc"]["look"]["photo"]), (&json!(false), &json!(false)));
    assert_eq!(app.call("photo.put", &json!({ "id": id, "jpg": "aGk=" })).unwrap_err().1, "error.photo");
}

#[test]
fn the_sample_comes_and_goes() {
    let app = App::test("ko");
    let own = make(&app, "내 것");
    let id = call(&app, "sample.load", json!({}))["id"].clone();
    assert_eq!(call(&app, "sample.load", json!({}))["id"], id);
    let o = open(&app, id.as_i64().unwrap());
    assert_eq!((&o["sample"], &o["has_words"]), (&json!(true), &json!(true)));
    assert_eq!(jobs(&o).len(), 3);
    assert!(!o["doc"].to_string().contains("sample."));
    let copy = call(&app, "duplicate", json!({ "id": id }))["id"].clone();
    assert_eq!(call(&app, "sample.clear", json!({}))["n"], 1);
    let ids: Vec<Value> = call(&app, "state", json!({}))["list"].as_array().unwrap().iter().map(|r| r["id"].clone()).collect();
    assert_eq!(ids, [copy, json!(own)]);
}

#[test]
fn two_hundred_resumes_at_most() {
    let app = App::test("ko");
    let mut c = app.db().unwrap();
    let tx = c.transaction().unwrap();
    for _ in 0..200 {
        store::add(&tx, crate::doc::Doc::new("a", 1, "ko"), false).unwrap();
    }
    tx.commit().unwrap();
    assert_eq!(call(&app, "create", json!({ "name": "b" }))["problem"], json!({ "kind": "many", "max": 200 }));
    call(&app, "delete", json!({ "id": 1 }));
    assert_eq!(call(&app, "create", json!({ "name": "b" }))["ok"], true);
}

#[test]
fn sections_have_titles_and_an_order() {
    let app = App::test("ko");
    let id = make(&app, "a");
    let save = |v: Value| {
        let mut args = json!({ "id": id, "section": "experience" });
        args.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
        call(&app, "section.save", args)["open"]["doc"]["sections"].as_array().unwrap().iter().find(|s| s["kind"] == "experience").unwrap().clone()
    };
    assert_eq!(save(json!({ "title": " 일한 곳 " }))["title"], "일한 곳");
    assert_eq!(save(json!({ "title": "경력" }))["title"], "");
    assert_eq!(save(json!({ "shown": false }))["shown"], false);
    let kinds = |o: Value| o["open"]["doc"]["sections"].as_array().unwrap().iter().map(|s| s["kind"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(kinds(call(&app, "order.save", json!({ "id": id, "order": ["skills", "education"] })))[..3], ["skills", "education", "summary"]);
    assert_eq!(kinds(call(&app, "order.save", json!({ "id": id, "reset": true }))), crate::doc::KINDS);
}

#[test]
fn reads_dates_for_the_form() {
    let app = App::test("ko");
    let read = |t: &str| call(&app, "date.read", json!({ "text": t, "lang": "ko" }));
    assert_eq!(read("Sept. 2018"), json!({ "value": "2018-09", "shown": "2018년 9월", "ok": true, "now": false }));
    assert_eq!(read("2019.10-현재"), json!({ "value": "2019.10-현재", "shown": "2019.10-현재", "ok": false, "now": false, "split": ["2019-10", "now"] }));
    assert_eq!(read("지금")["now"], true);
    assert_eq!(call(&app, "date.check", json!({ "start": "2020-05", "end": "2020-01" }))["late"], true);
}

#[test]
fn tells_what_is_unfinished_before_a_file_is_made() {
    let app = App::test("ko");
    let id = make(&app, "a");
    let e = job(&app, id, "", "A", "", &["매출 [__]% 개선", "<b>끝</b>"]);
    let hidden = job(&app, id, "", "B", "", &["[__]명"]);
    call(&app, "entry.hide", json!({ "id": id, "section": "experience", "entry": hidden, "hidden": true }));
    let v = call(&app, "export.check", json!({ "id": id }));
    assert_eq!(v["blanks"], json!([{ "part": format!("experience/{e}"), "field": "did", "n": 0, "text": "매출 [__]% 개선" }]));
    assert_eq!((&v["name_empty"], &v["over"]), (&json!(true), &json!(false)));
    let draft = json!({ "part": "experience/new", "body": { "f": { "company": "C" }, "did": [] } });
    assert_eq!(call(&app, "paper", json!({ "id": id, "draft": draft }))["n"], 1);
    assert_eq!(jobs(&open(&app, id)), ["A", "B"]);
    assert_eq!(call(&app, "templates", json!({ "id": id, "only": ["basic", "navy"] }))["papers"].as_object().unwrap().len(), 2);
    assert_eq!(call(&app, "templates", json!({ "id": make(&app, "빈 것") }))["sample"], true);
}
