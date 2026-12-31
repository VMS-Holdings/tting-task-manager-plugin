//! The tools that only read.
use super::{MOST, done, num, only, rows, tell};
use crate::app::{Cx, route};
use crate::db::one;
use crate::doc::Doc;
use crate::rpc::{Out, Rpc, s};
use crate::{dates, fields, jobs};
use serde_json::{Value, json};

/// Characters of a text given at one time.
const PART: usize = 8000;

/// Some of a long text, and where to go on.
fn part(text: &str, offset: i64) -> Value {
    let from = usize::try_from(offset).unwrap_or(0);
    let total = text.chars().count();
    let some: String = text.chars().skip(from).take(PART).collect();
    let next = from + some.chars().count();
    json!({ "text": some, "characters": total, "next_offset": (next < total).then_some(next) })
}

fn numbered(doc: &Value) -> String {
    Doc::from(doc).b.iter().enumerate().map(|(i, b)| format!("{i}: {}", b.text())).collect::<Vec<_>>().join("\n")
}

fn name_of(x: &Cx, table: &str, id: i64) -> Out<String> {
    Ok(one(x.c, &format!("SELECT name FROM {table} WHERE id = ?1"), [id], |r| r.get(0))?.unwrap_or_default())
}

/// A row of a list, with names instead of only ids.
fn brief(x: &Cx, c: &Value) -> Rpc {
    let vals = c["vals"].as_object().into_iter().flatten().map(|(k, v)| {
        let mut value = v["value"].clone();
        if let Some(cur) = v["cur"].as_str() {
            value = json!(format!("{} {cur}", s(v, "value")));
        }
        (k.clone(), value)
    });
    let mut out = only(c, &["id", "no", "name", "state", "why", "status", "dleft", "sample"]);
    out["folder"] = json!({ "id": c["folder"], "name": name_of(x, "folders", num(c, "folder"))? });
    out["type"] = json!({ "id": c["type"], "name": name_of(x, "types", num(c, "type"))? });
    out["fields"] = Value::Object(vals.collect());
    Ok(out)
}




pub fn reviewed(x: &Cx, id: i64) -> Rpc {
    let r = route(x, "reviews.get", &json!({ "id": id }))?;
    let mut out = only(&r, &["id", "name", "status", "contract", "step", "mode", "side", "notes", "topics", "parties", "topic_options", "can_diff", "summary", "checks", "dirty", "version", "versions", "sample"]);
    let issue = |i: &Value| {
        let mut one = only(i, &["id", "risk", "title", "place", "kind", "old", "head", "new", "chosen", "problem", "advice", "state", "reason", "comment", "by"]);
        let options: Vec<Value> = i["options"].as_array().into_iter().flatten().map(|o| only(o, &["key", "x", "about"])).collect();
        if !options.is_empty() {
            one["options"] = json!(options);
        }
        one
    };
    out["issues"] = r["issues"].as_array().into_iter().flatten().map(issue).collect();
    out["job"] = only(&r["job"], &["id", "state", "step", "steps"]);
    Ok(out)
}

pub fn drafted(x: &Cx, id: i64, offset: i64) -> Rpc {
    let d = route(x, "drafts.get", &json!({ "id": id }))?;
    let mut out = only(&d, &["id", "title", "form", "form_name", "answers", "gaps", "notes", "free"]);
    let field = |f: &Value| {
        let mut one = only(f, &["key", "name", "kind", "unit", "hint", "note"]);
        if f["options"].as_array().is_some_and(|o| !o.is_empty()) {
            one["options"] = f["options"].clone();
        }
        one
    };
    let shown = d["groups"].as_array().into_iter().flatten().flat_map(|g| g["fields"].as_array().into_iter().flatten()).filter(|f| f["show"] != false);
    out["questions"] = shown.map(field).collect();
    out["text"] = part(&Doc::from(&d["doc"]).text(), offset);
    Ok(out)
}

/// Every key given is one of a field, or one of `more`.
pub fn known(x: &Cx, keys: &[&str], more: &[&str]) -> Out<()> {
    let all = fields::all(x)?;
    match keys.iter().find(|k| !more.contains(k) && !all.iter().any(|f| f.key == **k)) {
        Some(k) => Err(tell(format!("No field `{k}`: keys are in contracts_fields. Nothing was done."))),
        None => Ok(()),
    }
}

