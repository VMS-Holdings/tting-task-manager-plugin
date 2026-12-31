//! Invoices that are made again and again. A round is made once, even when the plugin was off on its day.
use crate::store::{Where, begin, change, exists, id_of, ids_of, join, json_of, like, page, problem, read, typed};
use crate::{dates, docs, mail, store};
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::rusqlite::{Connection, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env, db, now_ms};

const FROM_HOUR: u32 = 6;
const MOST_AT_ONCE: usize = 12;
/// Later than this, an invoice stays a draft whatever was chosen: a person looks first.
const LATE_DAYS: i64 = 2;
const MOST_ROUNDS: i64 = 40_000;

pub fn list(app: &App, a: &Value) -> Rpc {
    read(app, a, list_in)
}

pub fn get(app: &App, a: &Value) -> Rpc {
    read(app, a, get_in)
}

pub fn save(app: &App, a: &Value) -> Rpc {
    change(app, a, save_in)
}

pub fn status(app: &App, a: &Value) -> Rpc {
    change(app, a, status_in)
}

pub fn run(app: &App, a: &Value) -> Rpc {
    change(app, a, run_in)
}

pub fn delete(app: &App, a: &Value) -> Rpc {
    change(app, a, delete_in)
}

struct Plan {
    every: u32,
    unit: String,
    start: NaiveDate,
    until: Option<NaiveDate>,
}

impl Plan {
    fn at(&self, round: i64) -> Option<NaiveDate> {
        let day = dates::round(self.start, self.every, &self.unit, u32::try_from(round).ok()?)?;
        self.until.is_none_or(|end| day <= end).then_some(day)
    }

    /// The first round on `day` or later, or the one after the last.
    fn first_from(&self, day: NaiveDate) -> i64 {
        (0..MOST_ROUNDS).find(|n| self.at(*n).is_none_or(|d| d >= day)).unwrap_or(MOST_ROUNDS)
    }
}

struct Kept {
    id: i64,
    name: String,
    customer: i64,
    plan: Plan,
    status: String,
    then_do: String,
    doc: Value,
    next: i64,
    sample: bool,
    rev: i64,
    stopped_by: Option<String>,
}

fn kept(c: &Connection, id: i64) -> Out<Option<Kept>> {
    let sql = "SELECT name, customer_id, every, unit, start, until, status, then_do, doc, next_round, sample, rev, stopped_by FROM recurring WHERE id = ?1";
    type Raw = (Kept, String, Option<String>);
    let found: Option<Raw> = db::one(c, sql, [id], |r| {
        let plan = Plan { every: r.get(2)?, unit: r.get(3)?, start: NaiveDate::default(), until: None };
        let kept = Kept { id, name: r.get(0)?, customer: r.get(1)?, plan, status: r.get(6)?, then_do: r.get(7)?, doc: json_of(&r.get::<_, String>(8)?), next: r.get(9)?, sample: r.get(10)?, rev: r.get(11)?, stopped_by: r.get(12)? };
        Ok((kept, r.get(4)?, r.get(5)?))
    })?;
    let Some((mut kept, start, until)) = found else { return Ok(None) };
    kept.plan.start = dates::parse(&start)?;
    kept.plan.until = until.map(|d| dates::parse(&d)).transpose()?;
    Ok(Some(kept))
}

fn shown_status(k: &Kept) -> &str {
    if k.plan.at(k.next).is_none() { "ended" } else { &k.status }
}

/// The name of a field of the form, as a person reads it.
fn field_name(env: &Env, field: &str) -> String {
    if let Some(own) = field.strip_prefix("fields.") {
        return own.to_string();
    }
    let part = if ["name", "qty", "price", "tax", "total"].contains(&field) { "lines" } else { field };
    store::t(env, &format!("event.field.{part}"), &[])
}

/// Why the plugin paused it, for the screen.
fn why(env: &Env, k: &Kept) -> Value {
    match &k.stopped_by {
        Some(field) if k.status == "paused" => json!({ "why": "bad.recurring_stopped", "why_vars": { "field": field_name(env, field) } }),
        _ => json!({ "why": null }),
    }
}

const WHO: [&str; 6] = ["name", "tax_no", "bill_to", "ship_to", "email", "phone"];

