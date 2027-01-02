use super::*;
use std::time::Instant;

fn idea(app: &App, title: &str) -> i64 {
    call(app, "idea.add", json!({ "channel": null, "ideas": [{ "title": title }] }))["ids"][0].as_i64().unwrap()
}

fn status(app: &App, id: i64) -> Value {
    call(app, "idea.get", json!({ "id": id }))["status"].clone()
}

#[test]
fn an_empty_storage_answers_every_list() {
    let app = open("ko");
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["channel"], &state["channels"], &state["templates"].as_array().unwrap().len()), (&Value::Null, &json!([]), &19));
    let none = json!({ "channel": null });
    assert_eq!(call(&app, "ideas.list", none.clone()), json!({ "rows": [], "more": false, "total": 0, "sources": [] }));
    assert_eq!(call(&app, "scripts.list", none.clone())["rows"], json!([]));
    assert_eq!(call(&app, "sources.list", none.clone())["starred"], json!([]));
    assert_eq!(call(&app, "voices.list", none)["starters"].as_array().unwrap().len(), 3);
    assert_eq!(call(&app, "widget", json!({}))["writing"], Value::Null);
    idea(&app, "첫 아이디어");
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["channel"]["name"], &state["channel"]["language"], &state["channel"]["new"]), (&json!("내 채널"), &json!("ko"), &json!(1)));
}

#[test]
fn moves_ideas_and_brings_them_back() {
    let app = open("en");
    let (a, b) = (idea(&app, "A"), idea(&app, "B"));
    call(&app, "idea.move", json!({ "ids": [a], "to": "considering" }));
    let moved = call(&app, "idea.move", json!({ "ids": [a, b, 999], "to": "archived" }));
    assert_eq!(moved, json!({ "moved": [{ "id": a, "was": "considering" }, { "id": b, "was": "new" }], "skipped": [999] }));
    assert_eq!(call(&app, "ideas.list", json!({}))["total"], 0);
    call(&app, "idea.move", json!({ "ids": [a, b], "to": "restore" }));
    assert_eq!((status(&app, a), status(&app, b)), (json!("considering"), json!("new")));
}

#[test]
fn the_status_of_an_idea_follows_its_script() {
    let app = open("en");
    let id = idea(&app, "A");
    let made = call(&app, "script.add", json!({ "idea": id }))["id"].clone();
    assert_eq!(call(&app, "script.add", json!({ "idea": id }))["id"], made, "one script for one idea");
    assert_eq!(status(&app, id), "scripted");
    assert_eq!(fails(&app, "idea.move", json!({ "ids": [id], "to": "new" })), "error.scripted");
    call(&app, "script.delete", json!({ "id": made }));
    assert_eq!(status(&app, id), "considering");
    let kept = call(&app, "script.add", json!({ "idea": id }))["id"].clone();
    call(&app, "idea.delete", json!({ "id": id }));
    assert_eq!(call(&app, "script.get", json!({ "id": kept }))["idea"], Value::Null);
}

#[test]
fn another_field_is_saved_and_the_same_field_clashes() {
    let app = open("en");
    let id = idea(&app, "A");
    let save = |was: Value, set: Value| call(&app, "idea.save", json!({ "id": id, "rev": 1, "was": was, "set": set }));
    assert_eq!(save(json!({ "title": "A" }), json!({ "title": "A2" }))["row"]["title"], "A2");
    let other = save(json!({ "topic": "" }), json!({ "topic": "T" }));
    assert_eq!((&other["row"]["topic"], &other["row"]["title"], &other["clashes"]), (&json!("T"), &json!("A2"), &json!({})));
    let same = save(json!({ "title": "A" }), json!({ "title": "A3" }));
    assert_eq!((&same["row"]["title"], &same["clashes"]), (&json!("A2"), &json!({ "title": "A2" })));
    call(&app, "idea.delete", json!({ "id": id }));
    assert_eq!(fails(&app, "idea.save", json!({ "id": id, "rev": 1, "was": {}, "set": { "title": "x" } })), "error.gone");
}

