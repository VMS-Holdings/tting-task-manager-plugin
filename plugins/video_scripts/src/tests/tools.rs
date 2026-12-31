use super::*;
use plugin_kit::mcp::Server;

fn card(app: &App, name: &str, args: &Value) -> Value {
    app.card(&format!("video_scripts_{name}"), args, "ko").unwrap()
}

fn values(card: &Value) -> Vec<&str> {
    card["rows"].as_array().unwrap().iter().map(|r| r["value"].as_str().unwrap()).collect()
}

fn approve(app: &App, name: &str, args: &Value, card: &Value) -> Result<Value, String> {
    app.tool(&format!("video_scripts_{name}"), args, Some(&card["stamp"]), false).map_err(|e| e.1)
}

#[test]
fn an_assistant_gets_from_an_idea_to_the_file() {
    let app = open("en");
    let idea = tool(&app, "edit_idea", json!({ "action": "add", "ideas": [{ "title": "Why eggs stick", "topic": "Three pans" }] }))["ids"][0].clone();
    assert_eq!(tool(&app, "ideas", json!({ "id": idea }))["idea"]["source"], "chat");
    let made = tool(&app, "edit_script", json!({ "action": "add", "idea": idea, "length": 60 }));
    let id = made["id"].clone();
    let planned = tool(&app, "edit_script", json!({ "action": "write_outline", "id": id, "rev": made["rev"], "text": "## Hook\n- it sticks\n\n## Why\n- heat" }));
    let text = "## Hook\nYour egg sticks.\n\n## Why\nThe pan is **cold**.\n[B-ROLL: pan]";
    let done = tool(&app, "edit_script", json!({ "action": "write_script", "id": id, "rev": planned["rev"], "text": text }));
    assert_eq!((&done["script"]["n"], &done["numbers_without_source"]), (&json!(1), &json!([])));
    let one = tool(&app, "edit_script", json!({ "action": "write_script", "id": id, "rev": done["rev"], "section": "Why", "text": "It was not hot." }));
    assert_eq!(one["script"]["n"], 2);
    assert_eq!(tool(&app, "scripts", json!({ "id": id, "part": "script" }))["text"], "## Hook\nYour egg sticks.\n\n## Why\nIt was not hot.");
    let plain = tool(&app, "export", json!({ "script": id, "side": "script", "format": "text", "headings": false }));
    assert!(!plain["text"].as_str().unwrap().contains("Hook"));
    let file = app.tool("video_scripts_export", &json!({ "script": id, "side": "script", "format": "docx" }), None, false).unwrap();
    assert!(app.env().data.join(file["files"][0].as_str().unwrap()).is_file(), "{file}");
    assert_eq!(tool(&app, "written", json!({}))["scripts"][0]["title"], "Why eggs stick");
}

#[test]
fn an_old_rev_changes_nothing() {
    let app = open("en");
    let id = script(&app, "Pans");
    let rev = tool(&app, "scripts", json!({ "id": id }))["script"]["rev"].clone();
    write(&app, id, "script", "The person typed this.");
    for args in [json!({ "action": "write_script", "text": "x" }), json!({ "action": "change", "set": { "title": "x" } }), json!({ "action": "start_over" })] {
        let mut args = args;
        (args["id"], args["rev"]) = (json!(id), rev.clone());
        let said = refused(&app, "edit_script", args);
        assert!(said.contains("Read it again with video_scripts_scripts"), "{said}");
    }
    let now = tool(&app, "scripts", json!({ "id": id, "part": "script" }));
    assert_eq!((&now["text"], &now["n"]), (&json!("The person typed this."), &json!(1)));
    let voice = tool(&app, "edit_voice", json!({ "action": "add", "name": "Me" }))["voice"].clone();
    let change = |rev: Value| json!({ "action": "change", "id": voice["id"], "rev": rev, "traits": { "humor": "dry" } });
    assert_eq!(tool(&app, "edit_voice", change(voice["rev"].clone()))["traits"]["humor"], "dry");
    refused(&app, "edit_voice", change(voice["rev"].clone()));
}

