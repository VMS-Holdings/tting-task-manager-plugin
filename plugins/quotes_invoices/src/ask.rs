//! What the model helps with, and what it is given: the facts come from the saved data, the words from `reader`, `bank` and `words`.
//! The model may take a minute, so none of it runs while the data file is held.
use crate::app::{App, Cx};
use crate::calc;
use crate::docs::{self, label};
use crate::fmt::decimals;
use crate::reader::Known;
use crate::rpc::{Out, Rpc, s, user};
use crate::{bank, people, prints, reader, report, settings, words};
use serde_json::{Value, json};

/// Reads a text into a form that is not saved.
pub fn read(app: &App, args: &Value) -> Rpc {
    let kind = if args["kind"] == "quote" { "quote" } else { "invoice" };
    let known = app.look(|x| {
        Ok(Known {
            contacts: people::contacts(x)?.into_iter().filter(|c| c["hidden"] == false).collect(),
            items: people::items(x)?,
            taxes: people::taxes(x)?,
            past: docs::past(x, None)?,
            base: docs::new(x, &json!({ "kind": kind }))?,
            today: x.today.clone(),
            lang: x.env.lang.clone(),
            due: |date, terms| calc::due(date, terms).unwrap_or_default(),
        })
    })?;
    let mut out = reader::read(app, &s(args, "text"), kind, &known)?;
    let doc = &mut out["doc"];
    let digits = decimals(&s(doc, "currency"));
    let totals = calc::totals(doc, digits);
    for (line, amount) in doc["lines"].as_array_mut().into_iter().flatten().zip(totals.lines) {
        line["amount"] = json!(calc::text(amount, digits));
    }
    Ok(out)
}

pub fn describe(app: &App, args: &Value) -> Rpc {
    let line = args["line"].as_u64().unwrap_or(0) as usize;
    Ok(json!({ "text": words::describe(app, &args["doc"], line)? }))
}

pub fn bank(app: &App, args: &Value) -> Rpc {
    let ((open, paid), base) = app.look(|x| Ok((report::for_bank(x)?, settings::currency(x)?)))?;
    let mut args = args.clone();
    if s(&args, "currency").is_empty() {
        args["currency"] = json!(base);
    }
    bank::read(app, &args, &open, &paid)
}

pub fn care(app: &App, args: &Value) -> Rpc {
    let facts = match app.look(|x| report::care_before(x, args["force"] == true))? {
        Ok(found) => return Ok(found),
        Err(facts) => facts,
    };
    let answer = words::care(app, &facts);
    app.work(false, |x| report::keep_care(x, &facts, &answer))
}

/// What a client needs to see on the paper and does not: who sent it, and where to pay.
fn missing(me: &Value, pays: bool) -> Vec<&'static str> {
    let empty = |k: &str| s(me, k).is_empty();
    let mut out = vec![];
    if empty("company") && empty("name") {
        out.push("who");
    }
    if pays && empty("bank") {
        out.push("bank");
    }
    out
}

/// What a message may say, and who gets it.
fn facts(x: &Cx, args: &Value) -> Out<(Value, Value)> {
    let of = &args["statement"];
    if of.is_object() {
        let found = report::statement(x, of)?;
        let contact = people::contact(x, of["contact_id"].as_i64().unwrap_or(0))?.unwrap_or_default();
        let me = settings::load(x)?["me"].take();
        let facts = json!({
            "use": "statement", "number": "", "contact": label(&s(&contact, "name"), &s(&contact, "company")), "me_company": me["company"], "me_name": me["name"], "date": x.today, "due": "",
            "total": found["invoiced"], "balance": found["closing"], "currency": found["currency"], "days": 0, "reminders": 0, "bank": me["bank"], "from": found["from"], "to": found["to"], "missing": missing(&me, false), "sent": false,
        });
        return Ok((facts, contact));
    }
    let row = docs::must(x, args["doc_id"].as_i64().unwrap_or(0))?;
    let contact = match row.contact_id {
        Some(id) => people::contact(x, id)?.unwrap_or_default(),
        None => Value::Null,
    };
    let me = prints::printed(x, row.id)?["me"].take();
    let lacks = missing(&me, row.invoice());
    let asked = s(args, "use");
    let used = if ["quote", "invoice", "remind"].contains(&asked.as_str()) { asked } else { row.kind.clone() };
    let left = if row.invoice() && row.status != "void" { row.left(&x.today) } else { 0 };
    let facts = json!({
        "use": used, "number": row.number, "contact": row.label(), "me_company": me["company"], "me_name": me["name"], "date": row.date, "due": row.due, "total": row.money(row.total),
        "balance": row.money(left), "currency": row.currency, "days": calc::days(&row.due, &x.today).max(0), "days_left": calc::days(&x.today, &row.due).max(0), "reminders": row.reminders, "bank": me["bank"], "missing": lacks, "sent": row.status != "draft",
    });
    Ok((facts, contact))
}

/// A message ready to send, written without the model.
pub fn message(x: &Cx, args: &Value) -> Rpc {
    let (facts, contact) = facts(x, args)?;
    let (subject, body) = words::ready(&x.env.texts, &x.env.lang, &facts);
    let to = contact["emails"].as_array().cloned().unwrap_or_default();
    Ok(json!({ "has_email": !to.is_empty(), "to": to, "cc": [], "bcc": [], "subject": subject, "body": body, "file": prints::pdf_name(x, args)?, "contact_id": contact["id"], "contact": facts["contact"], "missing": facts["missing"], "sent": facts["sent"] }))
}

pub fn write(app: &App, args: &Value) -> Rpc {
    let (mut facts, _) = app.look(|x| facts(x, args))?;
    let ask = s(args, "ask");
    if ask.chars().count() > 1000 {
        return Err(user("bad.too_long"));
    }
    facts["subject"] = json!(s(args, "subject"));
    facts["body"] = json!(s(args, "body"));
    Ok(words::write(app, &facts, &ask, &s(args, "tone")))
}
