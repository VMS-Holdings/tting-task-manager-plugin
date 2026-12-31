//! What the tools that only read answer with: the same figures as the screen, a part of a list at a time.
use crate::acts::{Done, done, found, given, needed, say};
use crate::app::Cx;
use crate::db;
use crate::rpc::{Out, Rpc, s};
use crate::shape::tell;
use crate::tools::MOST;
use crate::{calc, docs, notes, pays, people, report, sample, settings};
use serde_json::{Value, json};

/// The rows from `skip` on, and how many there are in all.
fn part(rows: Vec<Value>, args: &Value) -> Done {
    let count = rows.len();
    let skip = args["skip"].as_u64().unwrap_or(0) as usize;
    let page: Vec<Value> = rows.into_iter().skip(skip).take(MOST).collect();
    let more = count.saturating_sub(skip + page.len());
    done(format!("{count} found."), json!({ "rows": page, "count": count, "more": more }))
}

/// A day that was given, or nothing.
fn day(args: &Value, k: &str) -> Out<Option<String>> {
    match s(args, k) {
        d if d.is_empty() => Ok(None),
        d if calc::date(&d).is_some() => Ok(Some(d)),
        _ => Err(tell(format!("`{k}` must be a day such as 2026-12-31"))),
    }
}

/// Whether a row is dated within `from` and `to`.
fn within(args: &Value) -> Out<impl Fn(&Value) -> bool> {
    let (from, to) = (day(args, "from")?, day(args, "to")?);
    if from.as_ref().zip(to.as_ref()).is_some_and(|(from, to)| to < from) {
        return Err(tell("`to` must be the same day as `from` or later"));
    }
    Ok(move |v: &Value| from.as_ref().is_none_or(|d| s(v, "date") >= *d) && to.as_ref().is_none_or(|d| s(v, "date") <= *d))
}

fn has(v: &Value, keys: &[&str], q: &str) -> bool {
    q.is_empty() || keys.iter().any(|k| v[*k].to_string().to_lowercase().contains(&q.to_lowercase()))
}

/// An id or another field that names one thing goes alone: the rest would be left out.
fn alone(args: &Value, k: &str, with: &[&str]) -> Out<()> {
    match args.as_object().into_iter().flatten().find(|(other, v)| other.as_str() != k && !with.contains(&other.as_str()) && !v.is_null()) {
        Some((other, _)) => Err(tell(format!("`{k}` does not go together with `{other}`"))),
        None => Ok(()),
    }
}

pub fn documents(x: &Cx, args: &Value) -> Out<Done> {
    if let Some(id) = args["id"].as_i64() {
        alone(args, "id", &[])?;
        let row = found(x, id)?;
        let mut doc = docs::get(x, id)?;
        doc["history"] = record(x, &json!({ "doc_id": id }))?;
        return Ok(done(format!("{} for {}.", row.number, row.label()), doc));
    }
    if args["unfinished"] == true {
        alone(args, "unfinished", &[])?;
        let kept = |kind: &str| notes::draft(x, &json!({ "kind": kind })).map(|mut d| d["doc"].take());
        return Ok(done("What the user is writing and has not saved.", json!({ "quote": kept("quote")?, "invoice": kept("invoice")? })));
    }
    let kinds = args["kind"].as_str().map_or_else(|| vec!["quote", "invoice"], |k| vec![k]);
    let mut rows = vec![];
    for kind in kinds {
        rows.extend(docs::picked(x, &json!({ "kind": kind, "filter": s(args, "state"), "q": s(args, "query"), "contact_id": args["contact_id"] }))?);
    }
    rows.sort_by(|a, b| (&b.date, b.id).cmp(&(&a.date, a.id)));
    let within = within(args)?;
    Ok(part(rows.iter().map(|r| r.json(&x.today)).filter(within).collect(), args))
}

pub fn contacts(x: &Cx, args: &Value) -> Out<Done> {
    if let Some(id) = args["id"].as_i64() {
        alone(args, "id", &["currency"])?;
        people::contact(x, id)?.ok_or_else(|| tell(format!("No customer {id}.")))?;
        let mut page = people::contact_page(x, args)?;
        same_currency(args, &page["months_currency"], &page["months_currencies"])?;
        page["history"] = record(x, &json!({ "contact_id": id }))?;
        return Ok(done("The customer.", page));
    }
    if !args["currency"].is_null() {
        return Err(tell("`currency` is for the months of one customer: give `id` too"));
    }
    let q = s(args, "query");
    Ok(part(people::contacts(x)?.into_iter().filter(|c| has(c, &["name", "company", "emails", "phone"], &q)).collect(), args))
}

pub fn items(x: &Cx, args: &Value) -> Out<Done> {
    let work = s(args, "charged_for");
    if !work.is_empty() {
        alone(args, "charged_for", &["contact_id"])?;
        let item = people::items(x)?.into_iter().find(|i| s(i, "name").to_lowercase() == work.to_lowercase());
        let past = docs::past_rates(x, &json!({ "item_id": item.map(|i| i["id"].clone()), "name": work, "contact_id": args["contact_id"] }))?;
        return Ok(done("What was charged for it before.", past));
    }
    if !args["contact_id"].is_null() {
        return Err(tell("`contact_id` goes with `charged_for`"));
    }
    let q = s(args, "query");
    Ok(part(people::items(x)?.into_iter().filter(|i| has(i, &["name", "description"], &q)).collect(), args))
}