#[test]
fn a_card_says_what_goes_and_holds_only_for_that() {
    let app = open("ko");
    let id = script(&app, "팬");
    write(&app, id, "script", "한 줄.");
    let args = json!({ "action": "delete", "ids": [id] });
    assert!(refused(&app, "edit_script", args.clone()).contains("approval"));
    let shown = card(&app, "edit_script", &args);
    assert_eq!((shown["title"].as_str().unwrap(), values(&shown)), ("대본 지우기", vec!["1", "팬", "2"]));
    write(&app, id, "script", "한 줄 더.");
    assert!(approve(&app, "edit_script", &args, &shown).unwrap_err().contains("no longer"));
    let shown = card(&app, "edit_script", &args);
    approve(&app, "edit_script", &args, &shown).unwrap();
    assert_eq!(call(&app, "scripts.list", json!({}))["total"], 0);
}

#[test]
fn cards_count_what_else_changes() {
    let app = open("ko");
    let voice = tool(&app, "edit_voice", json!({ "action": "add", "name": "담담" }))["voice"]["id"].clone();
    let id = script(&app, "팬");
    let source = tool(&app, "edit_source", json!({ "action": "add_text", "script": id, "text": "사실" }))["source"]["id"].clone();
    let body = "- 여는 말: 까닭을 말한다.\n".repeat(8);
    let own = tool(&app, "edit_template", json!({ "action": "add", "name": "내 틀", "body": body }))["template"]["id"].clone();
    let channel = tool(&app, "channels", json!({}))["channels"][0]["id"].clone();
    let shown = |name: &str, args: Value| values(&card(&app, name, &args)).into_iter().map(String::from).collect::<Vec<_>>();
    assert_eq!(shown("edit_voice", json!({ "action": "delete", "id": voice })), ["담담", "1"]);
    assert_eq!(shown("edit_source", json!({ "action": "delete", "ids": [source] })), ["1", "사실", "1"]);
    let drop_source = json!({ "action": "delete", "ids": [source] });
    let before = card(&app, "edit_source", &drop_source);
    let other = script(&app, "냄비");
    tool(&app, "edit_source", json!({ "action": "attach", "script": other, "ids": [source] }));
    assert!(approve(&app, "edit_source", &drop_source, &before).is_err(), "another script uses it now");
    call(&app, "source.star", json!({ "id": source, "on": true }));
    assert_eq!(shown("edit_source", drop_source), ["1", "사실", "2"]);
    call(&app, "script.delete", json!({ "id": other }));
    call(&app, "idea.delete", json!({ "id": call(&app, "ideas.list", json!({}))["rows"][0]["id"] }));
    assert_eq!(shown("edit_template", json!({ "action": "delete", "id": own })), ["내 틀", "0"]);
    let args = json!({ "action": "delete", "id": channel });
    let all = card(&app, "edit_channel", &args);
    assert_eq!(values(&all), ["내 채널", "1", "1", "1", "1"]);
    tool(&app, "edit_idea", json!({ "action": "add", "ideas": [{ "title": "하나 더" }] }));
    assert!(approve(&app, "edit_channel", &args, &all).is_err(), "an idea more than the card said");
    approve(&app, "edit_channel", &args, &card(&app, "edit_channel", &args)).unwrap();
    assert_eq!(tool(&app, "channels", json!({}))["channels"], json!([]));
    tool(&app, "sample", json!({ "action": "load" }));
    let clear = json!({ "action": "clear" });
    assert_eq!(shown("sample", clear.clone()), ["1", "12", "2", "1", "2"]);
    approve(&app, "sample", &clear, &card(&app, "sample", &clear)).unwrap();
}

#[test]
fn asking_for_a_card_never_changes_anything() {
    let app = open("en");
    let args = json!({ "action": "add", "ideas": [{ "title": "x" }] });
    assert!(app.card("video_scripts_edit_idea", &args, "en").unwrap_err().1.contains("needs no approval"));
    assert_eq!(tool(&app, "ideas", json!({}))["total"], 0);
}

