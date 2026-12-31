//! What a tool does once its arguments fit: the same data and rules as the screen. What asks first is run for its card and undone, then
//! run again for real: when what it would touch is no longer what the card showed, nothing happens.
use crate::app::Cx;
use crate::calc;
use crate::docs::{self, label};
use crate::fmt;
use crate::rpc::{Out, Rpc, s};
use crate::shape::tell;
use crate::tools::{CONTACT, DOCUMENT, ITEM, MOST, NOTE, PAYMENT, SAMPLE, SETTINGS, TAX, WRITTEN};
use crate::{notes, pays, people, sample, save, settings};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Things named on a card.
const NAMED: usize = 5;

#[derive(Default)]
pub struct Done {
    pub said: String,
    pub result: Value,
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
}

pub fn done(said: impl Into<String>, result: Value) -> Done {
    Done { said: said.into(), result, ..Done::default() }
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// A text of the screen whose variables came as data: money and dates are written out.
pub fn say(x: &Cx, key: &str, vars: &Value) -> String {
    let written: Vec<(&str, String)> = vars
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| {
            let raw = v.as_str().map_or_else(|| v.to_string(), String::from);
            let money = matches!(k.as_str(), "n" | "amount" | "total" | "balance") && v.is_string();
            (k.as_str(), vars["currency"].as_str().filter(|_| money).map_or(raw.clone(), |c| fmt::money(&x.env.lang, c, &raw)))
        })
        .collect();
    x.t(key, &written)
}

/// The answer of a screen's method, with what stopped it as an error.
fn passed(x: &Cx, out: Value) -> Rpc {
    if out["ok"] != false {
        return Ok(out);
    }
    if let Some(made) = out["already"].as_i64() {
        return Err(tell(format!("This quote already became an invoice, id {made}. Nothing was saved.")));
    }
    if out["draft"] == true {
        return Err(tell("The invoice is a draft. Mark it as sent first with quotes_invoices_edit_document."));
    }
    let conflict = &out["conflict"];
    if conflict.is_object() {
        return Err(tell(if conflict["gone"] == true { "It is gone. Nothing was saved." } else { "It changed since `rev`. Read it again and use the new `rev`. Nothing was saved." }));
    }
    let why: Vec<String> = out["problems"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let (field, text) = (s(p, "field"), say(x, &s(p, "key"), &p["vars"]));
            if field.is_empty() { text } else { format!("{field}: {text}") }
        })
        .collect();
    Err(tell(format!("Nothing was saved. {}", why.join(" "))))
}

/// Only the fields that were given. An amount that came as a number becomes decimal text; an id stays a number. Null says something
/// for a tax alone: none.
pub fn given(args: &Value, keys: &[&str]) -> Map<String, Value> {
    let value = |k: &str| if args[k].is_number() && !k.ends_with("_id") { json!(args[k].to_string()) } else { args[k].clone() };
    keys.iter().filter(|k| !args[**k].is_null() || (**k == "tax_id" && args.get(**k).is_some())).map(|k| (k.to_string(), value(k))).collect()
}

pub fn needed(args: &Value, k: &str) -> Out<i64> {
    args[k].as_i64().ok_or_else(|| tell(format!("`{k}` is needed")))
}

pub fn listed(args: &Value) -> Out<Vec<i64>> {
    let ids = save::ids(args)?;
    if ids.is_empty() || ids.len() > MOST { Err(tell(format!("`ids` must hold 1 to {MOST} ids"))) } else { Ok(ids) }
}

pub fn found(x: &Cx, id: i64) -> Out<docs::Row> {
    docs::row(x, id)?.ok_or_else(|| tell(format!("No document {id}.")))
}

fn money(x: &Cx, currency: &str, amount: &str) -> String {
    fmt::money(&x.env.lang, currency, amount)
}

/// The first few names, and how many more.
fn names(x: &Cx, all: &[String]) -> String {
    let mut lines: Vec<String> = all.iter().take(NAMED).cloned().collect();
    if all.len() > NAMED {
        lines.push(x.t("card.more", &[("n", (all.len() - NAMED).to_string())]));
    }
    lines.join("\n")
}