pub fn payments(x: &Cx, args: &Value) -> Out<Done> {
    let within = within(args)?;
    let found = pays::picked(x, &json!({ "q": s(args, "query"), "contact_id": args["contact_id"], "doc_id": args["doc_id"] }))?;
    Ok(part(found.into_iter().filter(within).collect(), args))
}

/// What happened, and the notes of the user, in words.
fn record(x: &Cx, of: &Value) -> Rpc {
    let mut rows = notes::history(x, of)?["rows"].take();
    for row in rows.as_array_mut().into_iter().flatten() {
        let at = row["at"].as_i64().and_then(chrono::DateTime::from_timestamp_millis).map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string());
        let key = s(row, "key");
        let text = if key.is_empty() { s(row, "text") } else { say(x, &key, &row["vars"]) };
        *row = json!({ "id": row["id"], "at": at, "note": key.is_empty(), "text": text, "by_assistant": row["ai"], "number": row["number"] });
    }
    Ok(rows)
}

pub fn all_notes(x: &Cx, args: &Value) -> Out<Done> {
    if let Some(id) = args["doc_id"].as_i64() {
        alone(args, "doc_id", &["skip"])?;
        found(x, id)?;
    } else {
        let id = needed(args, "contact_id").map_err(|_| tell("Give `doc_id` or `contact_id`"))?;
        people::contact(x, id)?.ok_or_else(|| tell(format!("No customer {id}.")))?;
    }
    Ok(part(record(x, args)?.as_array().cloned().unwrap_or_default(), args))
}

pub fn all_settings(x: &Cx) -> Out<Done> {
    let mut set = settings::load(x)?;
    set["me"]["logo"] = json!(!s(&set["me"], "logo").is_empty());
    set["sample"] = json!(sample::there(x)?);
    Ok(done("The settings.", set))
}

/// The figures of one currency are never given for another one that was asked for.
fn same_currency(args: &Value, shown: &Value, there: &Value) -> Out<()> {
    let asked = s(args, "currency");
    if asked.is_empty() || *shown == asked.as_str() {
        return Ok(());
    }
    let there: Vec<&str> = there.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    Err(tell(format!("There is no money in {asked}. There is: {}.", if there.is_empty() { "none".into() } else { there.join(", ") })))
}

/// Checks what `report` would pass over: a day to come, a currency nothing is in.
pub fn check_unpaid(x: &Cx, args: &Value) -> Out<()> {
    if day(args, "as_of")?.is_some_and(|d| d > x.today) {
        return Err(tell(format!("`as_of` must be today, {}, or earlier", x.today)));
    }
    let found = report::aging(x, args)?;
    same_currency(args, &found["currency"], &found["currencies"])
}

pub fn unpaid(x: &Cx, args: &Value) -> Out<Done> {
    check_unpaid(x, args)?;
    Ok(done("Money still to come in.", report::unpaid(x, args)?))
}

pub fn check_statement(x: &Cx, args: &Value) -> Out<()> {
    let found = report::statement(x, args)?;
    same_currency(args, &found["currency"], &found["currencies"])
}

pub fn statement(x: &Cx, args: &Value) -> Out<Done> {
    check_statement(x, args)?;
    Ok(done("The statement.", report::statement(x, args)?))
}

pub fn money_received(x: &Cx, args: &Value) -> Out<Done> {
    match pays::received(x, args) {
        Err(e) if e.1 == "bad.date" => Err(tell("`month` must be YYYY-MM")),
        out => out.map(|v| done(format!("{} payments in {}.", v["rows"].as_array().map_or(0, Vec::len), s(&v, "month")), v)),
    }
}

/// For the widgets: what is still to come in, in each currency, and what comes next.
pub fn glance(x: &Cx) -> Rpc {
    let home = report::home(x, &json!({}))?;
    let sums = |currency: &Value| docs::strip(x, &json!({ "currency": currency }));
    let money = home["aging"]["currencies"].as_array().into_iter().flatten().map(sums).collect::<Out<Vec<_>>>()?;
    let there = db::count(x.c, "SELECT count(*) FROM docs", [])? > 0;
    let mut soon = home["soon"].as_array().cloned().unwrap_or_default();
    let care = report::care_list(x, &json!({}))?["rows"].take();
    soon.retain(|r| !care.as_array().is_some_and(|c| c.iter().any(|f| f["doc_id"] == r["id"])));
    let rows: Vec<Value> = soon.iter().map(|r| Value::Object(given(r, &["id", "number", "contact", "due", "balance", "currency"]))).collect();
    Ok(json!({ "rev": db::rev(x.c)?, "today": x.today, "empty": !there, "money": money, "care": care, "soon": rows }))
}
