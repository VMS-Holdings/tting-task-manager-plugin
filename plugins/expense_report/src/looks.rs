//! What the reading tools answer with.
use crate::app::Act;
use crate::model::{self, Data, Expense};
use crate::rpc::Rpc;
use crate::state::{self, View};
use crate::tools::{self, MOST, done, tell};
use crate::{dates, db, journal, limits, receipts, reports, review, setup, words};
use serde_json::{Value, json};

pub fn look(a: &Act<'_>, name: &str, args: &Value) -> Rpc {
    for k in ["from", "to", "on"] {
        if args[k].as_str().is_some_and(|d| dates::parse(d).is_none()) {
            return Err(tell(format!("`{k}` must be a day as YYYY-MM-DD")));
        }
    }
    if !args["id"].is_null() && args.as_object().is_some_and(|o| o.len() > 1) {
        return Err(tell("`id` goes alone: leave the other arguments out"));
    }
    match name {
        tools::EXPENSES => expenses(a, args),
        tools::LINES => lines(a, args),
        tools::REPORTS => all_reports(a, args),
        tools::JOURNAL => entries(a, args),
        tools::CATEGORIES => categories(a, args),
        tools::RECEIPTS => {
            let jobs = receipts::jobs(a.c)?;
            done(format!("{} receipts.", jobs.len()), json!({ "user_agreed": a.data()?.ai_notice, "receipts": jobs }))
        }
        tools::SHOP_RULES => {
            let d = a.data()?;
            let rules: Vec<Value> = d.rules.iter().map(|r| json!({ "id": r.id, "shop": r.shop, "category": r.category, "category_name": r.category.map(|c| d.full_name(c)), "memo": r.memo })).collect();
            done(format!("{} rules.", rules.len()), json!({ "rules": rules }))
        }
        tools::PEOPLE => done("The people.", json!({ "people": state::people(&a.data()?) })),
        tools::CARDS => {
            let d = a.data()?;
            done("The cards.", json!({ "cards": d.cards.iter().map(|c| card(&d, c)).collect::<Vec<_>>() }))
        }
        tools::FIELDS => done("The extra fields.", json!({ "fields": setup::fields(a.c)? })),
        tools::FORMS => done("The forms.", json!({ "forms": setup::forms(a.c)? })),
        _ => status(a),
    }
}

pub fn card(d: &Data, c: &model::Card) -> Value {
    json!({ "last4": c.last4, "name": c.name, "kind": c.kind, "person": c.person, "person_name": c.person.map(|p| name_of(d, p)) })
}

pub fn name_of(d: &Data, id: i64) -> &str {
    d.person(id).map_or("", |p| &p.name)
}

pub fn brief(a: &Act<'_>, v: &View, e: &Expense) -> Value {
    let (d, calc) = (&v.d, v.calc(e.id));
    let (broken, odd) = review::reasons(a, d, e, &calc);
    json!({ "id": e.id, "rev": e.rev, "state": d.state(e), "report": e.report, "shop": e.shop, "kind": e.kind, "amount": e.amount, "currency": e.currency, "base": e.base, "date": e.date, "time": e.time,
        "method": e.method, "person": e.person, "person_name": name_of(d, e.person), "category": e.category, "category_name": d.category_name(e), "memo": e.memo, "people": e.attendees.len(), "refund_amount": calc.refund,
        "receipts": e.receipts.len(), "broken": broken, "odd": odd, "sample": e.sample })
}

/// The part of a list that is asked for, how long all of it is, and what comes after.
fn part(args: &Value, d: &Data, name: &str, all: Vec<Value>) -> Rpc {
    let count = all.len();
    let skip = usize::try_from(args["skip"].as_i64().unwrap_or(0)).unwrap_or(0).min(count);
    let found: Vec<Value> = all.into_iter().skip(skip).take(MOST).collect();
    let more = count - skip - found.len();
    let mut out = json!({ "count": count, "more": more, "base_currency": d.base });
    out[name] = json!(found);
    done(format!("{count} found.{}", if more > 0 { format!(" {more} more after these; use skip.") } else { String::new() }), out)
}

struct Wanted<'a> {
    args: &'a Value,
    text: String,
}

impl<'a> Wanted<'a> {
    fn new(args: &'a Value) -> Self {
        Wanted { args, text: words::fold(args["text"].as_str().unwrap_or_default().trim()) }
    }

    fn day(&self, day: &str) -> bool {
        self.args["from"].as_str().is_none_or(|f| day >= f) && self.args["to"].as_str().is_none_or(|t| !day.is_empty() && day <= t)
    }

    fn text(&self, all: &[&str]) -> bool {
        self.text.is_empty() || all.iter().any(|t| words::fold(t).contains(&self.text))
    }

    fn number(&self, key: &str, is: Option<i64>) -> bool {
        self.args[key].as_i64().is_none_or(|n| is == Some(n))
    }

    fn word(&self, key: &str, is: &str) -> bool {
        self.args[key].as_str().is_none_or(|t| t == is)
    }

    fn flag(&self, key: &str, is: bool) -> bool {
        self.args[key].as_bool().is_none_or(|b| b == is)
    }
}

fn expenses(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let d = &v.d;
    if let Some(id) = args["id"].as_i64() {
        return one_expense(a, &v, id);
    }
    let w = Wanted::new(args);
    let fits = |e: &&Expense| {
        let s = d.state(e);
        (args["state"].is_null() && s != "trash" || args["state"] == s)
            && w.day(&e.date)
            && w.text(&[&e.shop, &e.memo])
            && (w.number("category", e.category) || w.number("category", e.category.and_then(|c| d.category(c)?.parent)))
            && w.word("method", &e.method)
            && w.number("person", Some(e.person))
            && w.number("report", e.report)
            && w.flag("refund", e.refund)
            && w.flag("broken", !v.calc(e.id).violations.is_empty())
    };
    part(args, d, "expenses", d.expenses.iter().filter(fits).map(|e| brief(a, &v, e)).collect())
}

