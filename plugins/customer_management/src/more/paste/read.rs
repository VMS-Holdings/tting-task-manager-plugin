use super::*;
use crate::fields::CALL_OUTCOME;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::Map;
use std::collections::HashMap;

const HOUR: i64 = 3_600_000;
const TITLE: usize = 120;

pub struct Reader<'a> {
    cx: &'a Cx,
    text: &'a str,
    about: Option<Value>,
    known: Known,
    /// Open deals of the records the text names: the ones it can mean.
    deals: Vec<Value>,
    stages: Vec<(i64, String)>,
    currency: String,
    items: Vec<Value>,
    /// The item each ref of the model became.
    refs: HashMap<String, String>,
}

/// A text the model gave, when the pasted text holds it.
fn said(text: &str, v: &Value) -> Option<String> {
    let word = plain::clip(v.as_str()?, 300);
    plain::holds(text, &word).then_some(word)
}

fn one_of(all: &[&str], v: &Value) -> Value {
    all.iter().find(|x| *v == **x).map_or(Value::Null, |x| json!(x))
}

impl<'a> Reader<'a> {
    pub fn new(cx: &'a Cx, c: &Connection, text: &'a str, about: Option<Value>) -> Out<Self> {
        // The first call of the store sets up the stages.
        store::run(cx, c, "rev", &Value::Null)?;
        let known = Known::read(c)?;
        let own = about.as_ref().and_then(|r| r["id"].as_i64());
        let mut near: Vec<i64> = known.people_in(text).iter().take(NAMES).flat_map(|p| [Some(p.id), p.company]).flatten().collect();
        near.extend(known.firms_in(text).iter().take(NAMES).map(|f| f.id).chain(own));
        let mut deals = open_deals(cx, c, &near, NAMES)?;
        deals.extend(about.clone().filter(|r| r["kind"] == "deal" && !deals.iter().any(|d| d["id"] == r["id"])));
        let stages = store::stages(c)?.into_iter().map(|s| (s.id, s.name)).collect();
        let mut out = Reader { cx, text, known, deals, stages, currency: store::currency(cx, c), items: vec![], refs: HashMap::new(), about: None };
        if let Some(r) = &about {
            out.tie("r", r["id"].as_i64().unwrap_or(0), r["kind"].as_str().unwrap_or_default(), r["name"].as_str().unwrap_or_default());
        }
        out.about = about;
        Ok(out)
    }

