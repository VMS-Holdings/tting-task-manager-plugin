//! The tools that change something.
use super::args::answered;
use super::looks::{drafted, known, reviewed, texts};
use super::{done, ids, num, only, rows, tell};
use crate::app::{Cx, route};
use crate::contracts::{self, Contract};
use crate::db::one;
use crate::doc::{self, Doc};
use crate::rpc::{Out, Rpc, s};
use crate::{alerts, dates, fields, rules, works};
use serde_json::{Value, json};

fn started(out: &Value) -> Rpc {
    done("Started. Nothing is changed yet by what it finds. Read it with contracts_job and this job_id in a few seconds, until state is not `run`.", json!({ "job_id": out["job"] }))
}

/// The answer of a method that saves, or what stopped it.
fn saved(out: Value) -> Rpc {
    if out["conflict"].is_object() { Err(tell("It changed meanwhile, so nothing was saved. Read it again first.")) } else { Ok(out) }
}

/// Both ends of a term may move past each other: the one that keeps them in order goes first.
fn in_order(c: &Contract, fields: &[Value]) -> Vec<Value> {
    let mut out = fields.to_vec();
    let given = |key: &str| fields.iter().find(|f| f["key"] == key).and_then(|f| dates::parse(&s(f, "value")));
    let later = given("ends").zip(alerts::date_of(c, "starts")).is_some_and(|(new, starts)| new >= starts);
    out.sort_by_key(|f| match f["key"].as_str() {
        Some("ends") if later => 0,
        Some("starts") => 1,
        Some("ends") => 2,
        _ => 3,
    });
    out
}

fn set_fields(x: &Cx, id: i64, a: &Value) -> Out<()> {
    let c = contracts::get(x, id)?;
    // A key that is wrong stops all of it, whatever else could be saved.
    known(x, &a["fields"].as_array().into_iter().flatten().filter_map(|f| f["key"].as_str()).collect::<Vec<_>>(), &[])?;
    if !a["name"].is_null() {
        saved(route(x, "contracts.set", &json!({ "id": id, "key": "name", "value": a["name"], "was": c.name }))?)?;
    }
    for f in in_order(&c, a["fields"].as_array().map(Vec::as_slice).unwrap_or_default()) {
        let key = s(&f, "key");
        let value = s(&f, "value");
        let was = contracts::get(x, id)?.vals.get(&key).map(|v| v.value.clone()).unwrap_or_default();
        let mut ask = json!({ "id": id, "key": key, "value": value, "was": was });
        for (from, to) in [("currency", "cur"), ("n", "n"), ("unit", "unit")] {
            if !f[from].is_null() {
                ask[to] = f[from].clone();
            }
        }
        route(x, "contracts.set", &ask).and_then(saved).map_err(|e| tell(format!("`{key}`: {} Nothing was saved.", x.env.texts.t("en", &e.1, &[]))))?;
    }
    Ok(())
}

fn create(x: &Cx, a: &Value) -> Rpc {
    let register = a["register"] == true;
    let folder = match a["folder_id"].as_i64() {
        Some(id) => id,
        None => contracts::basic_folder(x)?,
    };
    let out = if s(a, "text").is_empty() {
        let out = route(x, "contracts.add", &json!({ "name": a["name"], "folder": folder }))?;
        if !register {
            x.c.execute("UPDATE contracts SET state = 'wait' WHERE id = ?1", [num(&out, "id")])?;
        }
        out
    } else {
        let title = if s(a, "title").is_empty() { s(a, "name") } else { s(a, "title") };
        route(x, "contracts.write", &json!({ "name": a["name"], "folder": folder, "title": title, "body": a["text"], "check": !register }))?
    };
    let id = num(&out, "id");
    if !a["type_id"].is_null() {
        route(x, "contracts.type", &json!({ "ids": [id], "to": a["type_id"] }))?;
    }
    set_fields(x, id, &json!({ "fields": a["fields"] }))?;
    done(
        match (register, out["job"].is_null()) {
            (true, true) => "Added and registered.",
            (true, false) => "Added. Its words are being read: it is registered after that, or waits for the user to check it when they could not be read.",
            _ => "Added. It waits for the user to check it: until then no alerts come for it.",
        },
        json!({ "contract_id": id, "job_id": out["job"] }),
    )
}

