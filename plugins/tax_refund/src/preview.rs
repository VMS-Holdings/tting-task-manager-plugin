//! What a reading would change, before it is saved: which records it goes into, what is wrong, and the refund before and after.
use crate::app::App;
use crate::calc::{self, Names};
use crate::claims;
use crate::db::{self, Tape};
use crate::form;
use crate::model::*;
use crate::rpc::{Rpc, s, user};
use crate::sample;
use crate::store;
use crate::text::Texts;
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap};

const HELD: [&str; 5] = ["pension", "health", "employment", "income_tax", "local_tax"];
/// Beside the fields of a body, in a saved record.
const NOT_FIELDS: [&str; 4] = ["id", "v", "sample", "docs"];

/// Letters and digits only: "(주)별숲 문구" and "주 별숲문구" are one name.
fn plain(v: &Value) -> String {
    v.as_str().unwrap_or_default().chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn words(list: &Value) -> Vec<String> {
    list.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect()
}

/// The saved record that says the same: this spending, this company, this person.
pub fn twin(d: &Data, kind: &str, value: &Value) -> Option<i64> {
    let name = plain(&value["name"]);
    let same = |a: &Value, keys: &[&str]| keys.iter().all(|k| a[*k] == value[*k]);
    match kind {
        "job" => d.jobs.iter().find(|r| !name.is_empty() && plain(&json!(r.body.name)) == name).map(|r| r.id),
        "side" => d.sides.iter().find(|r| same(&to(&r.body), &["month", "gross"])).map(|r| r.id),
        "family" => d.family.iter().find(|r| {
            let there = to(&r.body);
            // There is one spouse at most, whose birth year may be missing.
            let one = value["relation"] == "spouse" && (there["birth_year"].is_null() || value["birth_year"].is_null());
            same(&there, &["relation"]) && (one || same(&there, &["birth_year"]))
        }).map(|r| r.id),
        // The same money can be called `월세` once and `월세 60만원 x 12개월` another time.
        "spend" => d.spends.iter().find(|r| same(&to(&r.body), &["category", "amount", "from", "to", "person"])).map(|r| r.id),
        _ => None,
    }
}

/// The name of the saved record when it is not the name given now.
fn called_otherwise(d: &Data, kind: &str, id: i64, value: &Value) -> Option<String> {
    let field = if kind == "spend" { "title" } else { "name" };
    let there = store::rec_of(d, kind, id)?;
    (plain(&there[field]) != plain(&value[field])).then(|| s(&there, field)).filter(|n| !n.is_empty())
}

fn changed(before: &Value, value: &Value) -> Vec<String> {
    let fields = before.as_object().into_iter().flatten().map(|(k, _)| k).filter(|k| !NOT_FIELDS.contains(&k.as_str()));
    fields.filter(|k| value.get(k.as_str()).is_some_and(|v| *v != before[k.as_str()])).cloned().collect()
}

/// Lays what the text says over the saved record. A guess of the reader changes nothing that is saved.
fn merge(kind: &str, before: &Value, item: &mut Value) {
    let (value, guessed) = (item["value"].clone(), words(&item["guessed"]));
    let told = |k: &str| !value[k].is_null() && !guessed.iter().any(|g| g == k);
    let mut out = before.clone();
    if let Some(fields) = out.as_object_mut() {
        fields.retain(|k, _| !NOT_FIELDS.contains(&k.as_str()));
    }
    let mut computed = words(&item["computed"]);
    let take = |out: &mut Value, keys: &[&str], unless: &[Value]| {
        for k in keys.iter().filter(|k| told(k) && !unless.contains(&value[**k])) {
            out[*k] = value[*k].clone();
        }
    };
    if kind == "job" {
        take(&mut out, &["from", "to", "pay", "bonus", "bonus_tax", "sme"], &[json!("none")]);
        if told("pay") && value["pay_kind"].is_string() {
            out["pay_kind"] = value["pay_kind"].clone();
        }
        // Monthly and yearly sums cannot stand side by side: those the text leaves out are carried over to its way of writing.
        if HELD.iter().any(|k| told(k)) && value["held_kind"].is_string() && value["held_kind"] != before["held_kind"] {
            let months = (out["to"].as_i64().unwrap_or(12) - out["from"].as_i64().unwrap_or(1) + 1).max(1);
            for k in HELD.iter().filter(|k| !told(k)) {
                if let Some(n) = before[*k].as_i64() {
                    out[*k] = json!(if value["held_kind"] == "total" { n.saturating_mul(months) } else { (n + months / 2) / months });
                    computed.push(k.to_string());
                }
            }
            out["held_kind"] = value["held_kind"].clone();
        }
        take(&mut out, &HELD, &[]);
    } else {
        take(&mut out, &["birth_year", "disabled", "low_income", "claimed"], &[json!(false), json!("unknown")]);
        take(&mut out, &["born"], &[json!("no")]);
        if before["name"] == "" {
            take(&mut out, &["name"], &[]);
        }
    }
    let changed = changed(before, &out);
    for (key, list) in [("guessed", guessed), ("check", words(&item["check"])), ("computed", computed)] {
        item[key] = json!(list.into_iter().filter(|k| changed.contains(k)).collect::<Vec<_>>());
    }
    item["match"] = json!({ "id": before["id"], "v": before["v"], "before": before, "changed": changed });
    item["value"] = out;
}

/// Follows what happened to the linked record while the preview was open. What the person or the text set stays set.
fn follow(d: &Data, kind: &str, item: &mut Value) {
    let Some(id) = item["match"]["id"].as_i64() else {
        item["match"] = Value::Null;
        return;
    };
    let Some(now) = store::rec_of(d, kind, id) else {
        item["match"] = Value::Null;
        item["job_gone"] = json!(kind == "job");
        return;
    };
    let before = item["match"]["before"].clone();
    if now["v"] != item["match"]["v"] && before.is_object() {
        let set = changed(&before, &item["value"]);
        for (k, v) in now.as_object().into_iter().flatten().filter(|(k, _)| !NOT_FIELDS.contains(&k.as_str()) && !set.contains(k)) {
            item["value"][k.as_str()] = v.clone();
        }
    }
    item["match"] = json!({ "id": id, "v": now["v"], "changed": changed(&now, &item["value"]), "before": now });
}

/// One item as it would be saved.
struct Step {
    at: usize,
    kind: String,
    /// The record it changes.
    id: Option<i64>,
    /// Its place in `after`: that record, or a made-up id below zero.
    place: i64,
    body: Value,
}

pub struct Looked {
    pub items: Vec<Value>,
    after: Data,
    steps: Vec<Step>,
    pub checks: usize,
}

/// Checks every item against the data and the items before it, the family first since spending can name a new person.
pub fn look_at(d: &Data, given: &[Value], names: impl Fn(&Data) -> Names) -> Looked {
    let mut items: Vec<Value> = given.iter().take(500).filter(|i| i["value"].is_object()).cloned().collect();
    let (mut after, mut steps, mut checks) = (d.clone(), vec![], 0);
    let mut people: HashMap<String, i64> = HashMap::new();
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|i| items[*i]["type"] != "family");
    for at in order {
        let item = &mut items[at];
        let (kind, on) = (s(item, "type"), item["on"] == true);
        follow(d, &kind, item);
        let id = item["match"]["id"].as_i64();
        let place = id.unwrap_or(-1 - at as i64);
        let mut value = item["value"].clone();
        if kind == "spend" {
            let cat = value["category"].as_str().and_then(Cat::read);
            if cat.is_some_and(Cat::only_me) {
                item["value"]["person"] = json!(ME);
                value["person"] = json!(ME);
            } else if let Some(key) = value["person"].as_str() {
                value["person"] = json!(people.get(key));
            }
            // Asked only where it means something, and it follows whom the money was for.
            let fits = cat == Some(Cat::Tuition) && (value["stage"] == "me") == (value["person"] == ME);
            for (k, keep) in [("stage", fits), ("cap", cat == Some(Cat::Mortgage))] {
                if !keep && let Some(fields) = item["value"].as_object_mut() {
                    fields.remove(k);
                    value[k] = Value::Null;
                }
            }
        }
        let (body, bad) = form::look_over(&kind, &after, id.and_then(|id| store::body_of(d, &kind, id)), id, &value);
        for (k, v) in body.as_object().into_iter().flatten() {
            let asked = match k.as_str() {
                "stage" => body["category"] == "tuition",
                "cap" => body["category"] == "mortgage",
                "docs" => false,
                _ => true,
            };
            if asked && !bad.contains_key(k) && item["value"].get(k).is_none() {
                item["value"][k.as_str()] = v.clone();
            }
        }
        let there = if id.is_none() { twin(d, &kind, &value) } else { None };
        item["same"] = json!(there.is_some() || (id.is_some() && item["match"]["changed"] == json!([])));
        item["alike"] = json!(there.and_then(|id| called_otherwise(d, &kind, id, &value)));
        item["job_gone"] = json!(item["job_gone"] == true);
        item["notes"] = json!([]);
        if on {
            checks += words(&item["check"]).into_iter().chain(bad.keys().cloned()).collect::<BTreeSet<_>>().len();
            if kind == "family" {
                people.insert(s(item, "key"), place);
            }
            if bad.is_empty() || kind == "family" {
                store::apply(&mut after, &kind, place, &body);
            }
            steps.push(Step { at, kind, id, place, body });
        }
        item["bad"] = json!(bad);
    }
    let (names, tax) = (names(&after), calc::calc(&after));
    for step in steps.iter().filter(|x| x.kind == "spend") {
        let (counted, notes) = claims::spend_seen(&after, &tax, &of(&step.body), &names);
        if counted == 0 && items[step.at]["bad"] == json!({}) {
            items[step.at]["notes"] = json!(notes);
        }
    }
    Looked { items, after, steps, checks }
}