/// The texts of a list.
pub fn texts<'a>(a: &'a Value, k: &str) -> Vec<&'a str> {
    a[k].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

fn found(x: &Cx, a: &Value) -> Rpc {
    known(x, &["date_key", "empty_key"].iter().filter_map(|k| a[*k].as_str()).collect::<Vec<_>>(), &[])?;
    known(x, &a["sort"].as_str().into_iter().collect::<Vec<_>>(), &["name", "folder", "type", "no", "created", "status"])?;
    if ["amount_min", "amount_max"].iter().any(|k| a[*k].as_str().is_some_and(|n| n.parse::<f64>().is_err())) {
        return Err(tell("`amount_min` and `amount_max` must be decimal text such as 1200000. Nothing was done."));
    }
    let mut items = vec![];
    let mut add = |key: &str, op: &str, value: Value, value2: Value| items.push(json!({ "key": key, "op": op, "value": value, "value2": value2 }));
    if !a["from"].is_null() || !a["to"].is_null() {
        let key = if a["date_key"].is_null() { "ends".into() } else { s(a, "date_key") };
        add(&key, "between", json!(s(a, "from")), json!(s(a, "to")));
    }
    if !a["amount_min"].is_null() || !a["amount_max"].is_null() {
        let or = |k: &str, none: &str| a[k].as_str().unwrap_or(none).to_string();
        add("amount", "between", json!(or("amount_min", "0")), json!(or("amount_max", "999999999999999")));
    }
    for (k, key, op) in [("party", "party", "has"), ("empty_key", "", "empty")] {
        if !a[k].is_null() {
            let value = s(a, k);
            if op == "empty" { add(&value, op, json!(""), json!("")) } else { add(key, op, json!(value), json!("")) }
        }
    }
    let status: Vec<Value> = a["status"].as_array().into_iter().flatten().map(|v| json!({ "key": "status", "op": "is", "value": v, "value2": "" })).collect();
    if !status.is_empty() {
        items.push(json!({ "all": false, "items": status }));
    }
    let sort = if a["sort"].is_null() { json!([]) } else { json!([{ "key": a["sort"], "dir": if a["down"] == true { "down" } else { "up" } }]) };
    let filter = if items.is_empty() { Value::Null } else { json!({ "all": true, "items": items }) };
    let ask = json!({ "state": if a["state"] == "wait" { "wait" } else { "ok" }, "folder": a["folder_id"], "type": a["type_id"], "q": s(a, "q"), "filter": filter, "sort": sort,
        "page": num(a, "page").max(1), "size": 50 });
    let out = route(x, "contracts.list", &ask)?;
    let found = rows(&out).map(|c| brief(x, c)).collect::<Out<Vec<_>>>()?;
    done(format!("{} contracts.", out["total"]), json!({ "total": out["total"], "page": out["page"], "pages": out["pages"], "contracts": found, "today": dates::iso(x.today) }))
}

fn places(x: &Cx, a: &Value) -> Rpc {
    let out = route(x, "search", &json!({ "q": a["q"], "folder": a["folder_id"], "type": a["type_id"], "filter": null, "offset": num(a, "offset") }))?;
    let words = |r: &Value| r["bits"].as_array().into_iter().flatten().filter_map(|b| b["x"].as_str()).collect::<String>();
    let found: Vec<Value> = rows(&out).map(|r| json!({ "contract_id": r["contract"], "name": r["name"], "file_id": r["file"], "place": r["place"], "text": words(r) })).collect();
    let next = (out["more"] == true).then(|| num(a, "offset") + found.len() as i64);
    done(format!("{} places.", out["total"]), json!({ "total": out["total"], "places": found, "next_offset": next }))
}

fn contract(x: &Cx, id: i64) -> Rpc {
    let c = route(x, "contracts.get", &json!({ "id": id }))?;
    let mut out = brief(x, &c)?;
    let field = |f: &Value| {
        let mut one = only(f, &["key", "name", "kind", "options"]);
        let v = &c["vals"][s(f, "key")];
        for (k, v) in only(v, &["value", "cur", "n", "unit", "by", "quote", "doubt"]).as_object().into_iter().flatten() {
            one[k] = v.clone();
        }
        one
    };
    out["fields"] = c["fields"].as_array().into_iter().flatten().map(field).collect();
    out["files"] = c["files"].as_array().into_iter().flatten().map(|f| only(f, &["id", "kind", "title", "label", "name", "has_text"])).collect();
    out["history"] = json!(c["logs"]);
    out["reviews"] = json!(c["reviews"]);
    out["waiting_renewal_id"] = json!(c["work"]);
    out["running_jobs"] = json!(c["jobs"]);
    done(s(&c, "name"), out)
}