/// What `reread` or `sort_all` found, for the contracts asked for.
pub fn proposed(x: &Cx, action: &str, a: &Value) -> Out<Vec<Value>> {
    let job = route(x, "jobs.get", &json!({ "id": a["job_id"] }))?;
    let mark = if action == "apply_sort" { "to" } else { "key" };
    let mut found: Vec<Value> = rows(&job["result"]).filter(|r| !r[mark].is_null() && !r["contract"].is_null()).cloned().collect();
    if !a["contract_ids"].is_null() {
        let picked = ids(a, "contract_ids");
        found.retain(|r| picked.contains(&num(r, "contract")));
    }
    if job["state"] != "ok" || found.is_empty() {
        return Err(tell("This job has nothing to put in. Read it with contracts_job first."));
    }
    Ok(found)
}

pub struct Settled {
    pub name: String,
    pub way: String,
    pub ends: String,
    pub new_end: String,
    pub item: Value,
}

/// What each item would do to its contract as it is now.
pub fn settling(x: &Cx, a: &Value) -> Out<Vec<Settled>> {
    let items = a["items"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut out: Vec<Settled> = vec![];
    for i in items {
        let w = works::get(x, num(i, "id")).map_err(|_| tell(format!("Nothing waits under id {}. Take ids from contracts_renewals.", i["id"])))?;
        let c = contracts::get(x, w.contract)?;
        if w.state != "wait" {
            return Err(tell(format!("{} was settled already. Nothing was done.", c.name)));
        }
        let ends = c.vals.get("ends").map(|v| v.value.clone()).unwrap_or_default();
        let way = s(i, "way");
        let new_end = match (way.as_str(), s(i, "new_end")) {
            ("renew", day) if !day.is_empty() => day,
            ("renew", _) => works::suggest(x, &c)?.map(dates::iso).ok_or_else(|| tell(format!("The next end of {} cannot be worked out. Ask the user for `new_end`.", c.name)))?,
            ("end" | "other", _) => String::new(),
            _ => return Err(tell("`way` must be renew, end or other")),
        };
        if way == "renew" && dates::parse(&new_end).is_none_or(|new| dates::parse(&ends).is_some_and(|old| new <= old)) {
            return Err(tell(format!("`new_end` of {} must be a day after {ends}, as YYYY-MM-DD.", c.name)));
        }
        if out.iter().any(|o| o.item["id"] == i["id"]) {
            return Err(tell("The same id is there twice."));
        }
        let item = json!({ "id": w.id, "way": way, "new_end": new_end, "title": s(i, "title"), "body": s(i, "body"), "was_end": ends });
        out.push(Settled { name: c.name, way, ends, new_end, item });
    }
    Ok(out)
}

/// The place of some words that stand in one block, counted as the screen counts them.
fn spot(doc: &Doc, old: &str, block: Option<i64>) -> Out<Value> {
    let long = |t: &str| t.encode_utf16().count();
    let at = |i: usize, from: usize, to: usize| json!([{ "block": i, "from": from, "to": to }]);
    if old.is_empty() {
        let i = block.and_then(|b| usize::try_from(b).ok()).filter(|b| *b < doc.b.len()).ok_or_else(|| tell("Give `old`, or the `block` after which the clause goes."))?;
        let end = long(&doc.b[i].text());
        return Ok(at(i, end, end));
    }
    let mut found = doc.b.iter().enumerate().filter_map(|(i, b)| {
        let text = b.text();
        let from = long(&text[..text.find(old)?]);
        Some((i, from))
    });
    let first = match block {
        Some(b) => found.find(|(i, _)| i64::try_from(*i) == Ok(b)),
        None => found.next(),
    };
    let (i, from) = first.ok_or_else(|| tell("`old` does not stand in the text word for word within one block. Read it with the `text` of contracts_reviews and copy it exactly."))?;
    Ok(at(i, from, from + long(old)))
}

fn review_of(x: &Cx, issue: i64) -> Out<i64> {
    one(x.c, "SELECT review FROM issues WHERE id = ?1", [issue], |r| r.get(0))?.ok_or_else(|| tell(format!("No issue {issue}.")))
}


/// An answer of a method, once it was not stopped by a change meanwhile.
fn ok(x: &Cx, method: &str, args: &Value, said: &str) -> Rpc {
    done(said, saved(route(x, method, args)?)?)
}

/// Does the same for each id. When one of them fails nothing is kept.
fn each(x: &Cx, method: &str, all: &[i64]) -> Rpc {
    for id in all {
        route(x, method, &json!({ "id": id }))?;
    }
    done(format!("{} deleted.", all.len()), json!({ "ids": all }))
}

/// Something to change has to be there.
fn some_of(a: &Value, keys: &[&str]) -> Out<()> {
    if keys.iter().all(|k| a[*k].is_null()) { Err(tell(format!("Give at least one of: {}. Nothing was done.", keys.join(", ")))) } else { Ok(()) }
}

/// Every id of `given` is one of `there`.
fn all_in(given: &[i64], there: &[Value], what: &str) -> Out<()> {
    match given.iter().find(|id| !there.iter().any(|t| t["id"] == **id)) {
        Some(id) => Err(tell(format!("No {what} {id} here. Nothing was done."))),
        None => Ok(()),
    }
}

fn contract(x: &Cx, action: &str, a: &Value) -> Rpc {
    let ids = ids(a, "contract_ids");
    match action {
        "create" => create(x, a),
        "set_fields" => {
            some_of(a, &["name", "fields"])?;
            set_fields(x, num(a, "contract_id"), a)?;
            done("Saved.", json!({ "contract_id": a["contract_id"] }))
        }
        "register" => {
            for id in &ids {
                route(x, "contracts.confirm", &json!({ "id": id }))?;
            }
            done(format!("{} registered.", ids.len()), json!({ "contract_ids": ids }))
        }
        "move" => ok(x, "contracts.move", &json!({ "ids": ids, "to": a["folder_id"] }), "Moved."),
        "set_type" => ok(x, "contracts.type", &json!({ "ids": ids, "to": a["type_id"] }), "Saved."),
        "reread" => {
            known(x, &texts(a, "keys"), &[])?;
            started(&route(x, "read.start", &json!({ "ids": ids, "keys": a["keys"] }))?)
        }
        "sort_all" => started(&route(x, "sort.start", &json!({ "what": a["sort_by"] }))?),
        "delete" => {
            let out = route(x, "contracts.delete", &json!({ "ids": ids }))?;
            done(format!("{} deleted.", out["n"]), json!({ "ids": ids }))
        }
        _ => {
            let found = json!(proposed(x, action, a)?);
            let (method, args) = if action == "apply_sort" { ("sort.apply", json!({ "what": a["sort_by"], "rows": found })) } else { ("read.apply", json!({ "rows": found })) };
            let out = route(x, method, &args)?;
            done(format!("{} changed, {} left out because they changed meanwhile.", out["n"], num(&out, "skipped")), out)
        }
    }
}

fn file(x: &Cx, action: &str, a: &Value) -> Rpc {
    let ids = ids(a, "file_ids");
    match action {
        "add_text" => ok(x, "files.write", &json!({ "contract": a["contract_id"], "title": a["title"], "label": s(a, "label"), "body": a["text"] }), "Added to the contract."),
        "set_text" => ok(x, "files.text", &json!({ "id": a["file_id"], "text": a["text"] }), "The file has text now."),
        "change" => {
            some_of(a, &["title", "label"])?;
            let mut ask = only(a, &["title", "label"]);
            ask["id"] = a["file_id"].clone();
            ok(x, "files.set", &ask, "Saved.")
        }
        "order" => {
            let c = route(x, "contracts.get", &json!({ "id": a["contract_id"] }))?;
            all_in(&ids, c["files"].as_array().map(Vec::as_slice).unwrap_or_default(), "file")?;
            ok(x, "files.order", &json!({ "contract": a["contract_id"], "ids": ids }), "Saved.")
        }
        _ => each(x, "files.delete", &ids),
    }
}

fn import(x: &Cx, a: &Value) -> Rpc {
    let out = route(x, "imports.retry", &json!({ "id": a["import_id"], "file": a["import_file_id"] }))?;
    if out["n"] == 0 {
        return Err(tell("There is nothing to read again under these ids."));
    }
    done("Being read again. See contracts_imports in a few seconds.", json!({ "import_id": a["import_id"] }))
}

fn set_guide(x: &Cx, what: &str, a: &Value) -> Rpc {
    let now = route(x, "guides.get", &json!({ "what": what }))?;
    ok(x, "guides.set", &json!({ "what": what, "text": a["text"], "was": now["text"] }), "The guide is saved.")
}

fn try_guide(x: &Cx, what: &str, a: &Value) -> Rpc {
    started(&route(x, "guides.try", &json!({ "what": what, "text": a["text"], "contract": a["contract_id"] }))?)
}

fn folder(x: &Cx, action: &str, a: &Value) -> Rpc {
    match action {
        "add" => ok(x, "folders.add", &json!({ "name": a["name"], "parent": a["folder_id"] }), "Folder added."),
        "rename" => ok(x, "folders.set", &json!({ "id": a["folder_id"], "name": a["name"] }), "Saved."),
        "set_guide" => set_guide(x, "folder", a),
        "try_guide" => try_guide(x, "folder", a),
        _ => each(x, "folders.delete", &ids(a, "folder_ids")),
    }
}

fn type_(x: &Cx, action: &str, a: &Value) -> Rpc {
    let ids = ids(a, "type_ids");
    match action {
        "add" => ok(x, "types.add", &json!({ "name": a["name"] }), "Type added."),
        "rename" => ok(x, "types.set", &json!({ "id": a["type_id"], "name": a["name"] }), "Saved."),
        "order" => {
            all_in(&ids, &fields::types(x)?, "type")?;
            ok(x, "types.order", &json!({ "ids": ids }), "Saved.")
        }
        "set_guide" => set_guide(x, "type", a),
        "try_guide" => try_guide(x, "type", a),
        _ => each(x, "types.delete", &ids),
    }
}

/// Only fields that were added have a place of their own and can be deleted.
fn added(x: &Cx, a: &Value) -> Out<()> {
    known(x, &texts(a, "keys"), &[])?;
    match texts(a, "keys").iter().find(|k| fields::BASIC.iter().any(|b| b.0 == **k)) {
        Some(k) => Err(tell(format!("`{k}` is a basic field. Nothing was done."))),
        None => Ok(()),
    }
}

fn field(x: &Cx, action: &str, a: &Value) -> Rpc {
    match action {
        "add" => {
            let (scope, scope_id) = match (a["folder_id"].as_i64(), a["type_id"].as_i64()) {
                (Some(_), Some(_)) => return Err(tell("Give `folder_id` or `type_id`, not both.")),
                (Some(id), _) => ("folder", Some(id)),
                (_, Some(id)) => ("type", Some(id)),
                _ => ("all", None),
            };
            let by = if a["filled_by"] == "ai" { "ai" } else { "me" };
            ok(x, "fields.add", &json!({ "name": a["name"], "kind": a["kind"], "by": by, "about": s(a, "about"), "scope": scope, "scope_id": scope_id, "options": choices(a)? }), "Field added.")
        }
        "change" => {
            some_of(a, &["name", "about", "choices"])?;
            let field = fields::all(x)?.into_iter().find(|f| f.key == s(a, "key") && !f.basic).ok_or_else(|| tell("No added field with this `key`."))?;
            if !a["choices"].is_null() && field.kind != "choice" {
                return Err(tell("Only a field of the kind `choice` has `choices`. Nothing was saved."));
            }
            let options = match a["choices"].as_array() {
                Some(new) => {
                    if let Some(o) = new.iter().find(|o| !o["old"].is_null() && !field.options.contains(&s(o, "old"))) {
                        return Err(tell(format!("The field has no choice {}. Nothing was saved.", o["old"])));
                    }
                    new.iter().map(|o| json!({ "old": s(o, "old"), "name": s(o, "name") })).collect()
                }
                None => field.options.iter().map(|o| json!({ "old": o, "name": o })).collect::<Vec<_>>(),
            };
            let or = |k: &str, now: &str| if a[k].is_null() { now.to_string() } else { s(a, k) };
            let mut ask = json!({ "key": field.key, "name": or("name", &field.name), "about": or("about", &field.about), "options": options, "look": true });
            let used = num(&route(x, "fields.set", &ask)?, "used");
            if used > 0 {
                return Err(tell(format!("{used} contracts use a choice you dropped. Rename it with `old`, or let the user drop it on the settings screen. Nothing was saved.")));
            }
            ask["look"] = json!(false);
            ok(x, "fields.set", &ask, "Saved.")
        }
        "order" => {
            added(x, a)?;
            ok(x, "fields.order", &json!({ "keys": a["keys"] }), "Saved.")
        }
        "suggest" => started(&route(x, "fields.suggest", &json!({ "contract": a["contract_id"] }))?),
        "try" => started(&route(x, "fields.try", &json!({ "contract": a["contract_id"], "name": a["name"], "kind": a["kind"], "about": s(a, "about"), "options": choices(a)? }))?),
        "fill" => started(&route(x, "fields.fill", &json!({ "key": a["key"] }))?),
        _ => {
            added(x, a)?;
            let keys: std::collections::BTreeSet<&str> = texts(a, "keys").into_iter().collect();
            for key in &keys {
                route(x, "fields.delete", &json!({ "key": key }))?;
            }
            done(format!("{} deleted.", keys.len()), json!({ "keys": keys }))
        }
    }
}

/// `options` go with a choice field and with nothing else.
fn choices(a: &Value) -> Out<Vec<&str>> {
    if (a["kind"] == "choice") == a["options"].is_null() {
        return Err(tell("Give `options` for the kind `choice`, and for no other. Nothing was done."));
    }
    Ok(texts(a, "options"))
}

/// The plan of an alert or a rule as it is, with what was given in its place.
fn planned(old: Value, a: &Value, given: &[(&str, &str)]) -> Value {
    let mut plan = old;
    for (from, to) in given.iter().filter(|(from, _)| !a[*from].is_null()) {
        plan[*to] = a[*from].clone();
    }
    plan
}

const OF_BEFORE: [&str; 4] = ["key", "points", "folder_id", "type_id"];
const OF_REGULAR: [&str; 8] = ["key", "every", "day", "time", "within", "tell_none", "folder_id", "type_id"];
const OF_EVENT: [&str; 3] = ["name", "date", "points"];

fn save_alert(x: &Cx, a: &Value) -> Rpc {
    let id = a["id"].as_i64();
    let old = alerts::list(x)?.into_iter().find(|r| Some(r.id) == id);
    if id.is_some() && old.is_none() {
        return Err(tell("No alert with this `id`."));
    }
    let kind = old.as_ref().map_or_else(|| s(a, "alert_kind"), |o| o.kind.clone());
    let takes: &[&str] = match kind.as_str() {
        "before" => &OF_BEFORE,
        "regular" => &OF_REGULAR,
        _ => &OF_EVENT,
    };
    if let Some(k) = a.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()).map(|(k, _)| k.as_str()).find(|k| !["action", "id", "alert_kind"].contains(k) && !takes.contains(k)) {
        return Err(tell(format!("An alert of the kind `{kind}` does not take `{k}`. It takes: {}. Nothing was done.", takes.join(", "))));
    }
    if id.is_some() {
        some_of(a, takes)?;
    }
    let start = old.as_ref().map(|o| o.plan.clone()).unwrap_or_else(|| {
        json!({ "folder": null, "type": null, "filter": null, "key": "ends", "every": "week", "day": 1, "time": "09:00", "within": 90, "empty": true, "points": [{ "n": 7, "side": "before", "time": "09:00" }] })
    });
    let mut plan = planned(
        start,
        a,
        &[("folder_id", "folder"), ("type_id", "type"), ("key", "key"), ("points", "points"), ("every", "every"), ("day", "day"), ("time", "time"), ("within", "within"), ("tell_none", "empty"), ("name", "name"), ("date", "date")],
    );
    for p in plan["points"].as_array_mut().into_iter().flatten().filter(|p| p["time"].is_null()) {
        p["time"] = json!("09:00");
    }
    let look = route(x, "alerts.preview", &json!({ "kind": kind, "plan": plan }))?;
    let out = saved(route(x, "alerts.save", &json!({ "id": id, "kind": kind, "plan": plan, "was": old.map(|o| o.plan) }))?)?;
    done("Saved. It shows on this computer while the app is open.", json!({ "id": out["id"], "next": look["next"], "contracts": look["count"], "points_gone_by": look["past"] }))
}