/// The document with the customer as they are now, but for what was written for this one alone.
fn with_customer(c: &Connection, k: &Kept) -> Rpc {
    let mut doc = k.doc.clone();
    if let Some(now) = docs::customer(c, k.customer)? {
        let own = k.doc["who_own"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
        for key in WHO.into_iter().filter(|key| !own.contains(key)) {
            doc["who"][key] = now.who[key].clone();
        }
    }
    Ok(doc)
}

pub fn list_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let mut w = Where::default();
    if let Some(id) = id_of(&a["filter"]["customer"]) {
        w.add("r.customer_id = ?", [id.into()]);
    }
    let q = s(a, "q");
    if !q.is_empty() {
        w.add("r.name LIKE ? ESCAPE '\\' OR k.display LIKE ? ESCAPE '\\'", vec![Sql::Text(like(&q)); 2]);
    }
    let sql = format!("SELECT r.id, k.display, (SELECT max(date) FROM docs d WHERE d.recurring_id = r.id) FROM recurring r JOIN customers k ON k.id = r.customer_id {} ORDER BY r.name COLLATE NOCASE, r.id", w.text());
    let found: Vec<(i64, String, Option<String>)> = db::all(c, &sql, params_from_iter(&w.args), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let view = s(a, "view");
    let mut rows = vec![];
    for (id, customer_name, last) in found {
        let Some(k) = kept(c, id)? else { continue };
        let status = shown_status(&k);
        if !matches!(view.as_str(), "" | "all") && view != status {
            continue;
        }
        let mut row = json!({ "id": id, "name": k.name, "customer": k.customer, "customer_name": customer_name, "every": k.plan.every, "unit": k.plan.unit, "next": k.plan.at(k.next).map(dates::text), "status": status,
            "then_do": k.then_do, "total": k.doc["totals"]["total"], "last": last, "sample": k.sample, "rev": k.rev });
        join(&mut row, why(env, &k));
        rows.push(row);
    }
    let key = match s(a, "sort").as_str() {
        "customer" => "customer_name",
        "next" | "date" => "next",
        "status" => "status",
        "total" => "total",
        "last" => "last",
        _ => "name",
    };
    rows.sort_by(|x, y| match (x[key].as_i64(), y[key].as_i64()) {
        (Some(x), Some(y)) => x.cmp(&y),
        _ => x[key].as_str().unwrap_or_default().to_lowercase().cmp(&y[key].as_str().unwrap_or_default().to_lowercase()),
    });
    if a["desc"] == json!(true) {
        rows.reverse();
    }
    let total = rows.len() as i64;
    let (limit, offset) = page(a);
    let rows: Vec<Value> = rows.into_iter().skip(offset as usize).take(limit as usize).collect();
    Ok(json!({ "more": offset + (rows.len() as i64) < total, "rows": rows, "total": total }))
}

pub fn get_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let id = id_of(&a["id"]).ok_or_else(|| user("error.gone"))?;
    let k = kept(c, id)?.ok_or_else(|| user("error.gone"))?;
    let today = dates::today();
    let made = docs::rows(c, today, "WHERE d.recurring_id = ? ORDER BY d.date DESC, d.id DESC LIMIT 100", &[id.into()])?;
    let doc = docs::work(c, env, &with_customer(c, &k)?)?.doc;
    let mut out = json!({ "id": id, "rev": k.rev, "name": k.name, "customer": k.customer, "customer_name": doc["customer_name"], "every": k.plan.every.to_string(), "unit": k.plan.unit, "start": dates::text(k.plan.start), "until": k.plan.until.map(dates::text),
        "then_do": k.then_do, "doc": doc, "status": shown_status(&k), "next": k.plan.at(k.next).map(dates::text), "made": made, "past": k.plan.first_from(today), "sample": k.sample });
    join(&mut out, why(env, &k));
    Ok(out)
}

pub fn save_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    save_on(c, env, dates::today(), a)
}

