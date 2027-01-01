//! What Sellbird has to know before it works: the company, the mailbox, a key for checking addresses and what to look at.
//! Passwords and keys stay in the app's secret store and are handed over when Sellbird starts. They are never written to a file.
use crate::app::App;
use crate::engine::{Phase, Who, get, post, told};
use crate::rpc::{Out, Rpc, s, user};
use serde_json::{Map, Value, json};
use std::fs;
use std::sync::Arc;
use std::time::Duration;

const MAIL_SECRET: &str = "mail.password";
const CHECK_SECRET: &str = "check.key";
const CHECKERS: [(&str, &str); 3] = [("reoon", "REOON_API_KEY"), ("zerobounce", "ZEROBOUNCE_API_KEY"), ("hunter", "HUNTER_API_KEY")];
/// kind, server for sending and its port, server for reading.
const MAILS: [(&str, &str, i64, &str); 3] =
    [("gmail", "smtp.gmail.com", 587, "imap.gmail.com"), ("naver", "smtp.naver.com", 587, "imap.naver.com"), ("daum", "smtp.daum.net", 465, "imap.daum.net")];
/// Sellbird's own limits.
const TEXT_TOP: usize = 2000;
const LIST_TOP: usize = 30;
const PEOPLE_TOP: usize = 200;

/// Fields of the company form: name, section of Sellbird's settings, its name there, whether it is a list.
pub const FIELDS: [(&str, &str, &str, bool); 15] = [
    ("company", "", "", false),
    ("product", "product", "name", false),
    ("description", "product", "description", false),
    ("pricing", "product", "pricing", false),
    ("benefits", "product", "key_benefits", true),
    ("role", "persona", "role", false),
    ("tone", "persona", "tone", false),
    ("industries", "icp", "industries", true),
    ("titles", "icp", "titles", true),
    ("size", "icp", "company_size", false),
    ("places", "icp", "geography", true),
    ("offer", "offer", "entry", false),
    ("booking", "offer", "booking_url", false),
    ("address", "compliance", "postal_address", false),
    ("opt_out", "compliance", "opt_out_line", false),
];
/// Kept from Sellbird's own example when the form is empty.
const KEPT: [&str; 3] = ["role", "tone", "opt_out"];
const NEEDED: [&str; 5] = ["company", "product", "description", "industries", "places"];

fn clip(text: &str) -> String {
    text.trim().chars().take(TEXT_TOP).collect()
}

/// A name goes into the header of an email, where a line break is an error.
pub fn one_line(text: &str) -> String {
    let parts = text.split(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')).map(str::trim).filter(|x| !x.is_empty());
    clip(&parts.collect::<Vec<_>>().join(" "))
}

fn field(given: &Value, list: bool) -> Value {
    if list {
        let items = given.as_array().into_iter().flatten().filter_map(Value::as_str).map(clip).filter(|x| !x.is_empty());
        json!(items.take(LIST_TOP).collect::<Vec<_>>())
    } else {
        json!(clip(given.as_str().unwrap_or_default()))
    }
}

fn blank(v: &Value) -> bool {
    v.is_null() || v == "" || v.as_array().is_some_and(Vec::is_empty)
}

/// A web address, with `https://` put in front when it is missing.
fn web(text: &str) -> Out<String> {
    let text = text.trim();
    let full = if text.starts_with("http://") || text.starts_with("https://") { text.to_string() } else { format!("https://{text}") };
    let host = full.split("//").nth(1).unwrap_or_default().split('/').next().unwrap_or_default();
    if host.contains('.') && !host.starts_with(['.', '-']) && !full.contains(char::is_whitespace) { Ok(full) } else { Err(user("error.web_address")) }
}

fn is_address(text: &str) -> bool {
    let bad = |c: char| c.is_whitespace() || ",;<>\"".contains(c);
    text.split_once('@').is_some_and(|(who, host)| !who.is_empty() && !host.contains('@') && host.contains('.') && !host.starts_with('.') && !host.ends_with('.')) && !text.contains(bad)
}

/// One person on each line: the address anywhere in it, then name, company and job in this order.
pub fn read_people(text: &str) -> (Vec<Value>, usize) {
    let mut left = 0;
    let mut people: Vec<Value> = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut rest: Vec<&str> = line.split(['\t', ',', ';']).map(|c| c.trim().trim_matches('"')).collect();
        let Some(at) = rest.iter().position(|c| is_address(c)) else {
            left += 1;
            continue;
        };
        let email = rest.remove(at).to_lowercase();
        if people.iter().any(|p| p["email"] == email) {
            continue;
        }
        let mut words = rest.into_iter().filter(|c| !c.is_empty());
        let mut next = || words.next().unwrap_or_default();
        people.push(json!({ "email": email, "name": next(), "company": next(), "title": next() }));
    }
    (people, left)
}