fn alert(x: &Cx, action: &str, a: &Value) -> Rpc {
    match action {
        "add" | "change" => save_alert(x, a),
        "turn" => ok(x, "alerts.toggle", &json!({ "id": a["id"], "active": a["on"] }), "Saved."),
        "test" => ok(x, "alerts.test", &json!({ "id": a["id"] }), "Sent as a test."),
        _ => each(x, "alerts.delete", &ids(a, "ids")),
    }
}

fn save_rule(x: &Cx, a: &Value) -> Rpc {
    const GIVEN: [(&str, &str); 8] = [("name", "name"), ("rule_kind", "kind"), ("key", "key"), ("days", "n"), ("side", "side"), ("about", "about"), ("folder_id", "folder"), ("type_id", "type")];
    let old = a["id"].as_i64().map(|id| rules::get(x, id)).transpose()?.map(|r| r.json());
    if old.is_some() {
        some_of(a, &GIVEN.map(|g| g.0))?;
    }
    let start = old.clone().unwrap_or_else(|| json!({ "name": "", "active": true, "kind": "renew", "folder": null, "type": null, "filter": null, "key": "due", "n": 30, "side": "before", "about": "", "auto": false }));
    let mut rule = planned(start, a, &GIVEN);
    if rule["kind"] == "do" && rule["key"] == "due" {
        rule["key"] = json!("ends");
    }
    let coming = route(x, "rules.preview", &rule)?;
    rule["was"] = json!(old);
    let mut out = saved(route(x, "rules.save", &rule)?)?;
    out["next_90_days"] = coming["count"].clone();
    done("Saved.", out)
}