fn sums(d: &Data, looked: Looked, into: &mut Value) {
    into["before"] = calc::short(d);
    into["after"] = calc::short(&looked.after);
    into["n"] = json!(looked.steps.len());
    into["checks"] = json!(looked.checks);
    into["items"] = json!(looked.items);
}

/// `preview.look`: the items after the person changed one.
pub fn look(app: &App, d: &Data, items: &Value) -> Value {
    let mut out = json!({});
    sums(d, look_at(d, items.as_array().map_or(&[], Vec::as_slice), |d| app.names(d)), &mut out);
    out
}

/// A fresh reading, linked to what is saved. What is there already is left out until the person puts it in.
pub fn dress(app: &App, d: &Data, mut read: Value) -> Value {
    let mut items = read["items"].as_array().cloned().unwrap_or_default();
    for item in items.iter_mut().filter(|i| i["value"].is_object()) {
        let kind = s(item, "type");
        let given = item["match_id"].as_i64().filter(|id| kind == "job" && store::rec_of(d, &kind, *id).is_some());
        let there = given.or_else(|| twin(d, &kind, &item["value"]));
        if let Some(before) = there.filter(|_| kind == "job" || kind == "family").and_then(|id| store::rec_of(d, &kind, id)) {
            merge(&kind, &before, item);
            if item["match"]["changed"] == json!([]) {
                item["on"] = json!(false);
            }
        } else if there.is_some() {
            item["on"] = json!(false);
        }
    }
    sums(d, look_at(d, &items, |d| app.names(d)), &mut read);
    read
}