#[test]
fn refuses_what_does_not_fit() {
    let app = open("en");
    let id = script(&app, "Pans");
    let save = |set: Value| fails(&app, "script.save", json!({ "id": id, "rev": 1, "was": {}, "set": set }));
    assert_eq!(save(json!({ "length": 14 })), "error.length");
    assert_eq!(save(json!({ "length": 7201 })), "error.length");
    assert_eq!(save(json!({ "title": " " })), "error.title");
    assert_eq!(save(json!({ "answers": "x".repeat(8_001) })), "error.too_long");
    assert!(save(json!({ "sample": true })).contains("no `sample`"));
    assert!(save(json!({ "language": "xx" })).contains("must be one of"));
    assert_eq!(fails(&app, "idea.add", json!({ "ideas": [{ "title": " " }] })), "error.title");
    assert_eq!(fails(&app, "template.add", json!({ "name": "x", "body": "y".repeat(99) })), "error.template_short");
    assert_eq!(fails(&app, "template.save", json!({ "id": "free", "rev": 0, "set": { "name": "x" } })), "error.template_fixed");
    assert_eq!(fails(&app, "source.add", json!({ "script": id, "kind": "web", "url": "javascript:x", "text": "t" })), "error.address");
    let row = call(&app, "script.get", json!({ "id": id }));
    let long = json!({ "script": id, "side": "script", "n": row["text"]["n"], "rev": 0, "text": "x".repeat(200_001) });
    assert_eq!(fails(&app, "text.save", long), "error.too_long");
}

#[test]
fn a_short_template_brings_its_own_length() {
    let app = open("en");
    let id = script(&app, "Pans");
    let to = |template: &str| call(&app, "script.save", json!({ "id": id, "rev": call(&app, "script.get", json!({ "id": id }))["rev"], "was": {}, "set": { "template": template } }));
    assert_eq!(to("s_teach")["length_moved"], json!({ "seconds": 45, "time": call(&app, "state", json!({}))["lengths"]["short"][2]["time"] }));
    assert_eq!(to("s_ad")["length_moved"], Value::Null);
    let row = call(&app, "script.get", json!({ "id": id }));
    let long = call(&app, "script.save", json!({ "id": id, "rev": row["rev"], "was": { "length": 45 }, "set": { "length": 3000 } }));
    assert_eq!((&long["length_moved"]["seconds"], &long["row"]["length"]), (&json!(45), &json!(45)));
    let back = to("teach");
    assert_eq!((&back["length_moved"]["seconds"], &back["row"]["length"]), (&json!(480), &json!(480)));
}

#[test]
fn what_used_a_voice_or_a_template_goes_on() {
    let app = open("en");
    let add = |name: &str| call(&app, "voice.add", json!({ "channel": null, "name": name, "traits": { "about": "x", "age": "" } }))["id"].clone();
    let (first, second) = (add("One"), add("Two"));
    let body = "- Opening: say why. ".repeat(6);
    let own = call(&app, "template.add", json!({ "name": "Mine", "body": body, "short": false }))["id"].clone();
    let id = call(&app, "script.add", json!({ "title": "Pans", "template": own }))["id"].clone();
    assert_eq!(call(&app, "script.get", json!({ "id": id }))["voice"], first);
    call(&app, "voice.save", json!({ "id": first, "rev": 1, "was": { "traits.age": "" }, "set": { "traits.age": "thirty", "traits.about": "" } }));
    assert_eq!(call(&app, "voices.list", json!({}))["rows"][0]["traits"], json!({ "age": "thirty" }));
    call(&app, "voice.delete", json!({ "id": first }));
    call(&app, "template.delete", json!({ "id": own }));
    let s = call(&app, "script.get", json!({ "id": id }));
    assert_eq!((&s["voice"], &s["template"]), (&second, &json!("free")));
    assert_eq!(call(&app, "voices.list", json!({}))["rows"][0]["is_default"], true);
    call(&app, "voice.delete", json!({ "id": second }));
    assert_eq!(call(&app, "script.get", json!({ "id": id }))["voice"], Value::Null);
}