fn rule(x: &Cx, action: &str, a: &Value) -> Rpc {
    let id = num(a, "id");
    match action {
        "add" | "change" => save_rule(x, a),
        "turn" => {
            if a["on"] == true && rules::get(x, id)?.plan["auto"] == true {
                return Err(tell("This rule writes down renewals by itself. Use `auto_on`, which asks the user, and it is turned on too."));
            }
            ok(x, "rules.toggle", &json!({ "id": id, "active": a["on"] }), "Saved.")
        }
        "bring" => {
            let out = route(x, "rules.bring", &json!({ "id": id }))?;
            done(format!("{} came up. They are in contracts_renewals.", out["n"]), out)
        }
        "delete" => each(x, "rules.delete", &ids(a, "ids")),
        _ => {
            let on = action == "auto_on";
            let mut rule = rules::get(x, id)?.json();
            if on && rule["kind"] != "renew" {
                return Err(tell("Only a rule of the kind `renew` can do this."));
            }
            rule["auto"] = json!(on);
            rule["active"] = json!(on || rule["active"] == true);
            ok(x, "rules.save", &rule, "Saved.")
        }
    }
}

fn renewal(x: &Cx, action: &str, a: &Value) -> Rpc {
    match action {
        "make" => ok(x, "works.make", &json!({ "contract": a["contract_id"] }), "It waits to be settled."),
        "opinion" => started(&route(x, "works.opinion", a)?),
        _ => {
            let items: Vec<Value> = settling(x, a)?.into_iter().map(|s| s.item).collect();
            let out = route(x, "works.settle", &json!({ "items": items }))?;
            done(format!("{} settled in the records. Nobody was told.", out["n"]), out)
        }
    }
}