fn one_expense(a: &Act<'_>, v: &View, id: i64) -> Rpc {
    let d = &v.d;
    let e = d.expense(id).ok_or_else(|| tell(format!("No expense {id}.")))?;
    let history = db::all(a.c, "SELECT at, who, what, field, before, after FROM history WHERE expense = ?1 ORDER BY id DESC LIMIT 200", [id], |r| {
        Ok(json!({ "at": r.get::<_, i64>(0)?, "who": r.get::<_, String>(1)?, "what": r.get::<_, String>(2)?, "field": r.get::<_, String>(3)?, "before": r.get::<_, String>(4)?, "after": r.get::<_, String>(5)? }))
    })?;
    let files = db::all(a.c, "SELECT f.id, f.name, f.type, f.size FROM receipts r JOIN files f ON f.id = r.file WHERE r.expense = ?1 ORDER BY r.sort", [id], |r| {
        Ok(json!({ "id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "type": r.get::<_, String>(2)?, "size": r.get::<_, i64>(3)? }))
    })?;
    // A mark counts only while both are still what they were when it was made.
    let marked = |(x, y): &(i64, i64), print: &String| d.expense(*x).zip(d.expense(*y)).is_some_and(|(x, y)| limits::pair_print(x, y) == *print);
    let mut not_same: Vec<i64> = d.not_same.iter().filter(|(pair, print)| (pair.0 == id || pair.1 == id) && marked(pair, print)).map(|(pair, _)| if pair.0 == id { pair.1 } else { pair.0 }).collect();
    not_same.sort_unstable();
    let (broken, odd) = review::reasons(a, d, e, &v.calc(id));
    let entry = (d.state(e) == "approved").then(|| journal::json(d, &journal::entry(d, e)));
    let mut expense = v.expense(e);
    expense["person_name"] = json!(name_of(d, e.person));
    for x in expense["attendees"].as_array_mut().into_iter().flatten() {
        x["name"] = json!(x["person"].as_i64().map(|p| name_of(d, p)));
    }
    done(format!("Expense {id}."), json!({ "expense": expense, "broken": broken, "odd": odd, "files": files, "not_same": not_same, "history": history, "entry": entry }))
}

fn lines(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let w = Wanted::new(args);
    let text = |l: &Value, k: &str| l[k].as_str().unwrap_or_default().to_string();
    let found = state::lines(&d)
        .into_iter()
        .filter(|l| w.word("state", &text(l, "state")) && w.day(&text(l, "date")) && w.text(&[&text(l, "shop")]) && w.word("last4", &text(l, "last4")) && w.number("person", l["person"].as_i64()))
        .collect();
    part(args, &d, "lines", found)
}

fn all_reports(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    if let Some(id) = args["id"].as_i64() {
        let r = v.d.report(id).ok_or_else(|| tell(format!("No report {id}.")))?;
        let mut out = reports::get(a, &json!({ "id": id }))?;
        out["expenses"] = v.d.of_report(id).iter().map(|e| brief(a, &v, e)).collect();
        out["entries"] = journal::list(a, &json!({ "report": id }))?["rows"].clone();
        if r.state == "draft" {
            out["blocks"] = json!(reports::blocks(a, &v, r)?);
        }
        return done(format!("Report {id}."), out);
    }
    let w = Wanted::new(args);
    let text = |r: &Value, k: &str| r[k].as_str().unwrap_or_default().to_string();
    let in_days = |r: &Value| (args["from"].is_null() && args["to"].is_null()) || w.day(r["submitted_on"].as_str().or(r["to"].as_str()).unwrap_or_default());
    let found = state::reports(a, &v)?
        .into_iter()
        .filter(|r| w.word("state", &text(r, "state")) && in_days(r) && w.text(&[&text(r, "title"), &text(r, "submitter")]) && w.flag("broken", r["violations"].as_i64() > Some(0)))
        .collect();
    part(args, &v.d, "reports", found)
}

fn entries(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    if let Some(id) = args["report"].as_i64().filter(|id| d.report(*id).is_none()) {
        return Err(tell(format!("No report {id}.")));
    }
    let all = journal::list(a, args)?;
    let mut out = part(args, &d, "entries", all["rows"].as_array().cloned().unwrap_or_default())?;
    out["result"]["debit"] = all["debit"].clone();
    out["result"]["credit"] = all["credit"].clone();
    Ok(out)
}

fn categories(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    if args["usage"].is_null() {
        if !args["person"].is_null() || !args["on"].is_null() {
            return Err(tell("`person` and `on` go with `usage`"));
        }
        return done(format!("{} categories.", d.categories.len()), json!({ "base_currency": d.base, "categories": state::categories(&d) }));
    }
    let mut asked = args.clone();
    asked["category"] = args["usage"].clone();
    done("How much of the limit is used.", setup::usage(a, &asked)?)
}

fn status(a: &Act<'_>) -> Rpc {
    let mut out = state::overview(a)?;
    let d = a.data()?;
    out["settings"]["currencies"] = Value::Null;
    out["rules"] = state::policy(&d);
    out["me"] = json!({ "id": d.me(), "name": name_of(&d, d.me()) });
    done("What is waiting and how it is set.", out)
}
