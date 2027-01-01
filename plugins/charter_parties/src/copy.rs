//! Terms taken from one charter for another: copies, templates, and what a template fills in.
use crate::doc::{rows, text, whole};
use crate::period::take_back;
use crate::save::By;
use crate::store::{self, New, Rec};
use crate::view::{self, draft, first_status};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};

fn each(doc: &mut Value, list: &str, mut change: impl FnMut(&mut Value)) {
    doc[list].as_array_mut().into_iter().flatten().for_each(&mut change);
}

fn empty(v: &mut Value, keys: &[&str]) {
    for k in keys.iter().filter(|k| !v[**k].is_null()).copied().collect::<Vec<_>>() {
        v[k] = Value::Null;
    }
}

/// The terms without what happened since.
pub fn terms(r: &Rec, coa: Option<&Value>) -> Value {
    let mut doc = r.doc.clone();
    doc["voyage"] = json!("");
    if r.kind == "tc" {
        let used: Vec<String> = rows(&doc, "extensions").iter().filter(|x| x["state"] == "used").map(|x| text(x, "id").to_string()).collect();
        for id in used.iter().rev() {
            if let Ok(before) = take_back(&doc, id) {
                doc = before;
            }
        }
        for port in ["delivery", "redelivery"] {
            doc[port]["act"] = Value::Null;
        }
        each(&mut doc, "notices", |n| {
            n["sent"] = Value::Null;
            if !n["days"].is_null() {
                n["date"] = Value::Null;
            }
        });
        for list in ["extensions", "purchases"] {
            each(&mut doc, list, |x| {
                x["state"] = json!("open");
                x["told"] = Value::Null;
            });
        }
    } else if doc["use_coa"] == true && let Some(coa) = coa {
        doc["freight"] = coa["freight"].clone();
        doc["use_coa"] = json!(false);
    }
    doc
}

/// The terms without dates, for the next charter of the same kind.
fn timeless(r: &Rec, coa: Option<&Value>) -> Value {
    let mut doc = terms(r, coa);
    empty(&mut doc, &["cp_date"]);
    doc["source"] = json!("");
    empty(&mut doc["laycan"], &["from", "to", "narrow_from", "narrow_to"]);
    doc["laycan"]["firm"] = json!(false);
    each(&mut doc, "comms", |x| empty(x, &["from", "to"]));
    match r.kind.as_str() {
        "tc" => {
            for port in ["delivery", "redelivery"] {
                empty(&mut doc[port], &["est", "proj"]);
            }
            empty(&mut doc["period"], &["first", "last"]);
            for key in ["first_lock", "last_lock"] {
                doc["period"][key] = json!(false);
            }
            each(&mut doc, "hire", |x| {
                empty(x, &["from", "to"]);
                x["own_from"] = json!(false);
                x["own_to"] = json!(false);
            });
            each(&mut doc, "extras", |x| {
                empty(x, &["from", "to"]);
                if text(x, "on").starts_with(|c: char| c.is_ascii_digit()) {
                    x["on"] = json!("first");
                }
            });
            each(&mut doc, "notices", |x| empty(x, &["date"]));
            each(&mut doc, "extensions", |x| {
                empty(x, &["start", "end", "deadline"]);
                x["own_start"] = json!(false);
                x["own_end"] = json!(false);
            });
            each(&mut doc, "purchases", |x| empty(x, &["deadline", "price_date"]));
        }
        "coa" => empty(&mut doc, &["start", "end"]),
        _ => {}
    }
    doc
}

/// The other side of the same terms: another counterparty and other brokers, and notices go the other way.
fn turned(doc: &mut Value) {
    doc["party"] = json!("");
    if let Some(all) = doc["comms"].as_array_mut() {
        all.retain(|x| x["address"] == true);
    }
    each(doc, "notices", |x| x["send"] = json!(x["send"] != true));
}