fn start_review(x: &Cx, a: &Value) -> Rpc {
    let given = |k: &str| !a[k].is_null();
    let ask = match (given("contract_id"), given("draft_id"), given("text")) {
        (true, false, false) if !given("name") => json!({ "contract": a["contract_id"], "file": a["file_id"] }),
        (false, true, false) if !given("name") && !given("file_id") => json!({ "draft": a["draft_id"] }),
        (false, false, true) if given("name") && !given("file_id") => only(a, &["name", "text"]),
        _ => return Err(tell("Give one of: `contract_id` (and `file_id` for one of its files), `draft_id`, or `name` and `text`. Nothing was done.")),
    };
    let id = num(&route(x, "reviews.start", &ask)?, "id");
    done("Started. Ask the user which side they are on before you answer for them.", reviewed(x, id)?)
}

/// Where the review stands after a decision.
fn next(x: &Cx, id: i64, said: &str) -> Rpc {
    let r = reviewed(x, id)?;
    let open: Vec<Value> = r["issues"].as_array().into_iter().flatten().filter(|i| i["state"] == "open").map(|i| only(i, &["id", "risk", "title"])).collect();
    done(said, json!({ "id": id, "step": r["step"], "open_issues": open }))
}

/// Writes one block anew and leaves its look and the rest of the text as they are.
fn set_block(x: &Cx, id: i64, a: &Value) -> Rpc {
    let now = route(x, "reviews.get", &json!({ "id": id }))?;
    let mut doc = Doc::from(&now["doc"]);
    let block = usize::try_from(num(a, "block")).ok().and_then(|n| doc.b.get_mut(n)).ok_or_else(|| tell("No block with this number. Read the `text` of contracts_reviews. Nothing was done."))?;
    let text = s(a, "text");
    if text.is_empty() || text.contains('\n') || block.t == "table" || block.t == "hr" {
        return Err(tell("A block is one paragraph with words in it, and a table is changed on the screen only. Nothing was done."));
    }
    block.s = doc::Block::new(&block.t, &text).s;
    saved(route(x, "reviews.doc", &json!({ "id": id, "doc": doc.json(), "was": now["rev"] }))?)?;
    next(x, id, "The block is written anew.")
}