#[test]
fn sources_of_one_script_have_a_limit_together() {
    let app = open("en");
    let id = script(&app, "Pans");
    let add = |text: String| json!({ "script": id, "kind": "text", "title": "", "text": text });
    let cut = call(&app, "source.add", add("a".repeat(100_001)))["source"].clone();
    assert_eq!((&cut["cut"], &cut["count"]), (&json!(true), &json!(100_000)));
    call(&app, "source.add", add("b".repeat(100_000)));
    call(&app, "source.add", add("c".repeat(100_000)));
    assert_eq!(fails(&app, "source.add", add("d".into())), "error.sources_full");
    let list = call(&app, "sources.list", json!({ "script": id }));
    assert_eq!((list["attached"].as_array().unwrap().len(), &list["total"]), (3, &json!(300_000)));
}

#[test]
fn reads_files_only_from_the_data_folder() {
    let app = open("en");
    let id = script(&app, "Pans");
    let data = app.env().data;
    std::fs::write(data.join("note.txt"), "Pans need time.").unwrap();
    let read = call(&app, "source.read", json!({ "script": id, "name": "note.txt", "path": data.join("note.txt") }));
    assert_eq!((&read["source"]["title"], &read["source"]["kind"], &read["needs"]), (&json!("note.txt"), &json!("file"), &Value::Null));
    assert!(!data.join("note.txt").exists(), "only the text is kept");
    let out = std::env::temp_dir().join(format!("{}.txt", plugin_kit::unique()));
    std::fs::write(&out, "secret").unwrap();
    assert_eq!(fails(&app, "source.read", json!({ "script": id, "name": "x.txt", "path": out })), "error.gone");
    assert_eq!(fails(&app, "source.read", json!({ "script": id, "name": "test.sqlite", "path": "test.sqlite" })), "error.gone");
    assert_eq!(call(&app, "source.read", json!({ "script": id, "name": "b.md", "data": "IyBIaQ==" }))["source"]["kind"], "file");
}

#[test]
fn deleting_a_channel_takes_all_of_it_and_opens_another() {
    let app = open("en");
    let first = call(&app, "channel.add", json!({ "name": "One" }))["id"].clone();
    let second = call(&app, "channel.add", json!({ "name": "Two" }))["id"].clone();
    let id = script(&app, "Pans");
    call(&app, "source.add", json!({ "script": id, "kind": "text", "text": "x" }));
    assert_eq!(call(&app, "channel.counts", json!({ "id": second })), json!({ "ideas": 1, "scripts": 1, "voices": 0, "sources": 1 }));
    call(&app, "channel.delete", json!({ "id": second }));
    assert_eq!(call(&app, "state", json!({}))["channel"]["id"], first);
    let c = app.db().unwrap();
    for table in ["scripts", "versions", "ideas", "sources", "script_sources"] {
        assert_eq!(plugin_kit::db::count(&c, &format!("SELECT count(*) FROM {table}"), []).unwrap(), 0, "{table}");
    }
}

#[test]
fn remembers_how_the_screen_was_left_without_a_change() {
    let app = open("en");
    let rev = call(&app, "rev", json!({}));
    call(&app, "prefs.save", json!({ "key": "export", "value": { "format": "pdf", "headings": false } }));
    assert_eq!(call(&app, "rev", json!({})), rev);
    assert_eq!(call(&app, "state", json!({}))["prefs"]["export"]["format"], "pdf");
    assert!(fails(&app, "prefs.save", json!({ "key": "talk_width", "value": 90 })).contains("does not fit"));
}