pub fn save_on(c: &Connection, env: &Env, today: NaiveDate, a: &Value) -> Rpc {
    begin(c, env, None)?;
    let given = &a["recurring"];
    let id = id_of(&given["id"]);
    let old = id.map(|id| kept(c, id)).transpose()?.flatten();
    if id.is_some() {
        let rev = a["rev"].as_i64().or_else(|| given["rev"].as_i64()).unwrap_or(0);
        match &old {
            None => return Ok(json!({ "ok": false, "problems": [], "conflict": { "changed": [], "gone": true } })),
            Some(old) if old.rev != rev && a["force"] != json!(true) => return Ok(json!({ "ok": false, "problems": [], "conflict": { "changed": [], "gone": false } })),
            Some(_) => {}
        }
    }
    let mut problems = vec![];
    let name = s(given, "name");
    if name.is_empty() || name.chars().count() > 100 {
        problems.push(problem("name", None, if name.is_empty() { "bad.need" } else { "bad.long" }));
    }
    let every = typed(&given["every"]).parse::<u32>().ok().filter(|n| (1..=99).contains(n));
    if every.is_none() {
        problems.push(problem("every", None, "bad.every"));
    }
    let unit = s(given, "unit");
    if !["day", "week", "month", "year"].contains(&unit.as_str()) {
        problems.push(problem("unit", None, "bad.choice"));
    }
    let mut day = |key: &str, need: bool| {
        let text = s(given, key);
        if text.is_empty() && !need {
            return None;
        }
        dates::parse(&text).map_err(|e| problems.push(problem(key, None, if text.is_empty() { "bad.need" } else { &e.1 }))).ok()
    };
    let (start, until) = (day("start", true), day("until", false));
    if start.zip(until).is_some_and(|(from, to)| to < from) {
        problems.push(problem("until", None, "bad.until_before"));
    }
    let mut doc = given["doc"].clone();
    if !doc.is_object() {
        doc = json!({ "lines": [] });
    }
    doc["kind"] = json!("invoice");
    doc["id"] = Value::Null;
    doc["customer"] = if given["customer"].is_null() { doc["customer"].clone() } else { given["customer"].clone() };
    doc["date"] = json!(dates::text(start.unwrap_or(today)));
    if doc["terms"] == json!("own") {
        problems.push(problem("terms", None, "bad.terms_own"));
    }
    let mut w = docs::work(c, env, &doc)?;
    problems.append(&mut w.missing);
    problems.append(&mut w.problems);
    let (Some(every), Some(start), Some(customer), true) = (every, start, w.customer, problems.is_empty()) else { return Ok(json!({ "ok": false, "problems": problems })) };
    let plan = Plan { every, unit, start, until };
    let same = old.as_ref().is_some_and(|o| o.plan.every == plan.every && o.plan.unit == plan.unit && o.plan.start == plan.start);
    // Where it goes on: after the last day that has an invoice, when the days themselves change.
    let from = match &old {
        Some(old) if same => old.next,
        Some(old) => {
            let last: Option<String> = db::one(c, "SELECT max(date) FROM recurring_runs WHERE recurring_id = ?1", [old.id], |r| r.get(0))?.flatten();
            last.map(|d| dates::parse(&d)).transpose()?.map_or(0, |last| plan.first_from(dates::plus(last, 1)))
        }
        None => 0,
    };
    let stopped = old.as_ref().is_some_and(|o| o.stopped_by.is_some() && o.status == "paused");
    // The minute that comes would make these. A pause leaves them out when it ends.
    let comes_back = old.as_ref().is_none_or(|o| !same || stopped || o.status == "active" && o.plan.until != plan.until);
    let past = if comes_back { (plan.first_from(today) - from).max(0) } else { 0 };
    if past > 0 && !a["past"].is_boolean() {
        return Ok(json!({ "ok": false, "problems": [], "past": past }));
    }
    let next = if past > 0 && a["past"] == json!(false) { from + past } else { from };
    if let Some(old) = old.as_ref().filter(|_| !same) {
        c.execute("DELETE FROM recurring_runs WHERE recurring_id = ?1", [old.id])?;
    }
    let then_do = Some(s(given, "then_do")).filter(|t| ["draft", "sent", "mail"].contains(&t.as_str())).unwrap_or_else(|| "draft".into());
    // What is not the customer's own was written for this one alone.
    let now = docs::customer(c, customer)?.map_or(Value::Null, |k| k.who);
    let own: Vec<&str> = WHO.into_iter().filter(|key| s(&w.doc["who"], key) != s(&now, key)).collect();
    w.doc["who_own"] = json!(own);
    let at = now_ms();
    let id = match id {
        Some(id) => id,
        None => {
            c.execute("INSERT INTO recurring (name, customer_id, every, unit, start, doc, rev, created_at, updated_at) VALUES (?1, ?2, 1, 'month', '', '{}', 0, ?3, ?3)", (&name, customer, at))?;
            c.last_insert_rowid()
        }
    };
    c.execute(
        "UPDATE recurring SET name = ?2, customer_id = ?3, every = ?4, unit = ?5, start = ?6, until = ?7, then_do = ?8, doc = ?9, next_round = ?10, rev = rev + 1, updated_at = ?11, status = CASE WHEN ?12 THEN 'active' ELSE status END, stopped_by = NULL WHERE id = ?1",
        plugin_kit::rusqlite::params![id, name, customer, every, plan.unit, dates::text(start), until.map(dates::text), then_do, w.doc.to_string(), next, at, stopped],
    )?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id, "past": past }))
}