fn review(x: &Cx, action: &str, a: &Value) -> Rpc {
    let id = num(a, "id");
    match action {
        "start" => start_review(x, a),
        "rename" => {
            if let Some(n) = a["version"].as_i64() {
                route(x, "reviews.version", &json!({ "id": id, "n": n }))?;
            }
            ok(x, "reviews.rename", &json!({ "id": id, "name": a["name"], "n": a["version"] }), "Saved.")
        }
        "set_parties" => {
            route(x, "reviews.set", &json!({ "id": id, "parties": a["parties"] }))?;
            done("Saved.", reviewed(x, id)?)
        }
        "answer" => {
            if a["step"] == "topics" {
                let r = route(x, "reviews.get", &json!({ "id": id }))?;
                let there: Vec<&str> = r["topic_options"].as_array().into_iter().flatten().filter_map(|o| o["value"].as_str()).collect();
                if !a["value"].is_array() || texts(a, "value").iter().any(|t| !there.contains(t)) {
                    return Err(tell(format!("`value` must be a list out of: {}. Nothing was done.", there.join(", "))));
                }
            } else if !a["value"].is_string() {
                return Err(tell("`value` must be a text for this step. Nothing was done."));
            }
            route(x, "reviews.answer", &json!({ "id": id, "step": a["step"], "value": a["value"] }))?;
            next(x, id, "Answered.")
        }
        "run" => started(&route(x, "reviews.run", &json!({ "id": id }))?),
        "set_block" => set_block(x, id, a),
        "check" => started(&route(x, "reviews.check", &json!({ "id": id }))?),
        "save_version" => ok(x, "reviews.save", &json!({ "id": id, "name": a["name"], "who": s(a, "who"), "memo": s(a, "memo") }), "Kept as a new version."),
        "new_version" => {
            let who = if a["who"].is_null() { "them".into() } else { s(a, "who") };
            ok(x, "reviews.new", &json!({ "id": id, "name": a["name"], "text": a["text"], "who": who, "memo": s(a, "memo") }), "Put in as a new version.")
        }
        "set_status" => {
            route(x, "reviews.set", &json!({ "id": id, "status": a["status_to"] }))?;
            done("Saved.", json!({ "id": id }))
        }
        "keep" => ok(x, "reviews.keep", &json!({ "id": id }), "Kept among the contracts."),
        "delete" => each(x, "reviews.delete", &ids(a, "ids")),
        _ => {
            let mut ask = json!({ "id": id });
            if !a["step"].is_null() {
                ask["step"] = a["step"].clone();
            }
            route(x, "reviews.restart", &ask)?;
            next(x, id, "Started over.")
        }
    }
}