/// The same from a tool, which names each field. One that cannot be read stops all of them.
pub fn listed_people(given: &Value) -> Out<Vec<Value>> {
    let mut people: Vec<Value> = vec![];
    for x in given.as_array().into_iter().flatten() {
        let email = s(x, "email").to_lowercase();
        if !is_address(&email) {
            return Err(told("error.mail_address", &email));
        }
        if !people.iter().any(|p| p["email"] == email) {
            people.push(json!({ "email": email, "name": clip(&s(x, "name")), "company": clip(&s(x, "company")), "title": clip(&s(x, "title")) }));
        }
    }
    few_enough(&people)?;
    Ok(people)
}

fn few_enough(people: &[Value]) -> Out<()> {
    match people.len() {
        0 => Err(user("error.no_people")),
        n if n > PEOPLE_TOP => Err(user("error.many_people")),
        _ => Ok(()),
    }
}

const EXAMPLE_COMPANY: &str = "Your Company";

impl App {
    /// What Sellbird finds in its environment. Its own `.env` file stays empty.
    pub fn keys(&self) -> Value {
        let mut env = Map::new();
        let mail = self.setting("mail");
        if let Some(password) = mail["address"].as_str().and_then(|_| self.host.secret(MAIL_SECRET)) {
            for way in ["smtp", "imap"] {
                let name = way.to_uppercase();
                env.insert(format!("{name}_HOST"), mail[format!("{way}_host")].clone());
                env.insert(format!("{name}_PORT"), json!(mail[format!("{way}_port")].to_string()));
                env.insert(format!("{name}_USERNAME"), mail["address"].clone());
                env.insert(format!("{name}_PASSWORD"), json!(password));
            }
        }
        let checker = self.setting("check");
        if let Some((_, name)) = CHECKERS.iter().find(|c| checker["kind"] == c.0)
            && let Some(key) = self.host.secret(CHECK_SECRET)
        {
            env.insert(name.to_string(), json!(key));
        }
        Value::Object(env)
    }

    /// The company form. Sellbird starts with an example company; until a person fills it in, the form is empty.
    pub fn company(&self, who: Who) -> Rpc {
        let v = self.one(who, get("/api/company"))?;
        let known = v["persona"]["company"].as_str().is_some_and(|c| !c.is_empty() && c != EXAMPLE_COMPANY);
        let mut form = Map::new();
        for (name, section, theirs, list) in FIELDS {
            let kept = if section.is_empty() { &v["persona"]["company"] } else { &v[section][theirs] };
            form.insert(name.into(), if known || KEPT.contains(&name) { field(kept, list) } else { field(&Value::Null, list) });
        }
        Ok(json!({ "known": known, "form": form }))
    }

    pub fn company_after(&self, given: &Value) -> Out<(Value, bool)> {
        let was = self.company(Who::Person)?;
        let mut form = was["form"].clone();
        for (name, _, _, list) in FIELDS {
            if !given[name].is_null() {
                form[name] = field(&given[name], list);
            }
        }
        if NEEDED.iter().any(|n| blank(&form[*n])) {
            return Err(user("error.company_needs"));
        }
        if blank(&form["opt_out"]) {
            return Err(user("error.opt_out"));
        }
        if !blank(&form["booking"]) {
            form["booking"] = json!(web(&s(&form, "booking"))?);
        }
        Ok((form, was["known"] == true))
    }

