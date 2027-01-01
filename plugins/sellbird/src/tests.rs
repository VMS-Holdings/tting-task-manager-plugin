use crate::LANGS;
use crate::app::{App, METHODS};
use crate::engine::Phase;
use crate::rpc::lock;
use crate::setup::read_people;
use crate::text::Texts;
use crate::tools;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Stands in for the app and for Sellbird behind it.
#[derive(Default)]
struct World {
    outbox: Vec<Value>,
    people: usize,
    company: Value,
    secrets: Vec<(String, String)>,
    /// uv commands, as one line each.
    commands: Vec<String>,
    /// Verb and input of every run of `engine.py`.
    verbs: Vec<(String, Value)>,
    /// `POST /path`, who asked and the body.
    asked: Vec<(String, String, Value)>,
    trouble: Option<(&'static str, &'static str)>,
}

type Shared = Arc<Mutex<World>>;

impl World {
    fn answer(&mut self, call: &Value) -> Value {
        let (method, path) = (call["method"].as_str().unwrap(), call["path"].as_str().unwrap());
        self.asked.push((format!("{method} {path}"), call["as"].as_str().unwrap().into(), call["body"].clone()));
        let parts: Vec<&str> = path.split('/').collect();
        let body = match path {
            "/api/outbox" => json!({ "pending": self.outbox, "pending_total": self.outbox.len(), "approved": [], "sent": [], "failed": [], "footer": "Say no any time." }),
            "/api/company" if method == "GET" => self.company.clone(),
            "/api/company" => {
                let (section, fields) = (call["body"]["section"].as_str().unwrap(), &call["body"]["fields"]);
                fields.as_object().unwrap().iter().for_each(|(k, v)| self.company[section][k] = v.clone());
                json!({ "success": true })
            }
            "/api/signals" => json!({ "groups": [{ "key": "profile", "signals": [
                { "code": "a", "label": "Site size", "description": "", "status": "confirmed", "cost_note": "Free" },
                { "code": "b", "label": "Reviews", "description": "", "status": "proposed", "cost_note": "1 cent each" },
                { "code": "c", "label": "Jobs", "description": "", "status": "rejected", "cost_note": "Free" },
                { "code": "d", "label": "Address", "description": "", "status": "proposed", "cost_note": "free, or ~1 lookup credit" }] }] }),
            "/api/prospects" => (0..self.people).map(|n| json!({ "first_name": "P", "last_name": n.to_string(), "email": format!("p{n}@example.com") })).collect(),
            "/api/sellbird/status" => json!({ "running": false }),
            "/api/today" => json!({ "items": [], "stats": { "needs_human": 0 } }),
            "/api/conversations" => json!([{ "id": "c1", "first_name": "Haru", "last_name": "", "prospect_email": "haru@example.com", "status": "needs_human", "emails": [{ "subject": "Hi", "body": "Hello" }], "thread": [{ "sender": "prospect", "content": "How much?" }], "draft": null }]),
            "/api/discover/estimate" => json!({ "queries": ["dentist in Busan"], "free": true }),
            _ if parts.get(2) == Some(&"outbox") => match self.outbox.iter().position(|x| x["id"] == parts[3]) {
                None => return json!({ "status": 409, "body": { "message": "gone" } }),
                Some(at) if parts[4] == "edit" => {
                    self.outbox[at]["body"] = call["body"]["body"].clone();
                    json!({ "success": true })
                }
                Some(at) => {
                    self.outbox.remove(at);
                    json!({ "success": true })
                }
            },
            _ => json!({ "success": true }),
        };
        json!({ "status": 200, "body": body })
    }