pub fn status_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let k = id_of(&a["id"]).map(|id| kept(c, id)).transpose()?.flatten().ok_or_else(|| user("error.gone"))?;
    let to = s(a, "to");
    if !["active", "paused"].contains(&to.as_str()) {
        return Err(user("bad.choice"));
    }
    let undo = store::Before::keep(c, &[("recurring", "id = ?1", json!(k.id))])?;
    // What fell in the pause is not made up for.
    let next = if to == "active" && k.status == "paused" && k.stopped_by.is_none() { k.next.max(k.plan.first_from(dates::today())) } else { k.next };
    c.execute("UPDATE recurring SET status = ?2, next_round = ?3, rev = rev + 1, updated_at = ?4, stopped_by = NULL WHERE id = ?1", (k.id, to, next, now_ms()))?;
    db::bump(c)?;
    Ok(json!({ "undo": undo.token(c)? }))
}

/// Makes the invoice of one day, or gives the field that is in the way. `sent`: it goes out of the draft state at once.
fn make(c: &Connection, env: &Env, k: &Kept, day: NaiveDate, sent: bool) -> Out<Result<(i64, String), String>> {
    let mut doc = with_customer(c, k)?;
    doc["date"] = json!(dates::text(day));
    doc["number"] = json!("");
    doc["number_auto"] = json!(true);
    doc["rev"] = json!(0);
    let out = docs::save_in(c, env, &json!({ "doc": doc }))?;
    let Some(id) = out["id"].as_i64().filter(|_| out["ok"] == json!(true)) else {
        return Ok(Err(out["problems"][0]["field"].as_str().unwrap_or("lines").to_string()));
    };
    c.execute("UPDATE docs SET recurring_id = ?2, sample = ?3 WHERE id = ?1", (id, k.id, k.sample))?;
    if sent {
        docs::status_in(c, env, &json!({ "ids": [id], "to": "sent" }))?;
    }
    Ok(Ok((id, s(&out, "number"))))
}

pub fn run_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let k = id_of(&a["id"]).map(|id| kept(c, id)).transpose()?.flatten().ok_or_else(|| user("error.gone"))?;
    let (id, number) = make(c, env, &k, dates::today(), k.then_do == "sent")?.map_err(|_| user("bad.recurring_blocked"))?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id, "number": number }))
}

pub fn remove(c: &Connection, id: i64) -> Out<usize> {
    c.execute("DELETE FROM recurring_runs WHERE recurring_id = ?1", [id])?;
    c.execute("UPDATE docs SET recurring_id = NULL WHERE recurring_id = ?1", [id])?;
    Ok(c.execute("DELETE FROM recurring WHERE id = ?1", [id])?)
}

pub fn delete_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let mut deleted = 0;
    for id in ids_of(&a["ids"]) {
        deleted += remove(c, id)?;
    }
    if deleted > 0 {
        db::bump(c)?;
    }
    Ok(json!({ "deleted": deleted }))
}

/// What one look at the clock made.
#[derive(Default, Debug, PartialEq)]
pub struct Made {
    pub n: usize,
    pub late: usize,
    /// Invoices to send by mail.
    pub mail: Vec<i64>,
    /// The name of what was paused, and of the field that is in the way.
    pub stopped: Vec<(String, String)>,
}