    fn base(&self) -> Base<'_> {
        Base::at(self.cx.now, &self.cx.env.lang)
    }

    /// What the model gets: the text, and only the few records it seems to name.
    pub fn input(&self) -> Value {
        let firm = |id: Option<i64>| self.known.firms.iter().find(|f| Some(f.id) == id).map(|f| f.name.clone());
        let people: Vec<Value> = self.known.people_in(self.text).iter().take(NAMES).map(|p| json!({ "last": p.last, "first": p.first, "company": firm(p.company) })).collect();
        let firms: Vec<&String> = self.known.firms_in(self.text).iter().take(NAMES).map(|f| &f.name).collect();
        let stage = |v: &Value| self.stages.iter().find(|s| *v == s.0).map(|s| s.1.clone());
        let amount = |v: &Value| v.as_i64().map(|n| format!("{} {}", money::plain(n, &self.currency), self.currency));
        let deals: Vec<Value> = self.deals.iter().map(|d| json!({ "known_id": d["id"], "name": d["name"], "stage": stage(&d["v"]["stage"]), "amount": amount(&d["v"]["amount"]), "with": d["primary"]["name"] })).collect();
        let mut input = json!({
            "text": self.text, "today": ai::day_said(self.cx.now), "now": cx::local(self.cx.now).format("%H:%M").to_string(), "language": ai::language(&self.cx.env.lang),
            "stages": self.stages.iter().map(|s| &s.1).collect::<Vec<_>>(), "known": { "contacts": people, "companies": firms, "deals": deals },
        });
        if let Some(r) = &self.about {
            input["about"] = json!({ "kind": r["kind"], "name": r["name"] });
        }
        input
    }

    fn tie(&mut self, name: &str, id: i64, what: &str, shown: &str) -> String {
        if let Some(there) = self.items.iter().find(|x| x["id"] == id && x["what"] == what) {
            return there["ref"].as_str().unwrap_or_default().into();
        }
        self.items.push(json!({ "ref": name, "what": what, "op": "tie", "id": id, "choices": [], "name": shown, "v": {}, "was": {}, "links": [], "check": [] }));
        name.into()
    }

    /// Adds a record: the one it is for sure, or a new one, with those it could be for the person to choose from.
    fn record(&mut self, c: &Connection, said: &Value, what: &str, v: Map<String, Value>, found: (Option<i64>, Vec<i64>), check: Vec<&str>) -> Out<()> {
        let own = said["ref"].as_str().unwrap_or_default().to_string();
        let shown = v.get("name").and_then(Value::as_str).map(String::from);
        let part = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let person = plain::person(&self.cx.env.lang, &part("last"), &part("first"));
        let shown = shown.unwrap_or(if person.is_empty() { part("email") } else { person });
        let Some(id) = found.0 else {
            let choices = if found.1.is_empty() && what != "deal" { store::similar(self.cx, c, what, &Value::Object(v.clone()))? } else { store::lite(self.cx, c, &found.1)? };
            self.items.push(json!({ "ref": own, "what": what, "op": "new", "id": null, "choices": choices, "name": shown, "v": v, "was": {}, "links": [], "check": check }));
            self.refs.insert(own.clone(), own);
            return Ok(());
        };
        let Some(rec) = store::rec(self.cx, c, id)? else { return Ok(()) };
        let now = &rec["v"];
        // The name stays, and a second email is no reason to change the first.
        let kept = |k: &str| ["name", "last", "first"].contains(&k) || (["email", "domain"].contains(&k) && !now[k].is_null());
        // 구매팀장 says more than the 팀장 of the text.
        let covered = |k: &str, x: &Value| matches!((now[k].as_str(), x.as_str()), (Some(now), Some(x)) if plain::holds(now, x));
        let v: Map<String, Value> = v.into_iter().filter(|(k, x)| !kept(k) && !covered(k, x) && (now[k.as_str()] != *x) && (!x.is_null() || check.contains(&k.as_str()))).collect();
        let was: Map<String, Value> = v.keys().map(|k| (k.clone(), now[k.as_str()].clone())).collect();
        let at = self.tie(&own, id, what, rec["name"].as_str().unwrap_or_default());
        if let Some(item) = self.items.iter_mut().find(|x| x["ref"] == at.as_str()).filter(|_| !v.is_empty()) {
            let check: Vec<&str> = check.into_iter().filter(|k| v.contains_key(*k)).collect();
            (item["op"], item["v"], item["was"], item["check"]) = (json!("edit"), Value::Object(v), Value::Object(was), json!(check));
        }
        self.refs.insert(own, at);
        Ok(())
    }

    /// A value the store would take, from the words of the text.
    fn put(&self, c: &Connection, v: &mut Map<String, Value>, kind: &str, key: &str, said_as: &Value) {
        let found = said(self.text, said_as).and_then(|w| store::validate(self.cx, c, kind, key, &json!(w)).ok());
        v.extend(found.filter(|x| !x.is_null()).map(|x| (key.to_string(), x)));
    }

    fn id_of(&self, said: &Value) -> Option<i64> {
        let at = self.refs.get(said.as_str()?)?;
        self.items.iter().find(|x| x["ref"] == at.as_str())?["id"].as_i64()
    }

    /// False when nothing of the answer is of use.
    pub fn model(&mut self, c: &Connection, answer: &Value) -> Out<bool> {
        let list = |key: &str| answer[key].as_array().cloned().unwrap_or_default();
        let before = self.items.len();
        for x in list("companies") {
            let mut v = Map::new();
            for key in ["name", "domain", "phone", "industry", "city"] {
                self.put(c, &mut v, "company", key, &x[key]);
            }
            let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
            let (one, more) = self.known.firm(text("name"), text("domain"));
            let found = (one.map(|f| f.id), more.iter().map(|f| f.id).collect());
            if v.contains_key("name") || found.0.is_some() {
                self.record(c, &x, "company", v, found, vec![])?;
            }
        }
        for x in list("contacts") {
            let mut v = Map::new();
            for key in ["last", "first", "email", "phone", "job"] {
                self.put(c, &mut v, "contact", key, &x[key]);
            }
            let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
            let (one, more) = self.known.person(text("last"), text("first"), text("email"), text("phone"), self.id_of(&x["company"]));
            let found = (one.map(|p| p.id), more.iter().map(|p| p.id).collect());
            if ["last", "first", "email"].iter().any(|k| v.contains_key(*k)) || found.0.is_some() {
                self.record(c, &x, "contact", v, found, vec![])?;
                self.link(&x["ref"], &[x["company"].clone()]);
            }
        }
        for x in list("deals") {
            self.deal(c, &x)?;
        }
        self.around(c)?;
        for x in list("activities") {
            self.activity(&x);
        }
        for x in list("tasks") {
            self.task(&x);
        }
        Ok(self.items.len() > before)
    }

    fn deal(&mut self, c: &Connection, x: &Value) -> Out<()> {
        let by_id = self.deals.iter().find(|d| d["id"] == x["known_id"]);
        let by_name = || self.deals.iter().find(|d| plain::key(d["name"].as_str().unwrap_or_default()) == plain::key(x["name"].as_str().unwrap_or("-")));
        let found = by_id.or_else(by_name).and_then(|d| d["id"].as_i64());
        let mut v = Map::new();
        let mut check = vec![];
        let name = plain::clip(x["name"].as_str().unwrap_or_default(), TITLE);
        if !name.is_empty() {
            v.insert("name".into(), json!(name));
        }
        let stage = self.stages.iter().find(|s| plain::key(&s.1) == plain::key(x["stage"].as_str().unwrap_or_default())).or(self.stages.first().filter(|_| found.is_none()));
        v.extend(stage.map(|s| ("stage".to_string(), json!(s.0))));
        let amount = x["amount"].as_str().and_then(|w| money::read(w, &self.currency)).filter(|n| *n >= 0 && money::said(self.text, *n, &self.currency));
        v.extend(amount.map(|n| ("amount".to_string(), json!(n))));
        if let Some(words) = said(self.text, &x["close"]) {
            let w = when::read(&words, self.base(), Lean::Ahead);
            if w.day.is_some() || w.doubt {
                v.insert("close".into(), json!(w.day.map(cx::iso)));
            }
            if w.doubt {
                check.push("close");
            }
        }
        let step = plain::clip(x["next_step"].as_str().unwrap_or_default(), 300);
        if !step.is_empty() && !money::unknown(&step, self.text, &[], &self.currency) {
            v.insert("next_step".into(), json!(step));
        }
        if found.is_none() {
            if !v.contains_key("name") {
                return Ok(());
            }
            // The usual closing day, so that the card shows what will be saved.
            v.entry("close").or_insert(json!(store::default_close(self.cx, c)?));
        }
        self.record(c, x, "deal", v, (found, vec![]), check)?;
        let mut with = x["contacts"].as_array().cloned().unwrap_or_default();
        with.push(x["company"].clone());
        self.link(&x["ref"], &with);
        Ok(())
    }

    /// Links the item of one ref to those of others.
    fn link(&mut self, from: &Value, to: &[Value]) {
        let at = |v: &Value| v.as_str().and_then(|r| self.refs.get(r)).cloned();
        let (Some(from), to) = (at(from), to.iter().filter_map(at).collect::<Vec<_>>()) else { return };
        let Some(item) = self.items.iter_mut().find(|x| x["ref"] == from.as_str()) else { return };
        for r in to.into_iter().filter(|r| *r != from) {
            if !item["links"].as_array().is_some_and(|l| l.contains(&json!(r))) {
                item["links"].as_array_mut().into_iter().for_each(|l| l.push(json!(r)));
            }
        }
    }

    /// What an activity of these records goes onto too: the primary company, and their open deals unless the text has one of its own.
    fn around(&mut self, c: &Connection) -> Out<()> {
        let ids: Vec<i64> = self.items.iter().filter_map(|x| x["id"].as_i64()).collect();
        let own_deal = self.items.iter().any(|x| x["what"] == "deal");
        let links = store::run(self.cx, c, "act.links", &json!({ "ids": ids }))?;
        for l in links["links"].as_array().into_iter().flatten().filter(|l| l["kind"] != "deal" || !own_deal) {
            let (id, kind) = (l["id"].as_i64().unwrap_or(0), l["kind"].as_str().unwrap_or_default());
            self.tie(&format!("k{id}"), id, kind, l["name"].as_str().unwrap_or_default());
        }
        Ok(())
    }

    /// The items an activity is about, with what is tied to them. Without any, all of them.
    fn about(&self, said: &Value) -> Vec<Value> {
        let records = || self.items.iter().filter(|x| ["contact", "company", "deal"].iter().any(|k| x["what"] == *k));
        let named: Vec<&String> = said.as_array().into_iter().flatten().filter_map(|r| self.refs.get(r.as_str()?)).collect();
        let is = |x: &Value| named.iter().any(|n| x["ref"] == n.as_str());
        let tied = |x: &Value| x["links"].as_array().into_iter().flatten().any(|l| named.iter().any(|n| *l == n.as_str()));
        let near = |x: &Value| is(x) || tied(x) || x["ref"] == "r" || x["ref"].as_str().is_some_and(|r| r.starts_with('k')) || records().any(|o| is(o) && o["links"].as_array().is_some_and(|l| l.contains(&x["ref"])));
        records().filter(|x| named.is_empty() || near(x)).map(|x| x["ref"].clone()).collect()
    }

    fn activity(&mut self, x: &Value) {
        let kind = ["note", "call", "meeting", "message"].into_iter().find(|k| x["type"] == *k).unwrap_or("note");
        let planned = kind == "meeting" && x["planned"] == true;
        let words = said(self.text, &x["when"]).unwrap_or_default();
        let lean = if planned { Lean::Ahead } else { Lean::Past };
        let (at, look, end) = moment(&words, self.base(), lean, self.cx.now);
        let body = plain::clip(x["text"].as_str().unwrap_or_default(), TOP);
        // An amount the text does not have: better the text itself.
        let body = if body.is_empty() || money::unknown(&body, self.text, &[], &self.currency) { self.text.to_string() } else { body };
        let mut v = json!({ "type": kind, "body": body, "at": at });
        match kind {
            "call" => {
                v["outcome"] = one_of(CALL_OUTCOME, &x["outcome"]);
                v["direction"] = one_of(DIRECTION, &x["direction"]);
                v["end_at"] = json!(end);
            }
            "meeting" => {
                v["outcome"] = json!(if planned { "scheduled" } else { "completed" });
                v["end_at"] = json!(end.or(at.map(|a| a + HOUR)));
            }
            "message" => {
                v["direction"] = one_of(DIRECTION, &x["direction"]);
                v["channel"] = json!(CHANNEL.iter().find(|k| x["channel"] == **k).unwrap_or(&CHANNEL[0]));
            }
            _ => {}
        }
        self.push("activity", v, self.about(&x["about"]), if look { vec!["at"] } else { vec![] });
    }

    fn task(&mut self, x: &Value) {
        let title = plain::clip(x["title"].as_str().unwrap_or_default(), TITLE);
        if title.is_empty() || money::unknown(&title, self.text, &[], &self.currency) {
            return;
        }
        let w = when::read(&said(self.text, &x["when"]).unwrap_or_default(), self.base(), Lean::Ahead);
        let kind = TASK_TYPE.iter().find(|k| x["task_type"] == **k).copied().unwrap_or_else(|| store::guess_task_type(&title));
        self.push("task", task(&title, &w, kind), self.about(&x["about"]), if w.doubt { vec!["due"] } else { vec![] });
    }

    fn push(&mut self, what: &str, v: Value, links: Vec<Value>, check: Vec<&str>) {
        let n = self.items.iter().filter(|x| x["what"] == what).count() + 1;
        let name = v["title"].as_str().unwrap_or_default().to_string();
        self.items.push(json!({ "ref": format!("{}{n}", &what[..1]), "what": what, "op": "new", "id": null, "choices": [], "name": name, "v": v, "was": {}, "links": links, "check": check }));
    }

    /// Without the model: the records whose email, phone or name is in the text, the whole text as a note, and each line with a day still
    /// to come as a task.
    pub fn rules(&mut self, c: &Connection) -> Out<()> {
        self.items.retain(|x| x["ref"] == "r");
        self.refs.clear();
        let people: Vec<i64> = self.known.people_in(self.text).iter().take(NAMES).map(|p| p.id).collect();
        let firms: Vec<i64> = self.known.firms_in(self.text).iter().take(NAMES).map(|f| f.id).collect();
        for l in store::lite(self.cx, c, &[firms, people].concat())? {
            let id = l["id"].as_i64().unwrap_or(0);
            self.tie(&format!("k{id}"), id, l["kind"].as_str().unwrap_or_default(), l["name"].as_str().unwrap_or_default());
        }
        self.around(c)?;
        let (mut at, mut tasks) = (None, vec![]);
        for line in self.text.lines().flat_map(ai::sentences) {
            let [past, ahead] = [Lean::Past, Lean::Ahead].map(|lean| when::read(&line, self.base(), lean));
            // Only a day that is the same either way: 5일 could be the last or the next.
            let Some(day) = past.day.filter(|d| ahead.day == Some(*d) && !past.doubt && !when::days(&line, self.base()).is_empty()) else { continue };
            if day > self.base().now.date() {
                tasks.push((plain::clip(&line, TITLE), ahead));
            } else if at.is_none() && day < self.base().now.date() {
                at = past.starts().or(cx::time("09:00").map(|t| cx::moment(day, t)));
            }
        }
        self.push("activity", json!({ "type": "note", "body": self.text, "at": at.unwrap_or(self.cx.now) }), self.about(&Value::Null), vec![]);
        for (title, w) in tasks {
            self.push("task", task(&title, &w, store::guess_task_type(&title)), self.about(&Value::Null), vec!["due"]);
        }
        Ok(())
    }

    pub fn done(self) -> Vec<Value> {
        self.items
    }
}

fn task(title: &str, w: &when::When, kind: &str) -> Value {
    json!({ "title": title, "due": w.day.map(cx::iso), "due_time": w.day.and(w.time).map(|t| t.format("%H:%M").to_string()), "task_type": kind })
}