    pub fn save_company(&self, given: &Value) -> Rpc {
        self.idle()?;
        let (form, known) = self.company_after(given)?;
        let mut sections: Map<String, Value> = Map::new();
        for (name, section, theirs, _) in FIELDS.iter().filter(|f| !f.1.is_empty()) {
            sections.entry(section.to_string()).or_insert_with(|| json!({}))[*theirs] = form[*name].clone();
        }
        let mut own = json!({ "persona.company": form["company"] });
        if !known {
            // Sellbird's example has made-up answers to objections and a made-up profile. Neither may reach a real person.
            sections["product"]["objection_responses"] = json!({});
            own["persona.linkedin"] = json!("");
        }
        let place = |section: &str| if section == "offer" { "product.offer".to_string() } else { section.to_string() };
        let later: Map<String, Value> = FIELDS.iter().filter(|f| !f.1.is_empty()).map(|f| (format!("{}.{}", place(f.1), f.2), form[f.0].clone())).collect();
        self.helper("config", json!({ "set": own, "later": later }), Duration::from_secs(30))?;
        self.ask_in_turn(sections.into_iter().map(|(section, fields)| post("/api/company", json!({ "section": section, "fields": fields }))).collect())?;
        self.work_again();
        self.company(Who::Person)
    }

    /// Sellbird reads its settings when its work starts.
    fn work_again(&self) {
        if self.setting("working") == true
            && let Err(e) = self.answer_stop_start()
        {
            eprintln!("work did not go on: {}", e.1);
        }
    }

    fn answer_stop_start(&self) -> Out<()> {
        if self.one(Who::Person, get("/api/sellbird/status"))?["running"] == true {
            self.one(Who::Person, post("/api/sellbird/stop", json!({})))?;
        }
        self.one(Who::Person, post("/api/sellbird/start", json!({}))).map(|_| ())
    }

    pub fn train(self: &Arc<Self>, given: &str) -> Rpc {
        if self.phase() != Phase::On {
            return Err(user("error.off"));
        }
        let url = web(given)?;
        let was = self.one(Who::Person, get("/api/company"))?["persona"].clone();
        let _ = fs::remove_file(self.place("link").join("train.log"));
        self.begin("train", move |app| {
            app.helper("train", json!({ "url": url }), Duration::from_secs(40 * 60))?;
            // The first reading signs as Sellbird's example person again.
            let mut own: Map<String, Value> = ["name", "email", "role", "tone"].iter().map(|k| (format!("persona.{k}"), was[k].clone())).collect();
            if was["company"] == EXAMPLE_COMPANY {
                own.insert("persona.linkedin".into(), json!(""));
            }
            app.helper("config", json!({ "set": own }), Duration::from_secs(30))?;
            app.work_again();
            Ok(json!({}))
        })?;
        Ok(json!({}))
    }

    /// Of six steps, how far reading the website is.
    pub fn train_step(&self) -> usize {
        let said = fs::read_to_string(self.place("link").join("train.log")).unwrap_or_default();
        (1..=6).rev().find(|n| said.contains(&format!("[{n}/6]"))).unwrap_or(0)
    }

    pub fn mailbox(&self) -> Value {
        let mail = self.setting("mail");
        json!({ "mail": mail, "has_password": mail["address"].is_string() && self.host.secret(MAIL_SECRET).is_some(), "checker": self.setting("check")["kind"] })
    }