/// Writes every item that is on, or none. Gives the ids by key, or what is wrong.
pub fn write(tape: &mut Tape, looked: &Looked, sample: bool) -> Result<Vec<(String, i64)>, Value> {
    let on = looked.steps.iter().map(|x| &looked.items[x.at]).filter(|i| i["bad"] != json!({}));
    let wrong: Vec<Value> = on.map(|i| json!({ "key": i["key"], "bad": i["bad"] })).collect();
    if !wrong.is_empty() {
        return Err(json!(wrong));
    }
    let mut ids: HashMap<i64, i64> = HashMap::new();
    let mut out = vec![];
    let mut put = |step: &Step| -> rusqlite::Result<()> {
        let mut body = step.body.clone();
        if let Some(real) = body["person"].as_i64().and_then(|p| ids.get(&p)) {
            body["person"] = json!(real);
        }
        let id = match step.id.map(|id| db::line(tape.c, id)).transpose()?.flatten() {
            Some(line) if line.body == body => line.id,
            Some(line) => tape.update(&line, &body).map(|_| line.id)?,
            None => tape.insert(&step.kind, &body, sample)?,
        };
        ids.insert(step.place, id);
        out.push((s(&looked.items[step.at], "key"), id));
        Ok(())
    };
    match looked.steps.iter().try_for_each(&mut put) {
        Ok(()) => Ok(out),
        Err(e) => {
            eprintln!("storage: {e}");
            Err(Value::Null)
        }
    }
}