/// Makes the rounds whose day has come, the longest waiting first.
pub fn made_on(c: &Connection, env: &Env, now: NaiveDateTime) -> Out<Made> {
    let day = if now.time() >= NaiveTime::from_hms_opt(FROM_HOUR, 0, 0).unwrap_or_default() { now.date() } else { dates::plus(now.date(), -1) };
    let ids: Vec<i64> = db::all(c, "SELECT id FROM recurring WHERE status = 'active' ORDER BY id", [], |r| r.get(0))?;
    let mut waiting = vec![];
    for id in ids {
        let Some(k) = kept(c, id)? else { continue };
        let days: Vec<(i64, NaiveDate)> = (k.next..).take(MOST_AT_ONCE).map_while(|n| Some((n, k.plan.at(n)?))).take_while(|(_, d)| *d <= day).collect();
        waiting.extend(days.into_iter().map(|(n, d)| (d, id, n)));
    }
    waiting.sort_unstable();
    let mut out = Made::default();
    for (day, id, round) in waiting.into_iter().take(MOST_AT_ONCE) {
        let Some(k) = kept(c, id)?.filter(|k| k.next == round && k.status == "active") else { continue };
        if !exists(c, "recurring_runs WHERE recurring_id = ?1 AND round = ?2", &[id.into(), round.into()])? {
            let late = (now.date() - day).num_days() > LATE_DAYS;
            match make(c, env, &k, day, k.then_do == "sent" && !late)? {
                Ok((doc, _)) => {
                    c.execute("INSERT INTO recurring_runs (recurring_id, round, date, doc_id) VALUES (?1, ?2, ?3, ?4)", (id, round, dates::text(day), doc))?;
                    out.n += 1;
                    out.late += usize::from(late);
                    if k.then_do == "mail" && !late {
                        out.mail.push(doc);
                    }
                }
                Err(field) => {
                    // A person has to look at it, and it would fail each minute.
                    c.execute("UPDATE recurring SET status = 'paused', stopped_by = ?2, rev = rev + 1, updated_at = ?3 WHERE id = ?1", (id, &field, now_ms()))?;
                    out.stopped.push((k.name, field_name(env, &field)));
                    continue;
                }
            }
        }
        c.execute("UPDATE recurring SET next_round = ?2, rev = rev + 1, updated_at = ?3 WHERE id = ?1", (id, round + 1, now_ms()))?;
    }
    if out.n > 0 || !out.stopped.is_empty() {
        db::bump(c)?;
    }
    Ok(out)
}

pub fn tick(app: &App) -> Out<()> {
    let env = app.env();
    let mut made = Made::default();
    app.write(|c| {
        store::sweep(c, &env)?;
        made = made_on(c, &env, Local::now().naive_local())?;
        Ok(Value::Null)
    })?;
    if made.n > made.late {
        app.host.notify("notice.recurring", json!({ "n": made.n - made.late }));
    }
    if made.late > 0 {
        app.host.notify("notice.recurring_late", json!({ "n": made.late }));
    }
    for (name, field) in &made.stopped {
        app.host.notify("notice.recurring_stopped", json!({ "name": name, "field": field }));
    }
    let failed = made.mail.iter().filter(|id| !matches!(send(app, **id), Ok(true))).count();
    if failed > 0 {
        app.host.notify("notice.recurring_mail", json!({ "n": failed }));
    }
    Ok(())
}

/// Sends the mail of an invoice as the mail screen would with nothing changed. False: there is nobody to send it to.
fn send(app: &App, id: i64) -> Out<bool> {
    let draft = mail::draft(app, &json!({ "what": "doc", "id": id }))?;
    if draft["connected"] != json!(true) || draft["to"].as_array().is_none_or(Vec::is_empty) {
        return Ok(false);
    }
    let attach: Vec<&Value> = draft["attach"].as_array().into_iter().flatten().filter(|f| f["on"] == json!(true)).map(|f| &f["key"]).collect();
    let sent = mail::send(app, &json!({ "what": "doc", "id": id, "to": draft["to"], "cc": draft["cc"], "bcc": draft["bcc"], "subject": draft["subject"], "body": draft["body"], "attach": attach }))?;
    Ok(sent["mail"]["status"] != json!("failed"))
}