/// A line as the assistant gave it, as a line of the form.
fn line(x: &Cx, given_line: &Value) -> Rpc {
    if given_line["header"] == true && given_line.as_object().is_some_and(|l| l.iter().any(|(k, v)| !["header", "name"].contains(&k.as_str()) && !v.is_null())) {
        return Err(tell("A line with `header` holds only a `name`. Leave out the rest."));
    }
    let mut out = json!({ "kind": if given_line["header"] == true { "header" } else { "item" }, "item_id": null, "name": "", "description": "", "qty": "1", "unit": "", "rate": "0", "disc": "0", "disc_kind": "pct",
        "tax_id": null, "tax": null });
    if let Some(id) = given_line["item_id"].as_i64() {
        let item = people::item(x, id)?.ok_or_else(|| tell(format!("No saved item {id}.")))?;
        for k in ["name", "description", "unit", "rate", "tax_id"] {
            out[k] = item[k].clone();
        }
        out["item_id"] = json!(id);
    }
    for (k, v) in given(given_line, &["name", "description", "qty", "unit", "rate", "disc", "disc_kind", "tax_id"]) {
        out[k] = v;
    }
    if let Some(id) = given_line["tax_id"].as_i64()
        && !people::taxes(x)?.iter().any(|t| t["id"] == id)
    {
        return Err(tell(format!("No tax {id}.")));
    }
    Ok(out)
}

fn save_document(x: &Cx, action: &str, args: &Value) -> Out<Done> {
    let editing = action.starts_with("edit_");
    let mut doc = match action {
        "create" => docs::new(x, &json!({ "kind": args["kind"], "contact_id": args["contact_id"] }))?,
        "from_quote" => {
            let quote = found(x, needed(args, "id")?)?;
            if quote.kind != "quote" || quote.status == "declined" {
                return Err(tell("Only a quote that was not declined can become an invoice."));
            }
            docs::new(x, &json!({ "from_quote": quote.id }))?
        }
        "copy" => docs::new(x, &json!({ "copy_of": found(x, needed(args, "id")?)?.id }))?,
        _ => {
            let row = found(x, needed(args, "id")?)?;
            if (row.status == "draft") != (action == "edit_draft") {
                return Err(tell(if row.status == "draft" { "This is a draft: use `edit_draft`." } else { "This is not a draft any more: use `edit_sent`, which asks the user." }));
            }
            let mut doc = docs::form(x, row.id)?.unwrap_or_default();
            doc["rev"] = json!(needed(args, "rev")?);
            doc
        }
    };
    let before = if editing { docs::row(x, doc["id"].as_i64().unwrap_or(0))? } else { None };
    let changes = given(args, &WRITTEN);
    if editing && changes.is_empty() && !args["lines"].is_array() {
        return Err(tell("Nothing to save was given."));
    }
    if doc["kind"] == "quote" && changes.contains_key("terms") {
        return Err(tell("A quote has no `terms`. Give the day it is valid until as `due`."));
    }
    for (k, v) in &changes {
        doc[k] = v.clone();
    }
    if let Some(id) = args["contact_id"].as_i64()
        && people::contact(x, id)?.is_none()
    {
        return Err(tell(format!("No customer {id}.")));
    }
    if changes.contains_key("number") {
        doc["auto_number"] = json!(false);
    }
    if doc["kind"] == "invoice" {
        let (date, terms) = (s(&doc, "date"), s(&doc, "terms"));
        if changes.contains_key("due") {
            if changes.contains_key("terms") && calc::due(&date, &terms).is_some_and(|due| due != s(&doc, "due")) {
                return Err(tell("`due` and `terms` name different days. Give one of them."));
            }
            if calc::due(&date, &terms).as_deref() != doc["due"].as_str() {
                doc["terms"] = json!("custom");
            }
        } else if let Some(due) = calc::due(&date, &terms) {
            doc["due"] = json!(due);
        }
    }
    if let Some(lines) = args["lines"].as_array() {
        doc["lines"] = lines.iter().map(|l| line(x, l)).collect::<Out<Vec<_>>>()?.into();
    }
    let saved = passed(x, save::save(x, &json!({ "doc": doc, "then": "keep" }))?)?;
    let id = saved["id"].as_i64().unwrap_or(0);
    let now = found(x, id)?;
    let result = docs::get(x, id)?;
    let total = now.money(now.total);
    let mut out = done(format!("{} saved. The total is {} {}.", now.number, total, now.currency), result);
    if let Some(old) = before {
        let was = old.money(old.total);
        out.title = x.t("card.edit_sent", &[]);
        out.rows = vec![
            (x.t("card.document", &[]), format!("{} {}", old.number, now.label())),
            (x.t("card.total_before", &[]), money(x, &old.currency, &was)),
            (x.t("card.total_after", &[]), money(x, &now.currency, &total)),
        ];
        let fields: Vec<&str> = changes.keys().map(String::as_str).chain(args["lines"].is_array().then_some("lines")).collect();
        let named = |k: &&str| x.t(&format!("card.field_{k}"), &[]);
        out.rows.push((x.t("card.changes", &[]), fields.iter().map(named).collect::<Vec<_>>().join(", ")));
        out.stamp = stamp(&(old.rev, was, old.promised(), total, now.currency));
    }
    Ok(out)
}