/// `preview.save`. The draft goes with it and comes back when it is undone.
pub fn save(c: &Connection, texts: &Texts, names: impl Fn(&Data) -> Names, args: &Value) -> Rpc {
    let given = args["items"].as_array().cloned().unwrap_or_default();
    let looked = look_at(&store::load(c)?, &given, names);
    if looked.steps.is_empty() {
        return Err(user("error.nothing"));
    }
    let text = args["text"].as_str().unwrap_or_default();
    let sample = sample::is_text(texts, text);
    let mut tape = Tape::new(c);
    if let Err(wrong) = write(&mut tape, &looked, sample) {
        return if wrong.is_null() { Err(user("error.storage")) } else { Ok(json!({ "wrong": wrong })) };
    }
    let mut draft = db::setting(c, "draft")?;
    if !draft["preview"].is_object() {
        draft = json!({ "preview": { "by": "model", "left": [], "unread": [] } });
    }
    draft["text"] = json!(text);
    draft["preview"]["items"] = json!(given);
    db::put_setting(c, "draft", &draft)?;
    tape.set("draft", Value::Null)?;
    if sample {
        tape.set("tried", json!(true))?;
    }
    Ok(json!({ "n": looked.steps.len(), "undo": tape.finish()? }))
}

/// `panel.look`: what a panel says under its boxes while the person writes.
pub fn panel(app: &App, d: &Data, args: &Value) -> Rpc {
    let (kind, id) = (s(args, "kind"), args["id"].as_i64());
    let saved = match id {
        Some(id) => store::body_of(d, &kind, id),
        None => (kind == "me").then(|| to(&d.me)),
    };
    let (body, wrong) = form::look_over(&kind, d, saved, id, &args["body"]);
    let mut out = json!({ "wrong": wrong, "gross": null, "held": null, "guess": null, "counted": null, "notes": [], "change": null });
    // A name that is still missing does not stop the sums.
    let clear = |w: &Map<String, Value>| w.keys().all(|k| k == "name" || k == "title");
    if !clear(&wrong) || kind == "todo" {
        return Ok(out);
    }
    let place = id.unwrap_or(-1);
    let mut after = d.clone();
    store::apply(&mut after, &kind, place, &body);
    match kind.as_str() {
        "job" => {
            let job: Job = of(&body);
            out["gross"] = json!(calc::job_gross(&job));
            out["held"] = json!(calc::job_held(&job));
            out["guess"] = calc::job_guess(&job);
        }
        "side" => out["held"] = json!(calc::side_held(of::<Side>(&body).gross)),
        "family" => out["notes"] = json!(Vec::from_iter(claims::basic(&after, place, &app.names(&after)).1)),
        "spend" => {
            let (counted, notes) = claims::spend_view(&after, place, &app.names(&after));
            (out["counted"], out["notes"]) = (json!(counted), json!(notes));
        }
        _ => {}
    }
    out["change"] = json!(calc::change(d, &after));
    Ok(out)
}