    /// Signs in to the mailbox first, and keeps it only when that works.
    pub fn save_mailbox(self: &Arc<Self>, given: &Value) -> Rpc {
        self.idle()?;
        if self.phase() != Phase::On {
            return Err(user("error.off"));
        }
        let (kind, name, address) = (s(given, "kind"), one_line(&s(given, "name")), s(given, "address"));
        if !is_address(&address) {
            return Err(user("error.mail_address"));
        }
        if name.is_empty() {
            return Err(user("error.mail_name"));
        }
        let port = |k: &str| given[k].as_i64().filter(|p| (1..=65535).contains(p)).ok_or_else(|| user("error.mail_server"));
        let servers = match MAILS.iter().find(|m| m.0 == kind) {
            Some(m) => json!({ "smtp_host": m.1, "smtp_port": m.2, "imap_host": m.3, "imap_port": 993 }),
            None => json!({ "smtp_host": s(given, "smtp_host"), "smtp_port": port("smtp_port")?, "imap_host": s(given, "imap_host"), "imap_port": port("imap_port")? }),
        };
        if ["smtp_host", "imap_host"].iter().any(|k| !servers[*k].as_str().is_some_and(|h| h.contains('.') && !h.contains(char::is_whitespace))) {
            return Err(user("error.mail_server"));
        }
        let old = self.setting("mail");
        let typed = s(given, "password");
        // The kept password goes only to the server it was given for.
        let same = old["address"] == address.as_str() && servers.as_object().into_iter().flatten().all(|(k, v)| old[k] == *v);
        let password = if !typed.is_empty() {
            // Google shows app passwords in groups of four.
            if kind == "gmail" { typed.replace(' ', "") } else { typed.clone() }
        } else if same {
            self.host.secret(MAIL_SECRET).ok_or_else(|| user("error.mail_password"))?
        } else {
            return Err(user("error.mail_password"));
        };
        let mut test = servers.clone();
        test["username"] = json!(address);
        test["password"] = json!(password);
        self.helper("mail", test, Duration::from_secs(90))?;
        self.host.set_secret(MAIL_SECRET, &password).map_err(|e| told("error.storage", &e))?;
        let mut mail = servers;
        for (k, v) in [("kind", &kind), ("name", &name), ("address", &address)] {
            mail[k] = json!(v);
        }
        self.put("mail", mail)?;
        self.helper("config", json!({ "set": { "persona.name": name, "persona.email": address, "channels.email.provider": "smtp" } }), Duration::from_secs(30))?;
        self.restart();
        Ok(self.mailbox())
    }

    pub fn save_checker(self: &Arc<Self>, given: &Value) -> Rpc {
        self.idle()?;
        let (kind, key) = (s(given, "kind"), s(given, "key"));
        if !CHECKERS.iter().any(|c| c.0 == kind) || key.is_empty() || key.contains(char::is_whitespace) {
            return Err(user("error.check_key"));
        }
        self.host.set_secret(CHECK_SECRET, &key).map_err(|e| told("error.storage", &e))?;
        self.put("check", json!({ "kind": kind }))?;
        self.restart();
        Ok(self.mailbox())
    }

    /// What Sellbird may collect about companies. It collects nothing a person has not agreed to.
    pub fn signals(&self, who: Who) -> Rpc {
        let v = self.one(who, get("/api/signals"))?;
        let mut rows = vec![];
        for group in v["groups"].as_array().into_iter().flatten() {
            for x in group["signals"].as_array().into_iter().flatten() {
                let cost = s(x, "cost_note").to_lowercase();
                rows.push(json!({ "code": x["code"], "group": group["key"], "label": x["label"], "about": x["description"], "status": x["status"],
                    "cost": x["cost_note"], "free": cost.starts_with("free") || cost.starts_with("included") }));
            }
        }
        Ok(json!({ "rows": rows }))
    }

    pub fn save_signals(&self, given: &Value) -> Rpc {
        let codes = |k: &str| -> Vec<String> { given[k].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect() };
        let calls = [("confirmed", codes("yes")), ("rejected", codes("no"))];
        let calls = calls.into_iter().filter(|c| !c.1.is_empty()).map(|(status, codes)| post("/api/signals/status", json!({ "status": status, "codes": codes }))).collect();
        self.ask_in_turn(calls)?;
        self.signals(Who::Person)
    }

    pub fn add_people(self: &Arc<Self>, given: &Value) -> Rpc {
        if given["agreed"] != true {
            return Err(user("error.agree"));
        }
        if self.phase() != Phase::On {
            return Err(user("error.off"));
        }
        let (people, left) = if given["people"].is_array() { (listed_people(&given["people"])?, 0) } else { read_people(given["text"].as_str().unwrap_or_default()) };
        few_enough(&people)?;
        self.begin("people", move |app| {
            let mut v = app.helper("people", json!({ "people": people, "env": app.keys() }), Duration::from_secs(30 * 60))?;
            v["unread"] = json!(left);
            Ok(v)
        })?;
        Ok(json!({}))
    }
}