    fn host(&mut self, method: &str, p: &Value, link: &Path) -> Result<Value, String> {
        match method {
            "host.secret" => Ok(json!({ "value": self.secrets.iter().rfind(|s| s.0 == p["key"].as_str().unwrap()).map(|s| s.1.clone()) })),
            "host.set_secret" => {
                self.secrets.push((p["key"].as_str().unwrap().into(), p["value"].as_str().unwrap().into()));
                Ok(json!({}))
            }
            "host.run" => {
                let args: Vec<&str> = p["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
                if args[0] != "run" {
                    self.commands.push(args.join(" "));
                    return Ok(json!({ "code": 0, "stdout": "", "stderr": "" }));
                }
                let input: Value = serde_json::from_str(p["stdin"].as_str().unwrap()).unwrap();
                let verb = args.last().unwrap().to_string();
                self.verbs.push((verb.clone(), input.clone()));
                let trouble = self.trouble.filter(|t| t.0 == verb).map(|t| json!({ "trouble": t.1, "detail": "why" }));
                let out = trouble.unwrap_or_else(|| match verb.as_str() {
                    "probe" => json!({ "claude": true, "codex": false }),
                    "start" => {
                        std::fs::write(link.join("run.json"), r#"{"state":"on","port":4000}"#).unwrap();
                        json!({ "port": 4000 })
                    }
                    "ask" => json!({ "answers": input["calls"].as_array().unwrap().iter().map(|c| self.answer(c)).collect::<Vec<_>>() }),
                    "config" => {
                        if let Some(name) = input["set"].get("persona.company") {
                            self.company["persona"]["company"] = name.clone();
                        }
                        json!({})
                    }
                    "people" => json!({ "added": 1 }),
                    _ => json!({}),
                });
                Ok(json!({ "code": 0, "stdout": out.to_string(), "stderr": "" }))
            }
            _ => Ok(json!({})),
        }
    }
}

fn draft(id: &str, body: &str) -> Value {
    json!({ "id": id, "to_email": "haru@example.com", "subject": "A question", "body": body, "status": "pending_review", "kind": "sequence", "error": null,
        "context": { "contact": "Haru", "company": "Example Dental", "signals": { "Site size": "12" } } })
}

fn away() -> (Arc<App>, Shared) {
    let app = App::test();
    let world: Shared = Shared::default();
    lock(&world).company = json!({
        "product": { "name": "Example", "objection_responses": { "Too expensive": "Our clients save 40%" } }, "persona": { "company": "Your Company", "name": "Alex", "tone": "friendly", "role": "Founder" },
        "icp": { "industries": ["dentist"], "geography": ["Austin"] }, "offer": {}, "compliance": { "opt_out_line": "Say no any time.", "postal_address": "" },
    });
    let link = app.place("link");
    std::fs::create_dir_all(&link).unwrap();
    let w = world.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |method, p| lock(&w).host(method, p, &link)));
    (app, world)
}

fn wait(app: &App, phase: Phase) {
    let since = Instant::now();
    while app.phase() != phase {
        assert!(since.elapsed() < Duration::from_secs(10), "still {:?}, wanted {phase:?}", app.phase());
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn on() -> (Arc<App>, Shared) {
    let (app, world) = away();
    app.call("turn_on", &json!({ "timezone": "Asia/Seoul" })).unwrap();
    wait(&app, Phase::On);
    (app, world)
}

fn filled() -> Value {
    json!({ "company": "Spring Works", "product": "Booking", "description": "Books visits", "industries": ["dentist", " "], "places": ["Busan, South Korea"] })
}

fn fault(r: Result<Value, crate::rpc::Fault>) -> String {
    r.unwrap_err().1
}

#[test]
fn every_method_has_a_tool_or_a_reason() {
    let (tools, left_out) = (tools::list(), tools::left_out());
    let covered: Vec<&str> = tools.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(&m) != left_out[m].is_string(), "{m}");
    }
    assert!(covered.iter().chain(&tools::asked()).all(|m| METHODS.contains(m)));
    assert!(left_out.as_object().unwrap().keys().all(|m| METHODS.contains(&m.as_str())));
}

/// What sends an email, now or from then on, and what leaves the computer or cannot be undone.
#[test]
fn a_person_is_asked_for_all_that_sends() {
    let asked = tools::asked();
    for m in ["emails.approve", "sending.resume", "work.start", "turn_on", "replies.mark", "people.add", "find.run", "mailbox.save", "checker.save", "emails.reject", "signals.save", "company.save", "company.train", "open"] {
        assert!(asked.contains(&m), "{m}");
    }
    assert!(!asked.contains(&"sending.pause"));
}