/// Saves a thing of its own table: what is there with the given fields over it.
fn save_thing(x: &Cx, what: &str, args: &Value) -> Out<Done> {
    let keys: &[&str] = match what {
        "contact" => &["name", "company", "emails", "phone", "billing", "shipping", "terms", "currency", "note"],
        "item" => &["name", "kind", "unit", "description", "rate", "tax_id"],
        _ => &["name", "rate", "parts"],
    };
    let mut thing = json!({});
    if let Some(id) = args["id"].as_i64() {
        let old = match what {
            "contact" => people::contact(x, id)?,
            "item" => people::item(x, id)?,
            _ => people::taxes(x)?.into_iter().find(|t| t["id"] == id),
        };
        thing = old.ok_or_else(|| tell(format!("No {what} {id}.")))?;
        thing["rev"] = json!(needed(args, "rev")?);
    }
    let changes = given(args, keys);
    if changes.is_empty() {
        return Err(tell("Nothing to save was given."));
    }
    for (k, v) in changes {
        thing[k] = v;
    }
    let out = match what {
        "contact" => people::save_contact(x, &json!({ "contact": thing }))?,
        "item" => people::save_item(x, &json!({ "item": thing }))?,
        _ => people::save_tax(x, &json!({ "tax": thing }))?,
    };
    let out = passed(x, out)?;
    let said = if out["same_name"] == true { "Saved. There is another customer of the same name." } else { "Saved." };
    Ok(done(said, out))
}

fn save_settings(x: &Cx, args: &Value) -> Out<Done> {
    if args["methods"].as_array().into_iter().flatten().any(|m| s(&json!({ "m": m }), "m").is_empty() || save::long(m.as_str().unwrap_or_default(), 40)) {
        return Err(tell("Each of `methods` is a name of 1 to 40 characters."));
    }
    let old = settings::load(x)?;
    let out = passed(x, settings::save(x, &json!({ "settings": args }))?)?;
    let new = &out["settings"];
    let mut rows = vec![];
    let mut fields = vec![];
    for part in ["me", "look", "currency", "numbers", "defaults", "methods", "notify", "mail", "ask_draft_payment", "simple"] {
        if part != "me" && old[part] != new[part] {
            fields.push(x.t(&format!("card.set_{part}"), &[]));
        }
    }
    let shown = |v: &Value| Some(s(v, "bank")).filter(|b| !b.is_empty()).unwrap_or_else(|| x.t("card.empty", &[]));
    if old["me"]["bank"] != new["me"]["bank"] {
        rows.push((x.t("card.bank_before", &[]), shown(&old["me"])));
        rows.push((x.t("card.bank_after", &[]), shown(&new["me"])));
    }
    for k in ["company", "name", "address", "email", "phone", "biz_no"] {
        if old["me"][k] != new["me"][k] {
            rows.push((x.t(&format!("card.me_{k}"), &[]), Some(s(&new["me"], k)).filter(|v| !v.is_empty()).unwrap_or_else(|| x.t("card.empty", &[]))));
        }
    }
    if !fields.is_empty() {
        rows.push((x.t("card.changes", &[]), fields.join(", ")));
    }
    if rows.is_empty() {
        return Err(tell("The settings are like that already."));
    }
    let mut result = out["settings"].clone();
    result["me"]["logo"] = json!(!s(&old["me"], "logo").is_empty());
    Ok(Done { title: x.t("card.save_settings", &[]), rows, stamp: stamp(&old.to_string()), ..done("Settings saved.", result) })
}

