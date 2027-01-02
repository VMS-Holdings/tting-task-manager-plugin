//! What each action of a tool that changes something does. The card and the work are one plan, made again when it runs: when what
//! it would remove is no longer what the card said, nothing is removed.
use crate::amount::{CURRENCIES, Money};
use crate::answers::shown;
use crate::app::App;
use crate::ledger::{self, Bad, Entry};
use crate::rpc::{Out, Rpc, opt, s};
use crate::text::Texts;
use crate::tools::{BUDGET, EDIT, ENTRIES, LEARNED, LEARNED_ONES, OFFER, OFFERS, SAMPLE, SETTINGS, tell};
use crate::{cats, db, offers, sample};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Entries named on a card.
const NAMED: usize = 5;

type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

pub struct Plan<'a> {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
    pub work: Work<'a>,
}

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

pub struct Say<'a> {
    pub texts: &'a Texts,
    pub money: &'a Money,
}

impl Say<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(&self.money.lang, key, &[])
    }

    fn with(&self, key: &str, name: &str, value: impl ToString) -> String {
        self.texts.t(&self.money.lang, key, &[(name, value.to_string())])
    }

    fn target(&self, id: &str) -> String {
        if id == "total" { self.t("budget.total") } else { self.t(&format!("cat.{id}")) }
    }

    fn entry(&self, e: &Entry) -> String {
        let memo = if e.memo.is_empty() { self.t(&format!("cat.{}", e.category)) } else { e.memo.clone() };
        let sign = if e.kind == "income" { "+" } else { "" };
        format!("{} · {memo} · {sign}{}", e.date, self.money.show(e.amount))
    }
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// The reason a value was refused, and what it can be.
fn plain_bad(bad: &Bad, kind: &str) -> String {
    match bad.0 {
        "amount" if bad.1 == "bad.amount_top" => "`amount` is too large".into(),
        "amount" => "`amount` must not be 0, must have no more decimals than the currency, and only an expense may be below zero".into(),
        "date" => "`date` must be a real day as YYYY-MM-DD, from 2000 to 2099".into(),
        "time" => "`time` must be HH:MM, or left out".into(),
        "category" => format!("`category` of an {kind} must be one of: {}", cats::of(kind).join(", ")),
        "method" => "`method` must be cash, card or bank, or left out".into(),
        _ => "`kind` must be expense or income".into(),
    }
}

/// The fields of a tool as the screen sends them: `type` and an amount above zero.
fn read(v: &Value, money: &Money) -> Out<Entry> {
    let kind = opt(v, "kind").unwrap_or_else(|| "expense".into());
    let amount = v["amount"].as_f64().unwrap_or(0.0);
    let back = kind == "expense" && amount < 0.0;
    let mut row = v.clone();
    row["type"] = json!(if back { "refund" } else { kind.as_str() });
    row["amount"] = json!(if back { -amount } else { amount });
    ledger::read(&row, money).map_err(|bad| tell(bad.iter().map(|b| plain_bad(b, &kind)).collect::<Vec<_>>().join("; ")))
}

/// The offer with this id in any month that was read.
fn offer(app: &App, c: &Connection, money: &Money, id: &str) -> Out<offers::Offer> {
    for month in offers::months(c)? {
        let found = offers::of(c, money, &app.month(c, Some(&month))?, app.today())?;
        if let Some(o) = found.rows.into_iter().find(|o| o.id() == id) {
            return Ok(o);
        }
    }
    Err(tell(format!("There is no offer `{id}` now. Take the `id` from {OFFERS}.")))
}