#[test]
fn the_sample_goes_without_what_is_the_persons_own() {
    for lang in LANGS {
        let app = open(lang);
        assert_eq!(call(&app, "sample.load", json!({}))["added"], true, "{lang}");
        assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
        let channel = call(&app, "state", json!({}))["channel"].clone();
        assert_eq!((&channel["new"], &channel["considering"], &channel["scripts"], &channel["sample"]), (&json!(6), &json!(3), &json!(2), &json!(true)));
        let by_times = call(&app, "ideas.list", json!({ "sort": "times", "limit": 2 }));
        assert_eq!((&by_times["rows"][0]["from"]["times"], &by_times["rows"][1]["from"]["strength"]), (&json!(6.2), &json!("strong")));
        let scripts = call(&app, "scripts.list", json!({}))["rows"].clone();
        assert_eq!((&scripts[0]["stage"], &scripts[0]["versions"], &scripts[1]["stage"]), (&json!("script"), &json!(4), &json!("outline")), "{lang}");
        let seconds = scripts[0]["measure"]["seconds"].as_i64().unwrap();
        assert!((60..=130).contains(&seconds), "{lang}: {seconds}");
        call(&app, "sample.clear", json!({}));
        assert_eq!(call(&app, "state", json!({}))["channel"], Value::Null);
    }
    let app = open("ko");
    call(&app, "sample.load", json!({}));
    let source = call(&app, "sources.list", json!({}))["starred"][0]["id"].clone();
    let mine = script(&app, "내 것");
    call(&app, "source.attach", json!({ "script": mine, "ids": [source] }));
    call(&app, "sample.clear", json!({}));
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["sample"], &state["channel"]["sample"], &state["channel"]["scripts"]), (&json!(false), &json!(false), &json!(1)));
    let s = call(&app, "script.get", json!({ "id": mine }));
    assert_eq!((&s["voice"], &s["sources"]), (&Value::Null, &json!(1)));
}

#[test]
fn ten_thousand_rows_come_within_a_second() {
    let app = open("en");
    let id = script(&app, "Pans");
    app.write(|c| {
        for n in 0..10_000 {
            let title = format!("Idea {n} pan");
            c.execute("INSERT INTO ideas (channel, title, topic, source, created, updated) VALUES (1, ?1, ?1, 'manual', ?2, ?2)", (&title, n))?;
            c.execute("INSERT INTO scripts (channel, title, language, length, created, updated) VALUES (1, ?1, 'en', 480, ?2, ?2)", (&title, n))?;
            c.execute("INSERT INTO versions (script, side, n, text, why, started, updated) VALUES (?1, 'script', 1, ?2, 'typed', 1, 1)", (id + n + 1, "Some words to read. ".repeat(50)))?;
            c.execute("INSERT INTO sources (channel, kind, title, text, star, created) VALUES (1, 'text', ?1, ?1, 1, 1)", [&title])?;
        }
        Ok(Value::Null)
    })
    .unwrap();
    let asked = [("ideas.list", json!({ "q": "pan 99", "sort": "title" })), ("ideas.list", json!({ "offset": 9_000 })), ("scripts.list", json!({ "q": "pan" })), ("state", json!({})), ("sources.list", json!({ "script": id })), ("widget", json!({}))];
    for (method, args) in asked {
        let from = Instant::now();
        call(&app, method, args);
        assert!(from.elapsed().as_millis() < 1_000, "{method}: {:?}", from.elapsed());
    }
    let from = Instant::now();
    assert_eq!(tool(&app, "written", json!({}))["more"], true);
    assert!(from.elapsed().as_millis() < 1_000, "written: {:?}", from.elapsed());
}

#[test]
fn makes_ideas_and_says_when_nothing_is_new() {
    let app = open("en");
    let model = Model::of(&app);
    assert_eq!(fails(&app, "ideas.make", json!({ "channel": null, "count": 5, "wish": "" })), "error.needs_about");
    let made = call(&app, "ideas.make", json!({ "channel": null, "count": 5, "wish": "", "about": "Cooking at home" }));
    assert_eq!((made["ids"].as_array().unwrap().len(), &made["asked"]), (5, &json!(5)));
    assert_eq!(call(&app, "state", json!({}))["channel"]["about"], "Cooking at home");
    let row = call(&app, "ideas.list", json!({}))["rows"][0].clone();
    assert_eq!((&row["title"], &row["template"], &row["length"], &row["source"]), (&json!("Fresh idea 1"), &json!("teach"), &json!(300), &json!("ai")));
    assert_eq!(fails(&app, "ideas.make", json!({ "count": 1, "wish": "more" })), "error.nothing_new", "titles that are there are dropped");
    model.fail("titles", true);
    assert_eq!(fails(&app, "idea.titles", json!({ "id": row["id"] })), "error.no_ai");
}