/// A status, for each document it fits.
fn mark(x: &Cx, action: &str, args: &Value) -> Out<Done> {
    let to = if action == "not_answered" { "back" } else { action };
    let out = save::mark(x, &json!({ "ids": listed(args)?, "to": to }))?;
    let left: Vec<Value> = out["skipped"].as_array().into_iter().flatten().map(|v| json!({ "id": v["id"], "number": v["number"], "why": x.t(&s(v, "key"), &[]) })).collect();
    Ok(done(format!("{} changed.", out["done"]), json!({ "done": out["done"], "left_as_they_were": left, "undo": out["undo"] })))
}

fn wait_for(x: &Cx, action: &str, args: &Value) -> Out<Done> {
    let ids = listed(args)?;
    if action == "expected" && s(args, "date").is_empty() && (!s(args, "note").is_empty() || args["quiet"] == true) {
        return Err(tell("An empty `date` clears the day. Leave out `note` and `quiet`."));
    }
    for id in &ids {
        let row = found(x, *id)?;
        if !row.unpaid(&x.today) {
            return Err(tell(format!("{} is not an invoice with money still to come. Nothing was noted.", row.number)));
        }
        if action == "reminded" {
            save::reminded(x, &json!({ "id": id }))?;
        } else {
            passed(x, save::expect(x, &json!({ "id": id, "date": s(args, "date"), "note": s(args, "note"), "quiet": args["quiet"] }))?)?;
        }
    }
    Ok(done(format!("{} noted.", ids.len()), json!({ "done": ids.len() })))
}

fn hide_contacts(x: &Cx, hidden: bool, args: &Value) -> Out<Done> {
    let ids = listed(args)?;
    for id in &ids {
        people::contact(x, *id)?.ok_or_else(|| tell(format!("No customer {id}. Nothing was changed.")))?;
    }
    people::hide_contacts(x, &json!({ "ids": ids, "hidden": hidden }))?;
    Ok(done(format!("{} changed.", ids.len()), json!({ "done": ids.len() })))
}

/// New payments, or one with its `id` that is changed.
fn write_payments(x: &Cx, asked: &[Value]) -> Out<Done> {
    let (mut lines, mut marks, mut made) = (vec![], vec![], vec![]);
    for p in asked {
        let old = match p["id"].as_i64() {
            Some(id) => Some(pays::rows(x, "p.id = ?1", [id])?.pop().ok_or_else(|| tell(format!("No payment {id}.")))?),
            None => None,
        };
        let mut payment = old.clone().unwrap_or_else(|| json!({ "date": x.today, "method": "transfer", "fee": "0" }));
        if old.is_some() {
            payment["rev"] = json!(needed(p, "rev")?);
        }
        let changes = given(p, &["amount", "date", "method", "ref", "fee", "note", "doc_id"]);
        if changes.is_empty() {
            return Err(tell("Nothing to save was given."));
        }
        for (k, v) in changes {
            payment[k] = v;
        }
        let row = found(x, needed(&payment, "doc_id")?)?;
        marks.push(format!("{} {} {} {}", row.id, row.status, row.room(), old.map(|o| o.to_string()).unwrap_or_default()));
        let out = pays::save(x, &json!({ "payment": payment }))?;
        let saved = passed(x, out).map_err(|e| tell(format!("{}: {}", row.number, e.1)))?;
        let kept = pays::rows(x, "p.id = ?1", [saved["id"].as_i64()])?.pop().unwrap_or_default();
        lines.push(format!("{} {}  {}  {}", row.number, row.label(), money(x, &row.currency, &s(&kept, "amount")), fmt::date(&x.env.lang, &s(&kept, "date"))));
        let now = found(x, row.id)?;
        made.push(json!({ "id": kept["id"], "doc_id": row.id, "number": row.number, "amount": kept["amount"], "state": now.state(&x.today), "balance": now.money(now.left(&x.today)) }));
    }
    let rows = vec![(x.t("card.count", &[]), lines.len().to_string()), (x.t("card.payments", &[]), lines.join("\n"))];
    let title = x.t(if asked[0]["id"].is_null() { "card.record_payments" } else { "card.edit_payment" }, &[]);
    Ok(Done { title, rows, stamp: stamp(&marks), ..done(format!("{} payments written down.", made.len()), json!({ "payments": made })) })
}