#[test]
fn installs_once_and_starts_with_the_time_zone() {
    let (app, world) = on();
    {
        let w = lock(&world);
        assert_eq!(w.commands.len(), 3);
        assert!(w.commands[1].contains("--require-hashes --only-binary :all:"));
        assert!(w.commands[2].contains("/archive/b9787e43dd06f75fb000b42aab8cd611fd93abb4.tar.gz"));
        let start = &w.verbs.iter().find(|v| v.0 == "start").unwrap().1;
        assert_eq!((start["first"]["channels.email.provider"].as_str(), start["first"]["usage.quiet_hours.timezone"].as_str()), (Some("smtp"), Some("Asia/Seoul")));
        assert_eq!(start["first"]["compliance.opt_out_line"], "Not interested? Just let me know and I won't email you again.");
    }
    app.call("turn_off", &json!({})).unwrap();
    let since = Instant::now();
    while !app.place("link").join("stop").exists() {
        assert!(since.elapsed() < Duration::from_secs(5));
    }
    std::fs::write(app.place("link").join("run.json"), r#"{"state":"off"}"#).unwrap();
    wait(&app, Phase::Off);
    app.call("turn_on", &json!({})).unwrap();
    wait(&app, Phase::On);
    assert_eq!(lock(&world).commands.len(), 3);
}

#[test]
fn says_why_it_did_not_start_and_when_it_ended() {
    let (app, world) = away();
    lock(&world).trouble = Some(("start", "start"));
    app.call("turn_on", &json!({})).unwrap();
    wait(&app, Phase::Off);
    let since = Instant::now();
    while app.call("state", &json!({})).unwrap()["error"].is_null() && since.elapsed() < Duration::from_secs(5) {}
    assert_eq!(app.call("state", &json!({})).unwrap()["error"], "error.start|why");
    lock(&world).trouble = None;
    app.call("turn_on", &json!({})).unwrap();
    wait(&app, Phase::On);
    while app.changing.load(std::sync::atomic::Ordering::SeqCst) > 0 {
        std::hint::spin_loop();
    }
    std::fs::write(app.place("link").join("run.json"), r#"{"state":"failed","detail":"boom"}"#).unwrap();
    let state = app.call("state", &json!({})).unwrap();
    assert_eq!((state["phase"].as_str(), state["error"].as_str()), (Some("off"), Some("error.crashed|boom")));
}

#[test]
fn approves_only_what_was_read() {
    let (app, world) = on();
    lock(&world).outbox = vec![draft("a1", "Hello"), draft("b2", "Other")];
    let read = app.call("emails.list", &json!({})).unwrap()["waiting"][0].clone();
    lock(&world).outbox[0]["body"] = json!("Hello, and buy now");
    assert_eq!(fault(app.call("emails.approve", &read)), "error.changed");
    assert_eq!(lock(&world).outbox.len(), 2);
    let read = app.call("emails.list", &json!({})).unwrap()["waiting"][0].clone();
    app.call("emails.approve", &read).unwrap();
    assert_eq!(lock(&world).outbox[0]["id"], "b2");
    assert_eq!(fault(app.call("emails.approve", &read)), "error.no_email");
    lock(&world).outbox[0]["body"] = json!("Hi {{firstName}}");
    let read = app.call("emails.list", &json!({})).unwrap()["waiting"][0].clone();
    assert_eq!(fault(app.call("emails.approve", &read)), "error.unfilled");
    assert_eq!(fault(app.call("replies.mark", &json!({ "id": "../outbox/b2/approve?", "status": "open" }))), "error.no_email");
}

#[test]
fn an_assistant_changes_nothing_without_the_card() {
    let (app, world) = on();
    lock(&world).outbox = vec![draft("a1", "Hello")];
    let args = json!({ "action": "approve", "id": "a1" });
    assert!(fault(tools::call(&app, "edit_sellbird_email", &args, None)).contains("needs the user's approval"));
    let card = tools::card(&app, "edit_sellbird_email", &args, "ko").unwrap();
    assert_eq!(card["title"], "이 메일 보내기");
    assert!(card["rows"].as_array().unwrap().iter().any(|r| r["value"] == "Hello"));
    lock(&world).outbox[0]["body"] = json!("Changed");
    assert!(fault(tools::call(&app, "edit_sellbird_email", &args, Some(&card["stamp"]))).contains("changed after the user approved"));
    assert_eq!(lock(&world).outbox.len(), 1);
    let card = tools::card(&app, "edit_sellbird_email", &args, "en").unwrap();
    tools::call(&app, "edit_sellbird_email", &args, Some(&card["stamp"])).unwrap();
    assert!(lock(&world).outbox.is_empty());
}

#[test]
fn every_action_but_pausing_asks_and_reading_uses_the_assistants_key() {
    let (app, world) = on();
    for tool in tools::list().iter().filter(|t| t["annotations"]["readOnlyHint"] == false) {
        let acts = tool["inputSchema"]["properties"]["action"]["enum"].as_array().unwrap().clone();
        let free: Vec<&Value> = acts.iter().filter(|a| !tool["ask"].as_array().unwrap().contains(a)).collect();
        assert_eq!(free, if tool["name"] == "edit_sellbird_work" { vec!["pause_sending"] } else { vec![] });
    }
    lock(&world).asked.clear();
    for (name, args) in [("sellbird_status", json!({})), ("sellbird_emails", json!({})), ("sellbird_replies", json!({})), ("sellbird_found", json!({})), ("sellbird_find", json!({ "cities": ["Busan"] })), ("sellbird_company", json!({})), ("sellbird_signals", json!({})), ("sellbird_settings", json!({}))] {
        tools::call(&app, name, &args, None).unwrap();
    }
    tools::call(&app, "edit_sellbird_work", &json!({ "action": "pause_sending" }), None).unwrap();
    assert!(lock(&world).asked.iter().all(|a| a.1 == "agent"));
}

#[test]
fn a_card_shows_all_of_a_long_email_or_none_of_it() {
    let (app, world) = on();
    let body = "가".repeat(4000);
    lock(&world).outbox = vec![draft("a1", &body), draft("b2", &"x".repeat(30_000))];
    let card = tools::card(&app, "edit_sellbird_email", &json!({ "action": "approve", "id": "a1" }), "en").unwrap();
    let shown: String = card["rows"].as_array().unwrap().iter().filter(|r| r["label"] == "Text").map(|r| r["value"].as_str().unwrap()).collect();
    assert_eq!(shown, body);
    assert!(fault(tools::card(&app, "edit_sellbird_email", &json!({ "action": "approve", "id": "b2" }), "en")).contains("too long"));
}

#[test]
fn the_first_company_drops_the_made_up_answers() {
    let (app, world) = on();
    let form = app.call("company.get", &json!({})).unwrap();
    assert_eq!((form["known"].as_bool(), form["form"]["product"].as_str(), form["form"]["tone"].as_str()), (Some(false), Some(""), Some("friendly")));
    assert_eq!(fault(app.call("company.save", &json!({ "company": "Spring Works" }))), "error.company_needs");
    let saved = app.call("company.save", &filled()).unwrap();
    assert_eq!((saved["known"].as_bool(), &saved["form"]["industries"]), (Some(true), &json!(["dentist"])));
    assert_eq!(lock(&world).company["product"]["objection_responses"], json!({}));
    lock(&world).company["product"]["objection_responses"] = json!({ "Why you?": "We are near." });
    app.call("company.save", &json!({ "offer": "A free check" })).unwrap();
    let w = lock(&world);
    assert_eq!((&w.company["offer"]["entry"], &w.company["product"]["name"]), (&json!("A free check"), &json!("Booking")));
    assert_eq!(w.company["product"]["objection_responses"], json!({ "Why you?": "We are near." }));
}

#[test]
fn reading_the_website_keeps_who_signs() {
    let (app, world) = on();
    app.call("company.train", &json!({ "url": "example.com" })).unwrap();
    let since = Instant::now();
    while app.call("state", &json!({})).unwrap()["job"]["running"] == true && since.elapsed() < Duration::from_secs(5) {}
    let w = lock(&world);
    let set = &w.verbs.iter().rfind(|v| v.0 == "config").unwrap().1["set"];
    assert_eq!((&set["persona.name"], &set["persona.tone"], &set["persona.linkedin"]), (&json!("Alex"), &json!("friendly"), &json!("")));
}

#[test]
fn a_mailbox_is_tested_first_and_its_password_stays_secret() {
    let (app, world) = on();
    let mut given = json!({ "kind": "gmail", "name": "Alex", "address": "alex@example.com", "password": "abcd efgh" });
    lock(&world).trouble = Some(("mail", "mail_login"));
    assert_eq!(fault(app.call("mailbox.save", &given)), "error.mail_login|why");
    assert!(lock(&world).secrets.is_empty() && app.setting("mail").is_null());
    lock(&world).trouble = None;
    let saved = app.call("mailbox.save", &given).unwrap();
    assert!(saved["has_password"] == true && !saved.to_string().contains("efgh"));
    assert_eq!(lock(&world).secrets, vec![("mail.password".to_string(), "abcdefgh".to_string())]);
    assert!(!app.setting("mail").to_string().contains("efgh"));
    assert_eq!(app.keys()["SMTP_PASSWORD"], "abcdefgh");
    assert_eq!(app.keys()["IMAP_PORT"], "993");
    // The kept password is for this address on these servers only.
    given["password"] = json!("");
    let mut other = given.clone();
    other["kind"] = json!("other");
    for (k, v) in [("smtp_host", json!("smtp.example.net")), ("smtp_port", json!(587)), ("imap_host", json!("imap.example.net")), ("imap_port", json!(993))] {
        other[k] = v;
    }
    let ask = |v: &Value| loop {
        match app.call("mailbox.save", v) {
            Err(e) if e.1 == "error.off" => std::thread::sleep(Duration::from_millis(5)),
            r => break r,
        }
    };
    std::fs::write(app.place("link").join("run.json"), r#"{"state":"off"}"#).unwrap();
    assert_eq!(fault(ask(&other)), "error.mail_password");
    ask(&given).unwrap();
}

#[test]
fn work_needs_a_company_and_a_mailbox() {
    let (app, _world) = on();
    assert_eq!(fault(app.call("work.start", &json!({}))), "error.need_company");
    app.call("company.save", &filled()).unwrap();
    assert_eq!(fault(app.call("work.start", &json!({}))), "error.need_mail");
    app.put("mail", json!({ "address": "alex@example.com" })).unwrap();
    app.call("work.start", &json!({})).unwrap();
    assert_eq!(app.setting("working"), true);
}

#[test]
fn reads_pasted_people() {
    let (people, left) = read_people("alex@example.com, Alex Kim, Example Dental, Owner\nHaru\tharu@Example.com\tSample\n\nno address here\n\"alex@example.com\",again\nbad@@example.com");
    assert_eq!(left, 2);
    assert_eq!(people, vec![json!({ "email": "alex@example.com", "name": "Alex Kim", "company": "Example Dental", "title": "Owner" }), json!({ "email": "haru@example.com", "name": "Haru", "company": "Sample", "title": "" })]);
}

#[test]
fn a_list_of_people_needs_the_confirmation() {
    let (app, world) = on();
    assert_eq!(fault(app.call("people.add", &json!({ "text": "alex@example.com" }))), "error.agree");
    assert!(!lock(&world).verbs.iter().any(|v| v.0 == "people"));
    app.call("people.add", &json!({ "text": "alex@example.com\nx", "agreed": true })).unwrap();
    let since = Instant::now();
    while app.call("state", &json!({})).unwrap()["job"]["running"] == true && since.elapsed() < Duration::from_secs(5) {}
    assert_eq!(app.call("state", &json!({})).unwrap()["job"]["result"], json!({ "added": 1, "unread": 1 }));
}

/// Shows the card and says yes to it.
fn allowed(app: &Arc<App>, tool: &str, args: &Value) -> Value {
    let card = tools::card(app, tool, args, "ko").unwrap();
    tools::call(app, tool, args, Some(&card["stamp"])).unwrap();
    card
}

fn said(card: &Value) -> String {
    card["rows"].as_array().unwrap().iter().map(|r| format!("{}={}", r["label"].as_str().unwrap(), r["value"].as_str().unwrap())).collect::<Vec<_>>().join("|")
}

#[test]
fn null_means_that_an_argument_is_not_used() {
    let (app, world) = on();
    lock(&world).outbox = vec![draft("a1", "Hello")];
    allowed(&app, "edit_sellbird_email", &json!({ "action": "rewrite", "id": "a1", "subject": null, "body": "New", "url": null, "fields": null }));
    let w = lock(&world);
    let sent = &w.asked.iter().find(|a| a.0.ends_with("/edit")).unwrap().2;
    assert_eq!((&sent["subject"], &sent["body"]), (&json!("A question"), &json!("New")));
    drop(w);
    allowed(&app, "edit_sellbird_company", &json!({ "action": "update", "fields": { "company": "Spring Works", "product": "Booking", "description": "Books visits", "industries": ["dentist"], "places": ["Busan"], "tone": null } }));
    assert_eq!(app.call("company.get", &json!({})).unwrap()["form"]["tone"], "friendly");
    assert!(tools::call(&app, "sellbird_emails", &json!({ "show": null, "query": null }), None).is_ok());
    assert!(tools::call(&app, "sellbird_status", &Value::Null, None).is_ok());
}

#[test]
fn a_reading_tool_refuses_what_it_does_not_know_and_says_when_a_list_is_cut() {
    let (app, world) = on();
    for (name, args) in [("sellbird_replies", json!({ "show": "closed" })), ("sellbird_emails", json!({ "show": "approved" })), ("sellbird_emails", json!({ "query": "x" })), ("sellbird_found", json!({ "query": 3 })), ("sellbird_find", json!({}))] {
        assert!(tools::call(&app, name, &args, None).is_err(), "{name} {args}");
    }
    let people = |n: usize, query: &str| {
        lock(&world).people = n;
        tools::call(&app, "sellbird_found", &json!({ "show": "people", "query": query }), None).unwrap()["result"].clone()
    };
    assert!(people(3, "")["cut"].is_null());
    let cut = people(200, "p7@");
    assert_eq!((&cut["total"], cut["cut"].is_string()), (&json!(1), true));
}

#[test]
fn an_edit_does_not_write_over_a_text_nobody_read() {
    let (app, world) = on();
    lock(&world).outbox = vec![draft("a1", "Hello")];
    let was = json!({ "subject": "A question", "body": "Hello" });
    let args = json!({ "action": "rewrite", "id": "a1", "body": "From the assistant" });
    let card = tools::card(&app, "edit_sellbird_email", &args, "en").unwrap();
    app.call("emails.edit", &json!({ "id": "a1", "subject": "A question", "body": "From the person", "was": was })).unwrap();
    assert!(fault(tools::call(&app, "edit_sellbird_email", &args, Some(&card["stamp"]))).contains("changed after"));
    assert_eq!(fault(app.call("emails.edit", &json!({ "id": "a1", "subject": "A question", "body": "Again", "was": was }))), "error.changed_edit");
    assert_eq!(lock(&world).outbox[0]["body"], "From the person");
}

#[test]
fn signals_change_only_where_the_tool_says_so() {
    let (app, world) = on();
    let card = allowed(&app, "edit_sellbird_signals", &json!({ "action": "change", "allow": ["a", "b", "d"], "stop": ["c"] }));
    assert_eq!(said(&card), "허용=Reviews (1 cent each)\nAddress (free, or ~1 lookup credit)");
    let w = lock(&world);
    let sent: Vec<&Value> = w.asked.iter().filter(|a| a.0 == "POST /api/signals/status").map(|a| &a.2).collect();
    assert_eq!(sent, [&json!({ "status": "confirmed", "codes": ["b", "d"] })]);
    drop(w);
    for args in [json!({ "allow": ["zz"] }), json!({ "allow": ["b"], "stop": ["b"] }), json!({}), json!({ "allow": ["a"] })] {
        let mut args = args;
        args["action"] = json!("change");
        assert!(tools::card(&app, "edit_sellbird_signals", &args, "en").is_err(), "{args}");
    }
}

#[test]
fn people_from_a_tool_keep_their_fields_and_the_card_has_the_confirmation() {
    let (app, world) = on();
    let args = json!({ "action": "add", "people": [{ "email": "Haru@example.com", "company": "Sample, Inc." }, { "email": "haru@example.com" }] });
    assert!(fault(tools::call(&app, "edit_sellbird_people", &args, None)).contains("approval"));
    let card = allowed(&app, "edit_sellbird_people", &args);
    assert_eq!(said(&card), "사람=haru@example.com · Sample, Inc.|확인하는 내용=이 사람들에게 적용되는 규정에 따라 제안 메일을 보내도 되는 명단이에요.");
    let job = || tools::call(&app, "sellbird_status", &json!({}), None).unwrap()["result"]["job"].clone();
    let since = Instant::now();
    while job()["running"] == true && since.elapsed() < Duration::from_secs(5) {}
    assert_eq!(lock(&world).verbs.iter().find(|v| v.0 == "people").unwrap().1["people"], json!([{ "email": "haru@example.com", "name": "", "company": "Sample, Inc.", "title": "" }]));
    app.call("job.seen", &json!({})).unwrap();
    assert!(app.call("state", &json!({})).unwrap()["job"].is_null());
    assert_eq!(job()["result"]["added"], 1);
    assert!(fault(tools::card(&app, "edit_sellbird_people", &json!({ "action": "add", "people": [{ "email": "nobody" }] }), "en")).contains("nobody"));
}

#[test]
fn the_settings_tool_changes_the_name_and_shows_no_secret() {
    let (app, world) = on();
    let args = json!({ "action": "sender_name", "name": "Alex\r\nKim\u{2028}" });
    assert!(fault(tools::card(&app, "edit_sellbird_settings", &args, "en")).contains("No mailbox"));
    app.put("mail", json!({ "kind": "gmail", "name": "Alex", "address": "alex@example.com", "smtp_host": "smtp.gmail.com", "smtp_port": 587, "imap_host": "imap.gmail.com", "imap_port": 993 })).unwrap();
    lock(&world).secrets = vec![("mail.password".into(), "abcdefgh".into()), ("check.key".into(), "key-1".into())];
    app.put("check", json!({ "kind": "reoon" })).unwrap();
    for name in ["sellbird_settings", "sellbird_status"] {
        let text = tools::call(&app, name, &json!({}), None).unwrap().to_string();
        assert!(text.contains("reoon") && !text.contains("abcdefgh") && !text.contains("key-1"), "{text}");
    }
    let card = tools::card(&app, "edit_sellbird_settings", &args, "en").unwrap();
    assert!(!card.to_string().contains("abcdefgh") && said(&card).contains("=Alex Kim|"), "{card}");
    let done = tools::call(&app, "edit_sellbird_settings", &args, Some(&card["stamp"])).unwrap();
    assert!(!done.to_string().contains("abcdefgh"));
    assert_eq!((&app.setting("mail")["name"], &app.setting("mail")["address"]), (&json!("Alex Kim"), &json!("alex@example.com")));
    for more in [json!({ "action": "sender_name", "name": "B", "password": "x" }), json!({ "action": "address", "name": "B" })] {
        assert!(tools::card(&app, "edit_sellbird_settings", &more, "en").is_err());
    }
}

#[test]
fn the_widget_reads_again_only_when_something_changed() {
    let (app, world) = on();
    while app.changing.load(std::sync::atomic::Ordering::SeqCst) > 0 {
        std::hint::spin_loop();
    }
    lock(&world).outbox = vec![draft("a1", "Hello")];
    let seen = app.call("waits", &json!({})).unwrap();
    assert_eq!((&seen["phase"], &seen["emails"], &seen["replies"], &seen["running"]), (&json!("on"), &json!(1), &json!(0), &json!(false)));
    let rev = || app.call("rev", &json!({})).unwrap()["rev"].clone();
    let asked = lock(&world).asked.len();
    assert_eq!(rev(), seen["rev"]);
    assert_eq!(lock(&world).asked.len(), asked);
    app.handle("tick", &json!({})).unwrap();
    assert_eq!(rev(), seen["rev"]);
    lock(&world).outbox.push(draft("b2", "Written since"));
    app.handle("tick", &json!({})).unwrap();
    assert_ne!(rev(), seen["rev"]);
    let seen = app.call("waits", &json!({})).unwrap();
    tools::call(&app, "edit_sellbird_work", &json!({ "action": "pause_sending" }), None).unwrap();
    assert_ne!(rev(), seen["rev"]);
}

/// Runs `also` when the plugin sends `word` to Sellbird's program, before the answer.
fn upon(app: &Arc<App>, word: &'static str, also: impl Fn(&Arc<App>) + Send + Sync + 'static) {
    let (own, inner) = (app.clone(), lock(&app.host.stand_in).clone().unwrap());
    *lock(&app.host.stand_in) = Some(Arc::new(move |method, p| {
        if p.to_string().contains(word) {
            also(&own);
        }
        inner(method, p)
    }));
}

#[test]
fn the_screen_hears_of_work_that_goes_on_and_of_a_long_job_that_ends() {
    let rev = |app: &Arc<App>| app.call("rev", &json!({})).unwrap()["rev"].clone();
    let moves = |app: &Arc<App>, was: &Value| {
        let since = Instant::now();
        while rev(app) == *was {
            assert!(since.elapsed() < Duration::from_secs(5), "nothing is told");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let (app, _world) = away();
    app.put("working", json!(true)).unwrap();
    let (tell, told) = std::sync::mpsc::channel();
    upon(&app, "/api/sellbird/start", move |app| tell.send(rev(app)).unwrap());
    app.call("turn_on", &json!({})).unwrap();
    moves(&app, &told.recv_timeout(Duration::from_secs(10)).unwrap());

    wait(&app, Phase::On);
    let gate = Arc::new(Mutex::new(()));
    let (shut, door) = (lock(&gate), gate.clone());
    upon(&app, "haru@example.com", move |_| drop(lock(&door)));
    app.call("people.add", &json!({ "text": "haru@example.com", "agreed": true })).unwrap();
    let was = rev(&app);
    drop(shut);
    moves(&app, &was);
}

/// The row values 0.1.2 wrote, and the program it installed.
#[test]
fn opens_what_0_1_2_stored() {
    let (app, world) = away();
    let mail = json!({ "kind": "naver", "name": "Sora", "address": "sora@example.com", "smtp_host": "smtp.naver.com", "smtp_port": 587, "imap_host": "imap.naver.com", "imap_port": 993 });
    for (k, v) in [("on", json!(true)), ("working", json!(true)), ("mail", mail.clone()), ("check", json!({ "kind": "hunter" })), ("told", json!({ "emails": 2, "replies": 1 }))] {
        app.put(k, v).unwrap();
    }
    let v = tools::call(&app, "sellbird_settings", &json!({}), None).unwrap()["result"].clone();
    assert_eq!((&v["mailbox"], &v["address_check"], &v["turned_on"], &v["working"]), (&mail, &json!("hunter"), &json!(true), &json!(true)));
    app.call("turn_on", &json!({})).unwrap();
    wait(&app, Phase::On);
    let since = Instant::now();
    while !lock(&world).asked.iter().any(|a| a.0 == "POST /api/sellbird/start") {
        assert!(since.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Keys written out in the code, such as `error.off` or `t('work.on')`.
fn keys(text: &str, starts: &[&str]) -> Vec<String> {
    let word = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.';
    let found = starts.iter().flat_map(|s| text.match_indices(s).map(|(at, s)| text[at + s.len()..].chars().take_while(|c| word(*c)).collect::<String>()));
    found.filter(|k| k.contains('.') && !k.ends_with(['.', '_'])).collect()
}

#[test]
fn every_text_the_code_names_exists_in_every_language() {
    let texts = Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")));
    let ui = [include_str!("../ui/main.js"), include_str!("../ui/setup.js"), include_str!("../ui/desk.js"), include_str!("../ui/parts.js"), include_str!("../ui/widget.js")].concat();
    let own = [include_str!("app.rs"), include_str!("engine.rs"), include_str!("setup.rs"), include_str!("desk.rs"), include_str!("tools.rs")].concat();
    let mut all = keys(&ui, &["t('", "? '", ": '"]).into_iter().filter(|k| !k.starts_with("smtp.") && !k.starts_with("imap.") && !k.starts_with("example.")).collect::<Vec<_>>();
    all.extend(keys(&own, &["user(\"", "told(\"", "t(\"", "_ => \""]).into_iter().filter(|k| k.starts_with("error.") || k.starts_with("card.")));
    for code in ["off", "start", "train", "mail_login", "mail_out", "mail_in", "mail_in_login", "people", "opt_out_words", "failed"] {
        all.push(format!("error.{code}"));
    }
    for act in tools::list().iter().flat_map(|t| t["ask"].as_array().cloned().unwrap_or_default()) {
        all.push(format!("card.{}", act.as_str().unwrap()));
    }
    all.extend(crate::setup::FIELDS.iter().map(|f| format!("field.{}", f.0)));
    assert!(all.len() > 150);
    // Sellbird refuses to start on a line whose words it does not know, and it knows none in these languages.
    for lang in ["ko", "ja", "zh-Hans", "pt-BR"] {
        assert!(texts.t(lang, "company.opt_out_default", &[]).contains("stop"), "{lang}");
    }
    for lang in LANGS {
        for key in &all {
            let said = texts.t(lang, key, &[]);
            assert!(said != *key, "{lang}: {key}");
        }
    }
}