fn issue(x: &Cx, action: &str, a: &Value) -> Rpc {
    let issue = num(a, "issue_id");
    match action {
        "add" => {
            let id = num(a, "id");
            let doc = Doc::from(&route(x, "reviews.get", &json!({ "id": id }))?["doc"]);
            let old = s(a, "old");
            let at = spot(&doc, &old, a["block"].as_i64())?;
            ok(x, "issues.add", &json!({ "review": id, "risk": a["risk"], "title": a["title"], "problem": a["problem"], "old": old, "new": a["new"], "at": at }), "Issue added.")
        }
        "confirm" => {
            let mut ask = only(a, &["choice"]);
            ask["id"] = json!(issue);
            if !a["block"].is_null() {
                ask["here"] = json!({ "block": a["block"] });
            }
            if route(x, "issues.confirm", &ask)?["lost"] == true {
                return Err(tell("Its words are not in the text any more, so nothing was changed. Give the `block` after which to put the wording, or skip the issue."));
            }
            next(x, review_of(x, issue)?, "The wording is in the text.")
        }
        "skip" => {
            route(x, "issues.skip", &json!({ "id": issue }))?;
            next(x, review_of(x, issue)?, "Left as it is.")
        }
        "reopen" => {
            route(x, "issues.reopen", &json!({ "id": issue }))?;
            next(x, review_of(x, issue)?, "Taken back.")
        }
        "set_wording" => {
            let mut ask = only(a, &["new", "choice"]);
            ask["id"] = json!(issue);
            route(x, "issues.word", &ask)?;
            done("The suggestion is changed. It is not in the text until the issue is confirmed.", json!({ "issue_id": issue }))
        }
        "reword" => {
            let mut ask = only(a, &["choice"]);
            ask["id"] = json!(issue);
            ask["say"] = a["text"].clone();
            started(&route(x, "issues.reword", &ask)?)
        }
        _ => {
            some_of(a, &["reason", "comment"])?;
            route(x, "issues.note", &json!({ "id": issue, "reason": a["reason"], "comment": a["comment"] }))?;
            done("Noted.", json!({ "issue_id": issue }))
        }
    }
}

fn fill(x: &Cx, id: i64, answers: &Value) -> Out<()> {
    let now = route(x, "drafts.get", &json!({ "id": id }))?;
    if s(&now, "form").is_empty() {
        return Err(tell("This draft has no form and so no questions. Change its text with `write`."));
    }
    let questions: Vec<&Value> = now["groups"].as_array().into_iter().flatten().flat_map(|g| g["fields"].as_array().into_iter().flatten()).collect();
    answered(&questions, answers)?;
    let out = saved(route(x, "drafts.fill", &json!({ "id": id, "answers": answers, "was": now["rev"] }))?)?;
    if out["free"] == true {
        return Err(tell("The user changed this draft by hand, and answers would undo that. Change the text with `write`, or go back to the form with `reset`."));
    }
    Ok(())
}