pub fn copy(c: &Connection, id: i64, other: bool) -> Rpc {
    let r = store::need(c, id)?;
    let coa = r.coa.map_or(Ok(None), |id| store::get(c, id))?;
    let mut doc = terms(&r, coa.as_ref().map(|x| &x.doc));
    let mut side = r.side.as_str();
    if other {
        turned(&mut doc);
        side = if side == "in" { "out" } else { "in" };
    }
    Ok(draft(&store::settings(c)?, &r.kind, side, &doc, None))
}

pub fn new(c: &Connection, kind: &str, side: &str, template: Option<i64>) -> Rpc {
    let settings = store::settings(c)?;
    let doc = match template {
        Some(id) => {
            let r = store::get(c, id)?.filter(|r| r.template.is_some() && r.kind == kind).ok_or_else(|| user("error.template_gone"))?;
            whole(kind, &r.doc, &mut vec![])
        }
        None => view::blank(&settings, kind),
    };
    Ok(draft(&settings, kind, side, &doc, None))
}

// ---------- templates ----------
fn name(text: &str) -> Out<String> {
    let name: String = text.trim().chars().filter(|c| !c.is_control()).take(crate::doc::NAME).collect();
    if name.is_empty() { Err(user("error.name")) } else { Ok(name) }
}

pub fn templates(c: &Connection, kind: &str) -> Rpc {
    let ids = db::all(c, "SELECT id FROM contracts WHERE template IS NOT NULL AND (?1 = '' OR kind = ?1) ORDER BY template COLLATE NOCASE, id", [kind], |r| r.get::<_, i64>(0))?;
    let mut out = vec![];
    for id in ids {
        let r = store::need(c, id)?;
        let mut words = vec![view::title(&r.kind, &r.doc)];
        if r.kind != "tc" {
            words.push(["load", "dis"].iter().map(|w| crate::cargo::port(&r.doc, w)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", "));
        }
        words.push(text(&r.doc, "party").to_string());
        out.push(json!({ "id": id, "name": r.template, "kind": r.kind, "side": r.side, "sub": words.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" · ") }));
    }
    Ok(json!({ "rows": out }))
}

pub fn save_template(c: &Connection, args: &Value, by: &By) -> Rpc {
    let name = name(args["name"].as_str().unwrap_or_default())?;
    if let Some(id) = args["template"].as_i64() {
        let r = store::get(c, id)?.filter(|r| r.template.is_some()).ok_or_else(|| user("error.template_gone"))?;
        let undo = json!({ "method": "template.save", "args": { "template": id, "name": r.template } });
        store::update(c, &Rec { template: Some(name.clone()), ..r })?;
        return Ok(json!({ "id": id, "name": name, "undo": undo }));
    }
    let r = store::need(c, args["id"].as_i64().unwrap_or(0))?;
    let coa = r.coa.map_or(Ok(None), |id| store::get(c, id))?;
    let doc = timeless(&r, coa.as_ref().map(|x| &x.doc));
    let id = store::insert(c, &New { kind: &r.kind, side: &r.side, no: "", status: first_status(&r.kind), template: Some(&name), coa: None, firm: true, sample: false, doc: &doc })?;
    by.note(c, id, "template", "", &name)?;
    db::bump(c)?;
    Ok(json!({ "id": id, "name": name }))
}

pub fn delete_template(c: &Connection, id: i64) -> Out<usize> {
    if store::get(c, id)?.is_none_or(|r| r.template.is_none()) {
        return Err(user("error.template_gone"));
    }
    // A contract of affreightment that named it for its liftings goes back to its own terms.
    let users = db::all(c, "SELECT id FROM contracts WHERE kind = 'coa' AND json_extract(doc, '$.template') = ?1", params![id], |r| r.get::<_, i64>(0))?;
    for user in users {
        let mut r = store::need(c, user)?;
        r.doc["template"] = Value::Null;
        store::update(c, &r)?;
    }
    store::delete(c, &[id])?;
    Ok(1)
}