#[test]
fn long_texts_and_lists_come_in_parts() {
    let app = open("en");
    let id = script(&app, "Pans");
    let text: String = (0..20_000).map(|n| char::from(b'a' + (n % 26) as u8)).collect();
    write(&app, id, "script", &text);
    let (mut all, mut from) = (String::new(), json!(null));
    loop {
        let part = tool(&app, "scripts", json!({ "id": id, "part": "script", "from": from }));
        all += part["text"].as_str().unwrap();
        from = part["next"].clone();
        if from.is_null() {
            break;
        }
    }
    assert_eq!(all, text);
    for n in 0..2 {
        let ideas: Vec<Value> = (0..40).map(|k| json!({ "title": format!("Idea {n} {k}") })).collect();
        tool(&app, "edit_idea", json!({ "action": "add", "ideas": ideas }));
    }
    let first = tool(&app, "ideas", json!({}));
    let rest = tool(&app, "ideas", json!({ "skip": 50 }));
    assert_eq!((first["ideas"].as_array().unwrap().len(), &first["more"], rest["ideas"].as_array().unwrap().len(), &rest["more"]), (50, &json!(true), 31, &json!(false)));
}

#[test]
fn a_planned_post_becomes_one_idea() {
    let app = open("en");
    let args = json!({ "action": "add", "ideas": [{ "title": "Soup", "planned": "9" }] });
    let id = tool(&app, "edit_idea", args.clone())["ids"][0].clone();
    assert_eq!(tool(&app, "ideas", json!({ "id": id }))["idea"]["source"], "calendar");
    assert!(refused(&app, "edit_idea", args).contains("already"));
}

#[test]
fn outside_the_app_an_assistant_writes_itself() {
    let app = open("en");
    let id = script(&app, "Pans");
    let said = refused(&app, "edit_idea", json!({ "action": "make", "count": 5, "wish": "eggs" }));
    assert!(said.contains("send them with `add`"), "{said}");
    let said = refused(&app, "edit_script", json!({ "action": "write_all", "id": id }));
    assert!(said.contains("write_outline"), "{said}");
    let server = Server(app.clone());
    assert_eq!(server.call("video_scripts_edit_script", &json!({ "action": "delete", "ids": [id] }))["isError"], true);
    let file = server.call("video_scripts_export", &json!({ "script": id, "side": "outline", "format": "docx" }));
    assert!(file["content"][1]["text"].as_str().unwrap().contains("exports"), "{file}");
}

#[test]
fn asking_the_model_holds_up_no_other_change() {
    let app = open("en");
    let other = app.clone();
    app.host.stand_in(move |_, _| {
        other.write(|c| Ok(json!(plugin_kit::db::bump(c)?))).map_err(|e| e.1)?;
        Ok(json!({ "value": { "ideas": [{ "title": "Fresh", "topic": "", "angle": "", "emoji": "", "seconds": 60, "template": "free" }] } }))
    });
    assert_eq!(tool(&app, "edit_idea", json!({ "action": "make", "count": 1, "wish": "eggs" }))["ids"].as_array().unwrap().len(), 1);
}

#[test]
fn no_refusal_is_a_key_of_the_screen() {
    let app = open("en");
    let id = script(&app, "Pans");
    let rev = tool(&app, "scripts", json!({ "id": id }))["script"]["rev"].clone();
    let refusals = [
        refused(&app, "ideas", json!({ "id": 99 })),
        refused(&app, "edit_idea", json!({ "action": "delete", "ids": [99] })),
        refused(&app, "edit_idea", json!({ "action": "move", "ids": [99], "to": "gone" })),
        refused(&app, "edit_source", json!({ "action": "attach", "script": id, "ids": [99] })),
        refused(&app, "edit_source", json!({ "action": "add_address", "script": id, "url": "http://127.0.0.1/x" })),
        refused(&app, "edit_template", json!({ "action": "change", "id": "free", "rev": 0, "set": { "name": "x" } })),
        refused(&app, "edit_script", json!({ "action": "restore_version", "id": id, "rev": rev, "side": "script", "n": 4 })),
        refused(&app, "export", json!({ "script": id, "side": "script", "format": "pdf" })),
        refused(&app, "edit_channel", json!({ "action": "add", "name": "" })),
    ];
    for said in refusals {
        assert!(!said.contains("error.") && said.len() > 20, "{said}");
    }
}