fn remove(x: &Cx, what: &str, args: &Value) -> Out<Done> {
    let ids = listed(args)?;
    let mut shown = vec![];
    for id in &ids {
        let gone = || tell(format!("No {what} {id}. Nothing was removed."));
        let one = |sql: &str| -> Out<String> { crate::db::one(x.c, sql, [id], |r| r.get(0))?.ok_or_else(gone) };
        shown.push(match what {
            "document" => {
                let row = found(x, *id)?;
                format!("{} {}  {}", row.number, row.label(), money(x, &row.currency, &row.money(row.total)))
            }
            "payment" => {
                let p = pays::rows(x, "p.id = ?1", [id])?.pop().ok_or_else(gone)?;
                format!("{} {}  {}  {}", s(&p, "number"), s(&p, "contact"), money(x, &s(&p, "currency"), &s(&p, "amount")), fmt::date(&x.env.lang, &s(&p, "date")))
            }
            "contact" => people::contact(x, *id)?.map(|c| label(&s(&c, "name"), &s(&c, "company")).to_string()).ok_or_else(gone)?,
            "item" => one("SELECT name FROM items WHERE id = ?1")?,
            "tax" => one("SELECT name FROM taxes WHERE id = ?1")?,
            "note" => one("SELECT text FROM history WHERE id = ?1 AND key = ''")?.chars().take(80).collect(),
            _ => one("SELECT name FROM files WHERE id = ?1")?,
        });
    }
    let each = |f: fn(&Cx, &Value) -> Rpc| -> Rpc {
        ids.iter().try_for_each(|id| f(x, &json!({ "id": id })).map(|_| ()))?;
        Ok(Value::Null)
    };
    let all = json!({ "ids": ids });
    let out = match what {
        "document" => save::delete(x, &all)?,
        "payment" => pays::delete(x, &all)?,
        "contact" => people::delete_contacts(x, &all)?,
        "item" => people::delete_items(x, &all)?,
        "tax" => each(people::delete_tax)?,
        "note" => each(notes::delete_note)?,
        _ => each(notes::remove_file)?,
    };
    if let Some(kept) = out["skipped"].as_array().and_then(|k| k.first()) {
        return Err(tell(format!("{}: {} Nothing was removed.", s(kept, "number"), x.t(&s(kept, "key"), &[]))));
    }
    let rows = vec![(x.t("card.what", &[]), x.t(&format!("card.kind_{what}"), &[])), (x.t("card.count", &[]), ids.len().to_string()), (x.t("card.which", &[]), names(x, &shown))];
    Ok(Done { title: x.t("card.remove", &[]), rows, stamp: stamp(&(ids.clone(), shown)), ..done(format!("{} removed.", ids.len()), json!({ "removed": ids })) })
}