/// What an action would do now. `say.money` has the language of the card, `money` the one of the app.
pub fn plan<'a>(app: &'a App, c: &Connection, (tool, action): (&str, &str), args: &'a Value, say: &Say) -> Out<Plan<'a>> {
    let money = app.money(c)?;
    let now = |work: Work<'a>| Ok(Plan { title: String::new(), rows: vec![], stamp: String::new(), work });
    match (tool, action) {
        (EDIT, "add") => {
            let rows = args["entries"].as_array().ok_or_else(|| tell("`entries` must be a list"))?;
            let mut new = vec![];
            let mut there = vec![];
            for (n, v) in rows.iter().enumerate() {
                let mut v = v.clone();
                let kind = opt(&v, "kind").unwrap_or_else(|| "expense".into());
                if opt(&v, "category").is_none() {
                    v["category"] = json!(ledger::learned(c, &kind, &ledger::clip(&s(&v, "memo")))?.unwrap_or_else(|| cats::other(&kind).into()));
                }
                let e = read(&v, &money).map_err(|f| tell(format!("Entry {}: {}. Nothing was added.", n + 1, f.1)))?;
                if args["allow_duplicate"] != true && ledger::is_there(c, &e.kind, &e.date, e.amount, &e.memo)? {
                    there.push(e);
                } else {
                    new.push(e);
                }
            }
            now(Box::new(move |c| {
                let ids = if new.is_empty() { vec![] } else { ledger::add(c, &money, &new, &ledger::batch())? };
                let added: Vec<Value> = new.iter().zip(&ids).map(|(e, id)| shown(&Entry { id: *id, ..e.clone() }, &money)).collect();
                let left: Vec<Value> = there.iter().map(|e| json!({ "date": e.date, "amount": money.plain(e.amount), "memo": e.memo })).collect();
                let more = if left.is_empty() { String::new() } else { format!(" {} already there and left out: add them with `allow_duplicate` only when the user says so.", left.len()) };
                done(format!("{} entries added.{more}", ids.len()), json!({ "ids": ids, "added": added, "already_there": left }))
            }))
        }
        (OFFER, "take") => {
            let o = offer(app, c, &money, &s(args, "offer"))?;
            if let Some(e) = o.twin.as_ref().filter(|_| args["allow_duplicate"] != true) {
                return Err(tell(format!("Entry {} may be the same thing: {} {} {}. Ask the user. If it is, use `mark` with `done`; if not, add `allow_duplicate`.", e.id, e.date, e.memo, money.show(e.amount))));
            }
            let mut v = o.entry();
            v["amount"] = json!(o.amount.map(|n| money.plain(n)));
            for k in ["amount", "date", "category", "method", "memo"] {
                if !args[k].is_null() {
                    v[k] = args[k].clone();
                }
            }
            if v["amount"].is_null() {
                return Err(tell("This offer has no amount. Ask the user for it and give `amount`."));
            }
            let e = read(&v, &money)?;
            now(Box::new(move |c| {
                let id = ledger::add(c, &money, std::slice::from_ref(&e), &ledger::batch())?[0];
                offers::take(c, &o.origin(), id)?;
                done("Entry added.", json!({ "entry": shown(&Entry { id, ..e }, &money) }))
            }))
        }
        (OFFER, "mark") => {
            let mark = s(args, "mark");
            let mut aside = vec![];
            for month in offers::months(c)? {
                aside.extend(offers::put_aside(c, &month)?);
            }
            let mut from = vec![];
            for id in args["offers"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                from.push(match aside.iter().find(|x| x.0 == id) {
                    Some(x) => x.1.clone(),
                    None => offer(app, c, &money, id)?.origin(),
                });
            }
            now(Box::new(move |c| {
                offers::mark(c, &from, &mark)?;
                done(format!("{} offers marked.", from.len()), json!({ "mark": mark }))
            }))
        }
        (EDIT, "update") => {
            let id = args["id"].as_i64().unwrap_or(0);
            let was = ledger::get(c, id)?.ok_or_else(|| tell(format!("No entry {id}. Take the `id` from {ENTRIES}.")))?;
            let mut v = shown(&was, &money);
            for (k, x) in args["set"].as_object().into_iter().flatten() {
                v[k] = x.clone();
            }
            if v["kind"] != json!(was.kind) && args["set"]["category"].is_null() {
                v["category"] = json!(cats::other(v["kind"].as_str().unwrap_or("expense")));
            }
            let e = read(&v, &money)?;
            now(Box::new(move |c| {
                ledger::update(c, id, &e)?;
                done("Entry changed.", json!({ "before": shown(&was, &money), "entry": shown(&Entry { id, ..e }, &money) }))
            }))
        }
        (EDIT, "delete") => {
            let mut ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
            ids.sort_unstable();
            ids.dedup();
            let mut found = vec![];
            for id in &ids {
                found.push(ledger::get(c, *id)?.ok_or_else(|| tell(format!("No entry {id}. Nothing was removed.")))?);
            }
            found.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
            let sum = |kind: &str| found.iter().filter(|e| e.kind == kind).map(|e| e.amount).sum::<i64>();
            let mut sums = vec![];
            for (kind, label) in [("expense", "type.expense"), ("income", "type.income")] {
                if found.iter().any(|e| e.kind == kind) {
                    sums.push(format!("{} {}", say.t(label), say.money.show(sum(kind))));
                }
            }
            let mut lines: Vec<String> = found.iter().take(NAMED).map(|e| say.entry(e)).collect();
            if found.len() > NAMED {
                lines.push(say.with("card.more", "n", found.len() - NAMED));
            }
            let rows = vec![
                (say.t("card.count"), say.with("card.entries", "n", found.len())),
                (say.t("card.sum"), sums.join(" · ")),
                (say.t("card.which"), lines.join("\n")),
            ];
            let work: Work = Box::new(move |c| {
                let n = ledger::delete(c, &ids)?;
                done(format!("{n} entries removed."), json!({ "removed": ids }))
            });
            Ok(Plan { title: say.t("card.delete"), rows, stamp: stamp(&found), work })
        }
        (BUDGET, "set") => {
            let target = s(args, "target");
            let amount = args["amount"].as_f64().and_then(|n| money.minor(n)).filter(|n| *n > 0);
            let amount = amount.ok_or_else(|| tell("`amount` must be above 0, with no more decimals than the currency has"))?;
            let before = ledger::budgets(c)?.into_iter().find(|b| b.target == target).map(|b| b.amount);
            now(Box::new(move |c| {
                ledger::set_budget(c, &money, &target, Some(amount), false)?;
                done("Budget set.", json!({ "target": target, "amount": money.plain(amount), "before": before.map(|n| money.plain(n)) }))
            }))
        }
        (BUDGET, "remove") => {
            let target = s(args, "target");
            let of = ledger::budgets(c)?.into_iter().find(|b| b.target == target).ok_or_else(|| tell(format!("There is no budget for `{target}`")))?;
            let rows = vec![(say.t("card.target"), say.target(&target)), (say.t("card.now"), say.money.show(of.amount))];
            let work: Work = Box::new(move |c| {
                ledger::set_budget(c, &money, &target, None, false)?;
                done("Budget removed.", json!({ "target": target }))
            });
            Ok(Plan { title: say.t("card.remove_budget"), rows, stamp: stamp(&of), work })
        }
        (SETTINGS, "set_currency") => {
            let cur = s(args, "currency");
            now(Box::new(move |c| {
                ledger::set_currency(c, &cur).map_err(|f| match f.1.as_str() {
                    "error.currency_fixed" => tell(format!("The currency cannot change once there is an entry or a budget. Sample entries count too: remove them with {SAMPLE}.")),
                    "error.currency" => tell(format!("`currency` must be one of: {}", CURRENCIES.join(", "))),
                    _ => f,
                })?;
                done("Currency set.", json!({ "currency": cur }))
            }))
        }
        (SAMPLE, "load") => now(Box::new(move |c| {
            let added = sample::load(c, &money, &app.env().texts, app.today())?;
            done(if added { "Sample entries added. They are made up." } else { "The sample is there already. Nothing was added." }, json!({ "added": added }))
        })),
        (SAMPLE, "clear") => {
            let n = sample::count(c)?;
            if n == (0, 0) {
                return Err(tell("There is no sample to remove."));
            }
            let rows = vec![(say.t("card.entries_label"), say.with("card.entries", "n", n.0)), (say.t("card.budgets_label"), say.with("card.budgets", "n", n.1))];
            let work: Work = Box::new(move |c| {
                sample::clear(c)?;
                done("Sample removed.", json!({ "entries": n.0, "budgets": n.1 }))
            });
            Ok(Plan { title: say.t("card.clear_sample"), rows, stamp: stamp(&n), work })
        }
        (LEARNED, "set") => {
            let (memo, category) = (ledger::clip(&s(args, "memo")), s(args, "category"));
            let kind = cats::kind(&category);
            let before = ledger::learned(c, kind, &memo)?;
            now(Box::new(move |c| {
                ledger::learn(c, kind, &memo, &category)?;
                db::bump(c)?;
                done("Remembered. Entries that are there stay as they are.", json!({ "memo": ledger::same(&memo), "kind": kind, "category": category, "before": before }))
            }))
        }
        (LEARNED, "forget") => {
            let (memo, kind) = (ledger::clip(&s(args, "memo")), opt(args, "kind").unwrap_or_else(|| "expense".into()));
            let before = ledger::learned(c, &kind, &memo)?.ok_or_else(|| tell(format!("No category is remembered for this memo as {kind}. Take the `memo` and `kind` from {LEARNED_ONES}.")))?;
            now(Box::new(move |c| {
                ledger::forget(c, &kind, &memo)?;
                db::bump(c)?;
                done("Forgotten. Entries that are there stay as they are.", json!({ "memo": ledger::same(&memo), "kind": kind, "before": before }))
            }))
        }
        _ => Err(tell("unknown action")),
    }
}