fn file(x: &Cx, a: &Value) -> Rpc {
    let file = route(x, "files.get", &json!({ "id": a["file_id"] }))?;
    let mut out = part(&Doc::from(&file["doc"]).text(), num(a, "offset"));
    out["file"] = only(&file, &["id", "title", "label", "name", "has_text"]);
    let said = "This file has no text that can be read. The user can paste it, or you can save it with contracts_edit_file `set_text` when they give it to you.";
    done(if file["has_text"] == false { said } else { "The text of the file." }, out)
}

fn job(x: &Cx, id: Option<i64>) -> Rpc {
    let shown = |job: &Value| {
        let mut out = only(job, &["id", "kind", "state", "step", "steps", "result"]);
        if !s(job, "error").is_empty() {
            out["error"] = json!(x.env.texts.t("en", &s(job, "error"), &[]));
        }
        out
    };
    let Some(id) = id else {
        let all = jobs::running(x.c)?;
        return done(format!("{} going on.", all.len()), json!({ "jobs": all.iter().map(shown).collect::<Vec<_>>() }));
    };
    let job = route(x, "jobs.get", &json!({ "id": id }))?;
    done(if job["state"] == "run" { "Still going. Ask again in a few seconds." } else { "It is over." }, shown(&job))
}

fn renewals(x: &Cx, what: &str, a: &Value) -> Rpc {
    const KEYS: [&str; 17] = ["id", "contract", "name", "kind", "rule_name", "due", "dleft", "about", "state", "way", "by", "at", "old_end", "new_end", "title", "body", "opinion"];
    if what == "get" {
        let out = route(x, "works.get", a)?;
        let mut some = only(&out, &KEYS);
        for (from, to) in [("starts", "term_starts"), ("ends", "ends"), ("suggest", "one_more_term_ends"), ("notice_lost", "notice_day_will_be_cleared"), ("job", "job_id")] {
            some[to] = out[from].clone();
        }
        return done(s(&out, "name"), some);
    }
    let tab = if a["done"] == true { "done" } else { "wait" };
    let out = route(x, "works.list", &json!({ "tab": tab, "folder": a["folder_id"], "sort": if tab == "done" { "new" } else { "due" } }))?;
    let some: Vec<Value> = rows(&out).take(MOST).map(|r| only(r, &KEYS)).collect();
    done(format!("{} wait, {} settled.", out["wait"], out["done"]), json!({ "rows": some, "wait": out["wait"], "done": out["done"], "next": out["next"] }))
}

fn reviews(x: &Cx, what: &str, a: &Value) -> Rpc {
    let id = num(a, "id");
    match what {
        "list" => done("Reviews.", route(x, "reviews.list", a)?),
        "get" => done("The review.", reviewed(x, id)?),
        "text" => {
            let doc = match a["version"].as_i64() {
                Some(n) => route(x, "reviews.version", &json!({ "id": id, "n": n }))?["doc"].take(),
                None => route(x, "reviews.get", &json!({ "id": id }))?["doc"].take(),
            };
            done("The words under review.", part(&numbered(&doc), num(a, "offset")))
        }
        "compare" => {
            let out = route(x, "reviews.compare", &json!({ "id": id, "a": a["version"], "b": a["other_version"] }))?;
            let words = |side: &Value| side["diff"].as_array().into_iter().flatten().filter_map(|d| d["x"].as_str()).collect::<String>();
            let changed: Vec<Value> = rows(&out).filter(|r| !r["n"].is_null()).map(|r| json!({ "n": r["n"], "place": r["place"], "before": words(&r["left"]), "after": words(&r["right"]) })).collect();
            done(format!("{} places changed.", out["count"]), json!({ "count": out["count"], "changes": changed }))
        }
        _ => done("Comments for the other side.", route(x, "reviews.comments", &json!({ "id": id }))?),
    }
}