fn close_invoice(x: &Cx, action: &str, args: &Value) -> Out<Done> {
    let row = found(x, needed(args, "id")?)?;
    let open = row.money(if row.writeoff > 0 { row.writeoff } else { row.left(&x.today) });
    let (key, out) = match action {
        "void" => ("card.void", save::void(x, args)?),
        "write_off" => ("card.write_off", save::write_off(x, args)?),
        "undo_write_off" => ("card.undo_write_off", save::unwrite_off(x, args)?),
        "undo_void" if row.status == "void" => ("card.undo_void", save::mark(x, &json!({ "ids": [row.id], "to": "unvoid" }))?),
        _ => return Err(tell("It is not void.")),
    };
    passed(x, out)?;
    let mut rows = vec![(x.t("card.document", &[]), format!("{} {}", row.number, row.label())), (x.t("card.total", &[]), money(x, &row.currency, &row.money(row.total)))];
    if action.ends_with("write_off") {
        rows.push((x.t("card.written_off", &[]), money(x, &row.currency, &open)));
    }
    if !action.starts_with("undo") {
        rows.push((x.t("card.reason", &[]), s(args, "reason")));
    }
    let state = found(x, row.id)?.state(&x.today);
    Ok(Done { title: x.t(key, &[]), rows, stamp: stamp(&(row.rev, row.status, row.total, open)), ..done(format!("{} is now {state}.", row.number), json!({ "id": row.id, "state": state })) })
}

fn use_sample(x: &Cx, action: &str) -> Out<Done> {
    if action == "load" {
        let there = sample::there(x)?;
        sample::load(x)?;
        return Ok(done(if there { "The sample is there already." } else { "Sample added. All of it is made up." }, json!({ "added": !there })));
    }
    let counts = sample::counts(x)?;
    if counts.iter().sum::<i64>() == 0 {
        return Err(tell("There is no sample to remove."));
    }
    sample::clear(x)?;
    let rows = ["card.kind_document", "card.kind_payment", "card.kind_contact"].iter().zip(&counts).map(|(k, n)| (x.t(k, &[]), n.to_string())).collect();
    Ok(Done { title: x.t("card.clear_sample", &[]), rows, stamp: stamp(&counts), ..done("Sample removed.", json!({ "removed": counts.iter().sum::<i64>() })) })
}

fn add_note(x: &Cx, args: &Value) -> Out<Done> {
    if args["doc_id"].is_null() == args["contact_id"].is_null() {
        return Err(tell("Give `doc_id` or `contact_id`, one of them."));
    }
    notes::add_note(x, args).map_err(|e| tell(x.t(&e.1, &[])))?;
    Ok(done("Note added.", json!({ "id": x.c.last_insert_rowid() })))
}

pub fn work(x: &Cx, tool: &str, action: &str, args: &Value) -> Out<Done> {
    match (tool, action) {
        (DOCUMENT, "create" | "from_quote" | "copy" | "edit_draft" | "edit_sent") => save_document(x, action, args),
        (DOCUMENT, "sent" | "accepted" | "declined" | "not_answered") => mark(x, action, args),
        (DOCUMENT, "undo") => save::undo(x, &json!({ "undo": args["key"] })).map(|v| done("Taken back.", v)),
        (DOCUMENT, "reminded" | "expected") => wait_for(x, action, args),
        (DOCUMENT, "remove_files") => remove(x, "file", args),
        (DOCUMENT, "delete") => remove(x, "document", args),
        (DOCUMENT, _) => close_invoice(x, action, args),
        (CONTACT, "hide" | "show") => hide_contacts(x, action == "hide", args),
        (CONTACT, "delete") => remove(x, "contact", args),
        (CONTACT, _) => save_thing(x, "contact", args),
        (ITEM, "delete") => remove(x, "item", args),
        (ITEM, _) => save_thing(x, "item", args),
        (TAX, "delete") => remove(x, "tax", args),
        (TAX, _) => save_thing(x, "tax", args),
        (PAYMENT, "delete") => remove(x, "payment", args),
        (PAYMENT, "add") => write_payments(x, args["payments"].as_array().map_or(&[], Vec::as_slice)),
        (PAYMENT, _) => write_payments(x, std::slice::from_ref(args)),
        (NOTE, "delete") => remove(x, "note", args),
        (NOTE, _) => add_note(x, args),
        (SETTINGS, _) => save_settings(x, args),
        (SAMPLE, _) => use_sample(x, action),
        _ => Err(tell(format!("unknown tool: {tool}"))),
    }
}