fn draft(x: &Cx, action: &str, a: &Value) -> Rpc {
    let id = num(a, "id");
    match action {
        "start" => {
            let id = num(&route(x, "drafts.start", &only(a, &["form", "title"]))?, "id");
            if !a["answers"].is_null() {
                fill(x, id, &a["answers"])?;
            }
            done("Started.", drafted(x, id, 0)?)
        }
        "fill" => {
            fill(x, id, &a["answers"])?;
            done("Filled in.", drafted(x, id, 0)?)
        }
        "write" => {
            let doc = doc::plain(a["text"].as_str().unwrap_or_default());
            let new = a["id"].is_null();
            let first = doc.b.first().map(|b| b.text().chars().take(50).collect()).unwrap_or_default();
            let id = if new { num(&route(x, "drafts.start", &json!({ "title": if a["title"].is_null() { first } else { s(a, "title") } }))?, "id") } else { id };
            let now = route(x, "drafts.get", &json!({ "id": id }))?;
            let mut ask = if new { json!({}) } else { only(a, &["title"]) };
            (ask["id"], ask["doc"], ask["was"]) = (json!(id), doc.json(), now["rev"].clone());
            let out = saved(route(x, "drafts.set", &ask)?)?;
            done("Saved as a draft.", json!({ "id": id, "gaps": out["gaps"] }))
        }
        "take_chat" => ok(x, "drafts.start", &json!({ "chat": a["chat_id"], "title": s(a, "title") }), "Kept as a draft."),
        "rename" => {
            let now = route(x, "drafts.get", &json!({ "id": id }))?;
            saved(route(x, "drafts.set", &json!({ "id": id, "title": a["title"], "was": now["rev"] }))?)?;
            done("Saved.", json!({ "id": id }))
        }
        "delete" => each(x, "drafts.delete", &ids(a, "ids")),
        _ => ok(x, &format!("drafts.{action}"), &json!({ "id": id }), "Done."),
    }
}

fn export(x: &Cx, what: &str, a: &Value, outside: bool) -> Rpc {
    let format = if a["format"] == "txt" { "txt" } else { "docx" };
    let made = match what {
        "files" => route(x, "files.save", &json!({ "ids": ids(a, "file_ids") }))?,
        "review" => {
            let mut ask = json!({ "id": a["id"], "as": format });
            if !a["version"].is_null() {
                ask["n"] = a["version"].clone();
            }
            route(x, "reviews.export", &ask)?
        }
        _ => route(x, "drafts.export", &json!({ "id": a["id"], "as": format }))?,
    };
    let files: Vec<&str> = made["files"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if outside {
        let paths: Vec<String> = files.iter().map(|f| x.env.data.join(f).display().to_string()).collect();
        return done(format!("{} files made.", files.len()), json!({ "paths": paths }));
    }
    let names: Vec<&str> = files.iter().map(|f| f.rsplit('/').next().unwrap_or(f)).collect();
    Ok(json!({ "summary": format!("{} files saved in Downloads.", files.len()), "files": files, "result": { "names": names } }))
}

pub fn act(x: &Cx, tool: &str, action: &str, a: &Value, outside: bool) -> Rpc {
    match tool {
        "edit" => contract(x, action, a),
        "edit_file" => file(x, action, a),
        "edit_import" => import(x, a),
        "edit_folder" => folder(x, action, a),
        "edit_type" => type_(x, action, a),
        "edit_field" => field(x, action, a),
        "edit_alert" => alert(x, action, a),
        "edit_rule" => rule(x, action, a),
        "edit_renewal" => renewal(x, action, a),
        "edit_review" => review(x, action, a),
        "edit_issue" => issue(x, action, a),
        "edit_draft" => draft(x, action, a),
        "edit_chat" => each(x, "chats.delete", &ids(a, "ids")),
        "edit_settings" => {
            some_of(a, &["currency", "country"])?;
            let out = route(x, "settings.set", a)?;
            done("Saved.", only(&out, &["currency", "country"]))
        }
        "edit_job" => {
            let out = route(x, "jobs.stop", &json!({ "id": a["job_id"] }))?;
            done(if out["state"] == "stop" { "Stopped." } else { "It was over already." }, only(&out, &["id", "state"]))
        }
        "export" => export(x, action, a, outside),
        _ if action == "clear" => ok(x, "sample.clear", &json!({}), "The sample is gone."),
        _ => ok(x, "sample.load", &json!({}), "Added. All of it is made up."),
    }
}