fn drafts(x: &Cx, what: &str, a: &Value) -> Rpc {
    match what {
        "list" => done("Drafts.", route(x, "drafts.list", a)?),
        "get" => done("The draft.", drafted(x, num(a, "id"), num(a, "offset"))?),
        "forms" => done("Forms.", json!({ "forms": route(x, "forms.list", a)? })),
        _ => {
            let form = route(x, "forms.get", &json!({ "id": a["form"] }))?;
            let mut out = only(&form, &["id", "name", "about"]);
            out["text"] = json!(Doc::from(&form["doc"]).text());
            done("The form.", out)
        }
    }
}

fn chats(x: &Cx, what: &str, a: &Value) -> Rpc {
    if what == "list" {
        let out = route(x, "chats.list", &json!({ "kind": a["chat_kind"] }))?;
        return done(format!("{} talks.", rows(&out).count()), out);
    }
    let chat = route(x, "chats.get", &json!({ "id": a["id"] }))?;
    let mut out = only(&chat, &["id", "kind", "title", "scope"]);
    out["said"] = chat["turns"].as_array().into_iter().flatten().map(|t| json!({ "who": if t["who"] == "me" { "user" } else { "ai" }, "text": t["text"], "at": t["at"], "clauses": t["more"]["cites"] })).collect();
    if chat["doc"].is_object() {
        out["draft_text"] = json!(Doc::from(&chat["doc"]).text());
    }
    done("The talk. What the AI said was true of the contracts at that time.", out)
}

fn guide(x: &Cx, what: &str) -> Rpc {
    Ok(route(x, "guides.get", &json!({ "what": what }))?["text"].take())
}

fn overview(x: &Cx, what: &str, a: &Value) -> Rpc {
    match what {
        "home" => {
            let mut out = route(x, "home", &json!({}))?;
            out["today"] = json!(dates::iso(x.today));
            done("The numbers of the home screen.", out)
        }
        "parties" => {
            let out = route(x, "parties", &json!({ "q": s(a, "q") }))?;
            done(format!("{} counterparties.", rows(&out).count()), out)
        }
        _ => {
            let keys = if a["keys"].is_null() { vec!["ends"] } else { texts(a, "keys") };
            known(x, &keys, &[])?;
            let out = route(x, "calendar", &json!({ "from": a["from"], "to": a["to"], "keys": keys, "folder": a["folder_id"], "filter": null }))?;
            done(format!("{} dates.", out["events"].as_array().map_or(0, Vec::len)), out)
        }
    }
}

pub fn look(x: &Cx, tool: &str, what: &str, a: &Value) -> Rpc {
    match tool {
        "find" if what == "text" => places(x, a),
        "find" => found(x, a),
        "read" => contract(x, num(a, "contract_id")),
        "overview" => overview(x, what, a),
        "files" => file(x, a),
        "imports" => done("Files that were put in.", json!({ "imports": route(x, "imports.list", a)?["rows"] })),
        "folders" => done("Folders.", json!({ "folders": fields::folders(x)?, "guide": guide(x, "folder")? })),
        "types" => done("Types.", json!({ "types": fields::types(x)?, "guide": guide(x, "type")? })),
        "fields" => {
            let mut out = json!({ "fields": fields::all(x)?.iter().map(fields::Field::json).collect::<Vec<_>>() });
            if !a["type_id"].is_null() {
                out["worth_adding"] = route(x, "fields.common", &json!({ "type": a["type_id"] }))?;
            }
            done("Fields.", out)
        }
        "alerts" => {
            let mut out = route(x, "alerts.list", a)?;
            if what == "alerts" {
                return done("Alerts and events.", json!({ "alerts": out["rows"].take() }));
            }
            done("Notices that went out.", json!({ "sent": out["sent"].as_array().map(|s| &s[..s.len().min(30)]) }))
        }
        "rules" => done("Rules.", json!({ "rules": route(x, "rules.list", a)?["rows"] })),
        "renewals" => renewals(x, what, a),
        "reviews" => reviews(x, what, a),
        "drafts" => drafts(x, what, a),
        "chats" => chats(x, what, a),
        "settings" => done("Settings.", route(x, "settings.get", a)?),
        _ => job(x, a["job_id"].as_i64()),
    }
}
