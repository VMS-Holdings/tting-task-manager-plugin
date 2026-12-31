//! What an assistant can do here: the same data and actions as the screen, with the same checks. No tool asks a model.
//! What cannot be taken back shows a card first. The card and the work are one plan, made again when it runs: when the entries
//! are no longer the ones on the card, nothing is removed.
use crate::amount::{CURRENCIES, Money};
use crate::app::App;
use crate::ledger::{self, Bad, Entry};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, opt, s};
use crate::text::Texts;
use crate::{cats, day, offers, sample};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const MONTH: &str = "household_budget_month";
const ENTRIES: &str = "household_budget_entries";
const OFFERS: &str = "household_budget_offers";
const EDIT: &str = "household_budget_edit";
const MONTH_TOTAL: &str = "household_budget_month_total";
const PERIOD_TOTAL: &str = "household_budget_period_total";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 2] = [MONTH_TOTAL, PERIOD_TOTAL];
const MOST: usize = 100;
/// Entries named on a card.
const NAMED: usize = 5;

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false }
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

const ACTS: [Act; 10] = [
    act("add", "Adds 1 to 100 entries and gives their ids. An entry that is already there (same day, amount and memo) is left out and named in `already_there`. Paying a credit card bill is not an entry: what was bought with the card is.", &["entries"], &["allow_duplicate"]),
    act("update", "Changes the given fields of one entry.", &["id", "set"], &[]),
    asks(act("delete", "Removes 1 to 100 entries.", &["ids"], &[])),
    act("take_offer", "Makes an entry of one offer from household_budget_offers, when the user wants it. Give `amount` when the offer has none: ask the user for it. An offer with `may_be` is refused unless the user says it is another thing: then add `allow_duplicate`.", &["offer"], &["amount", "date", "category", "method", "memo", "allow_duplicate"]),
    act("mark_offers", "Says what becomes of offers without making an entry: `done` when the user does not want them or says `may_be` is the same thing, `apart` when it is not the same, `open` to offer them again.", &["offers", "mark"], &[]),
    act("set_budget", "Sets the budget of a month, the same for every month. Gives the amount before.", &["target", "amount"], &[]),
    asks(act("remove_budget", "Removes one budget.", &["target"], &[])),
    act("set_currency", "Sets the currency. Refused once there is an entry or a budget.", &["currency"], &[]),
    act("load_sample", "Fills in two made-up months to look around.", &[], &[]),
    asks(act("clear_sample", "Removes the made-up entries and budgets. The person's own stay.", &[], &[])),
];

fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn one_of(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn categories() -> Vec<&'static str> {
    cats::EXPENSE.iter().chain(&cats::INCOME).copied().collect()
}

fn fields() -> Value {
    json!({
        "kind": one_of(&["expense", "income"], "Default expense."),
        "date": text("YYYY-MM-DD."),
        "time": { "type": ["string", "null"], "description": "HH:MM, only when it is known." },
        "amount": { "type": "number", "description": "In the usual notation of the currency, such as 12000 won or 12.5 dollars. Money given back is an expense below zero." },
        "category": one_of(&categories(), "Of the same kind: household_budget_month lists the ids with their names."),
        "method": { "type": ["string", "null"], "enum": ["cash", "card", "bank", null], "description": "Only when it is known." },
        "memo": text("What it was for or where, in a few words. At most 60 characters."),
    })
}

pub fn list(outside: bool) -> Vec<Value> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
    let lines: Vec<String> = acts
        .iter()
        .map(|a| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        })
        .collect();
    let mut targets = vec!["total"];
    targets.extend(cats::EXPENSE);
    let all = json!({
        "entries": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(fields(), &["date", "amount"]), "description": "Without a category, the one the user chose for the same memo before is taken, else `other`." },
        "allow_duplicate": { "type": "boolean", "description": "Adds entries although the same ones are there." },
        "id": { "type": "integer", "description": "Of one entry, from household_budget_entries." },
        "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "Of entries, from household_budget_entries." },
        "set": schema(fields(), &[]),
        "target": one_of(&targets, "`total` for the whole month, or an expense category."),
        "amount": { "type": "number", "exclusiveMinimum": 0, "description": "In the usual notation of the currency. Of a budget: for a month." },
        "offer": text("The `id` of one offer, from household_budget_offers."),
        "offers": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": MOST, "description": "The `id`s of offers, from household_budget_offers." },
        "mark": one_of(&offers::MARKS, "What becomes of them."),
        "date": fields()["date"], "category": fields()["category"], "method": fields()["method"], "memo": fields()["memo"],
        "currency": one_of(&CURRENCIES, "The currency of every amount."),
    });
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut edit = json!({ "name": EDIT, "description": format!("Changes the household budget.\n{}", lines.join("\n")), "inputSchema": schema(Value::Object(props), &["action"]),
        "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    vec![
        json!({ "name": MONTH, "annotations": { "readOnlyHint": true }, "inputSchema": schema(json!({ "month": text("YYYY-MM. Default: this month.") }), &[]),
            "description": "One month of the household budget in numbers: income, spending, the comparison with the month before, the forecast for the end of the month, what may be spent a day, spending by category, the state of each budget, and `facts` that stand out. Also the currency, the category ids with their names, and whether made-up sample entries are mixed in (`sample`)." }),
        json!({ "name": ENTRIES, "annotations": { "readOnlyHint": true },
            "description": "Finds entries, the newest first, at most 100. `more` tells how many were left out. Money given back is an expense below zero.",
            "inputSchema": schema(json!({
                "from": text("First day, YYYY-MM-DD. Default: the first day of this month."), "to": text("Last day, YYYY-MM-DD. Default: the last day of this month, or of the month of `from`."),
                "category": one_of(&categories(), "Only this category."), "kind": one_of(&["expense", "income"], "Only this kind."), "text": text("Words in the memo."),
            }), &[]) }),
        edit,
        json!({ "name": OFFERS, "annotations": { "readOnlyHint": true }, "inputSchema": schema(json!({ "month": text("YYYY-MM. Default: this month.") }), &[]),
            "description": "What the user's other plugins know of a month that is not in the budget yet. `offers`: subscription payments, money received for invoices and things bought, each a possible entry. `may_be` is an entry that may already be the same thing: ask the user. `planned_subscriptions`: payments of the month not written down yet, and `left_after` is what stays of the total budget once they are paid. Those in `unsure` look like an entry and are in no sum. `put_aside`: offers the user did not want. `read_on`: the plugin did not answer now, and this is from that day. Nothing here is an entry until the user agrees." }),
        json!({ "name": MONTH_TOTAL, "annotations": { "readOnlyHint": true }, "inputSchema": schema(json!({ "month": text("YYYY-MM. Default: this month.") }), &[]),
            "description": "Only the sums of one month, always without the made-up sample: `income` and `expense`, whole numbers in the smallest unit of `currency` (1250 is 12.50 dollars, or 1250 won). Money given back lowers `expense`. For budgets, categories, the forecast or a comparison take household_budget_month." }),
        json!({ "name": PERIOD_TOTAL, "annotations": { "readOnlyHint": true },
            "description": "Only the sums of the days from `from` to `to`, both counted, always without the made-up sample: `income` and `expense`, whole numbers in the smallest unit of `currency` (1250 is 12.50 dollars, or 1250 won), and `entries`, how many there are. With 0 entries nothing was written down for those days. For the entries themselves take household_budget_entries.",
            "inputSchema": schema(json!({ "from": text("First day, YYYY-MM-DD."), "to": text("Last day, YYYY-MM-DD.") }), &["from", "to"]) }),
    ]
}

/// The action a call names, once its arguments fit it.
fn act_of(args: &Value) -> Out<&'static Act> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|a| a.name).join(", "))))?;
    let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
    if let Some((k, _)) = args.as_object().into_iter().flatten().find(|(k, _)| *k != "action" && !takes.contains(&k.as_str())) {
        return Err(tell(format!("`{name}` does not take `{k}`. It takes: {}", takes.join(", "))));
    }
    let empty = |v: &Value| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) || v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(Map::is_empty);
    match act.needs.iter().find(|k| empty(&args[**k])) {
        Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
        None => Ok(act),
    }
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

fn shown(e: &Entry, money: &Money) -> Value {
    json!({ "id": e.id, "kind": e.kind, "date": e.date, "time": e.time, "amount": money.plain(e.amount), "category": e.category, "method": e.method, "memo": e.memo, "sample": e.sample })
}

fn month(app: &App, c: &Connection, money: &Money, args: &Value) -> Rpc {
    let m = app.month(c, opt(args, "month").as_deref()).map_err(|_| tell("`month` must be YYYY-MM"))?;
    let texts = app.env().texts;
    let names = |kind: &str| cats::of(kind).iter().map(|id| json!({ "id": id, "name": texts.t(&money.lang, &format!("cat.{id}"), &[]) })).collect::<Vec<_>>();
    let plain = |n: i64| money.plain(n);
    let compare = m.before_any.then(|| {
        json!({ "before": plain(m.before), "difference": plain(m.spend - m.before),
            "with": if m.now.is_some() { "the month before, until the same day" } else { "the whole month before" } })
    });
    let budgets: Vec<Value> = m
        .bars()
        .iter()
        .map(|b| {
            let n = |k: &str| plain(b[k].as_i64().unwrap_or(0));
            json!({ "target": b["target"], "budget": n("budget"), "spent": n("spent"), "percent": b["percent"], "left": n("left"), "over": b["over"] })
        })
        .collect();
    let by: Vec<Value> = m.shares().iter().map(|x| json!({ "category": x["id"], "amount": plain(x["amount"].as_i64().unwrap_or(0)), "percent": x["percent"] })).collect();
    let (entries, sample_budgets) = sample::count(c)?;
    Ok(json!({ "summary": format!("{}: spending {}, income {}.", m.name, money.show(m.spend), money.show(m.income)), "result": {
        "month": m.name, "today": day::write(app.today()), "currency": money.cur, "income": plain(m.income), "spending": plain(m.spend), "net": plain(m.income - m.spend),
        "compare": compare, "forecast": m.forecast().map(plain), "may_spend_a_day": m.a_day().map(plain), "by_category": by, "budgets": budgets,
        "facts": m.facts(money).iter().map(|f| f.plain(money)).collect::<Vec<_>>(), "sample": entries + sample_budgets > 0,
        "categories": { "expense": names("expense"), "income": names("income") } } }))
}

fn entries(app: &App, c: &Connection, money: &Money, args: &Value) -> Rpc {
    let date = |k: &str| opt(args, k).map(|d| day::read(&d).ok_or_else(|| tell(format!("`{k}` must be a day as YYYY-MM-DD")))).transpose();
    let from = date("from")?;
    let to = date("to")?.unwrap_or_else(|| day::last_of(from.unwrap_or_else(|| app.today())));
    let from = from.unwrap_or_else(|| day::month(&day::month_of(app.today().min(to))).map_or(to, |x| x.0));
    if from > to {
        return Err(tell("`from` is after `to`"));
    }
    let (category, kind, words) = (opt(args, "category"), opt(args, "kind"), opt(args, "text").map(|t| ledger::same(&t)));
    let fits = |e: &Entry| {
        category.as_ref().is_none_or(|x| *x == e.category)
            && kind.as_ref().is_none_or(|x| *x == e.kind)
            && words.as_ref().is_none_or(|w| w.split(' ').all(|w| ledger::same(&e.memo).contains(w)))
    };
    let found: Vec<Entry> = ledger::between(c, from, to)?.into_iter().filter(fits).collect();
    let some: Vec<Value> = found.iter().take(MOST).map(|e| shown(e, money)).collect();
    let more = found.len() - some.len();
    Ok(json!({ "summary": format!("{} entries from {} to {}{}.", some.len(), day::write(from), day::write(to), if more > 0 { format!(", {more} more left out") } else { String::new() }),
        "result": { "from": day::write(from), "to": day::write(to), "currency": money.cur, "entries": some, "more": more } }))
}

fn offered(app: &App, c: &Connection, money: &Money, args: &Value) -> Rpc {
    let m = app.month(c, opt(args, "month").as_deref()).map_err(|_| tell("`month` must be YYYY-MM"))?;
    offers::refresh(app, &m.name)?;
    let found = offers::of(c, money, &m, app.today())?;
    let rows: Vec<Value> = found
        .rows
        .iter()
        .map(|o| {
            json!({ "id": o.id(), "plugin": o.source.id, "name": o.name, "amount": o.amount.map(|n| money.plain(n)), "entry": o.entry(), "may_be": o.twin.as_ref().map(|e| shown(e, money)) })
        })
        .collect();
    let planned = found.planned.as_ref().map(|p| {
        json!({ "count": p.count, "amount": money.plain(p.amount), "left_after": p.left.map(|n| money.plain(n)), "already_written": p.written,
            "unsure": { "count": p.unsure, "amount": money.plain(p.unsure_amount) } })
    });
    let aside: Vec<Value> = offers::put_aside(c, &m.name)?.into_iter().map(|(id, _, name)| json!({ "id": id, "name": name })).collect();
    let sums = found.json();
    Ok(json!({ "summary": format!("{} offers for {}.", rows.len(), m.name), "result": { "month": m.name, "currency": money.cur, "offers": rows, "planned_subscriptions": planned,
        "left_out_other_currency": sums["other"], "read_on": sums["late"], "put_aside": aside } }))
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

/// The sums other plugins get, with a line that says them.
fn total(money: &Money, days: &str, sums: Value) -> Rpc {
    let show = |k: &str| money.show(sums[k].as_i64().unwrap_or(0));
    done(format!("{days}: income {}, spending {}, without sample entries.", show("income"), show("expense")), sums)
}

fn month_total(app: &App, money: &Money, args: &Value) -> Rpc {
    let sums = app.month_total(args)?;
    total(money, &s(&sums, "month"), sums)
}

fn period_total(app: &App, money: &Money, args: &Value) -> Rpc {
    let sums = app.period_total(args)?;
    let (from, to) = (s(&sums, "from"), s(&sums, "to"));
    if from > to {
        return Err(tell("`from` is after `to`"));
    }
    total(money, &format!("{from} to {to}"), sums)
}

type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

struct Plan<'a> {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work<'a>,
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

struct Say<'a> {
    texts: &'a Texts,
    money: &'a Money,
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

fn target_of(args: &Value) -> Out<String> {
    let target = s(args, "target");
    if ledger::is_target(&target) { Ok(target) } else { Err(tell(format!("`target` must be total or one of: {}", cats::EXPENSE.join(", ")))) }
}

/// What an action would do now. `say.money` has the language of the card, `money` the one of the app.
fn plan<'a>(app: &'a App, c: &Connection, act: &Act, args: &'a Value, say: &Say) -> Out<Plan<'a>> {
    let money = app.money(c)?;
    let now = |work: Work<'a>| Ok(Plan { title: String::new(), rows: vec![], stamp: String::new(), work });
    match act.name {
        "add" => {
            let rows = args["entries"].as_array().ok_or_else(|| tell("`entries` must be a list"))?;
            if rows.len() > MOST {
                return Err(tell(format!("At most {MOST} entries at a time")));
            }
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
        "take_offer" => {
            let o = offer(app, c, &money, &s(args, "offer"))?;
            if let Some(e) = o.twin.as_ref().filter(|_| args["allow_duplicate"] != true) {
                return Err(tell(format!("Entry {} may be the same thing: {} {} {}. Ask the user. If it is, use `mark_offers` with `done`; if not, add `allow_duplicate`.", e.id, e.date, e.memo, money.show(e.amount))));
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
        "mark_offers" => {
            let mark = s(args, "mark");
            if !offers::MARKS.contains(&mark.as_str()) {
                return Err(tell(format!("`mark` must be one of: {}", offers::MARKS.join(", "))));
            }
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
        "update" => {
            let id = args["id"].as_i64().unwrap_or(0);
            let was = ledger::get(c, id)?.ok_or_else(|| tell(format!("No entry {id}. Take the `id` from {ENTRIES}.")))?;
            let mut v = shown(&was, &money);
            for (k, x) in args["set"].as_object().ok_or_else(|| tell("`set` must be an object"))? {
                if fields().get(k).is_none() {
                    return Err(tell(format!("`set` does not take `{k}`")));
                }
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
        "delete" => {
            let mut ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
            ids.sort_unstable();
            ids.dedup();
            if ids.is_empty() || ids.len() > MOST {
                return Err(tell(format!("`ids` must hold 1 to {MOST} entry ids")));
            }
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
        "set_budget" => {
            let target = target_of(args)?;
            let amount = args["amount"].as_f64().and_then(|n| money.minor(n)).filter(|n| *n > 0);
            let amount = amount.ok_or_else(|| tell("`amount` must be above 0, with no more decimals than the currency has"))?;
            let before = ledger::budgets(c)?.into_iter().find(|b| b.target == target).map(|b| b.amount);
            now(Box::new(move |c| {
                ledger::set_budget(c, &money, &target, Some(amount), false)?;
                done("Budget set.", json!({ "target": target, "amount": money.plain(amount), "before": before.map(|n| money.plain(n)) }))
            }))
        }
        "remove_budget" => {
            let target = target_of(args)?;
            let of = ledger::budgets(c)?.into_iter().find(|b| b.target == target).ok_or_else(|| tell(format!("There is no budget for `{target}`")))?;
            let rows = vec![(say.t("card.target"), say.target(&target)), (say.t("card.now"), say.money.show(of.amount))];
            let work: Work = Box::new(move |c| {
                ledger::set_budget(c, &money, &target, None, false)?;
                done("Budget removed.", json!({ "target": target }))
            });
            Ok(Plan { title: say.t("card.remove_budget"), rows, stamp: stamp(&of), work })
        }
        "set_currency" => {
            let cur = s(args, "currency");
            now(Box::new(move |c| {
                ledger::set_currency(c, &cur).map_err(|f| match f.1.as_str() {
                    "error.currency_fixed" => tell("The currency cannot change once there is an entry or a budget. Sample entries count too: remove them with `clear_sample`."),
                    "error.currency" => tell(format!("`currency` must be one of: {}", CURRENCIES.join(", "))),
                    _ => f,
                })?;
                done("Currency set.", json!({ "currency": cur }))
            }))
        }
        "load_sample" => now(Box::new(move |c| {
            let added = sample::load(c, &money, &app.env().texts, app.today())?;
            done(if added { "Sample entries added. They are made up." } else { "The sample is there already. Nothing was added." }, json!({ "added": added }))
        })),
        "clear_sample" => {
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
        _ => Err(tell("unknown action")),
    }
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let mut c = app.db()?;
    let money = app.money(&c)?;
    match name {
        MONTH => return month(app, &c, &money, args),
        ENTRIES => return entries(app, &c, &money, args),
        OFFERS => return offered(app, &c, &money, args),
        MONTH_TOTAL => return month_total(app, &money, args),
        PERIOD_TOTAL => return period_total(app, &money, args),
        EDIT => {}
        _ => return Err(tell(format!("unknown tool: {name}"))),
    }
    let act = act_of(args)?;
    if outside && act.asks {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    let texts = app.env().texts;
    let tx = c.transaction()?;
    let plan = plan(app, &tx, act, args, &Say { texts: &texts, money: &money })?;
    if act.asks && given != Some(&json!(plan.stamp)) {
        return Err(tell(if given.is_some() {
            "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    let out = (plan.work)(&tx)?;
    tx.commit()?;
    Ok(out)
}

/// A locale key as words: the screen's own faults can reach a tool too.
fn plain(app: &App, f: Fault) -> Fault {
    match f.1.as_str() {
        "bad.month" => tell("`month` must be YYYY-MM"),
        "bad.date" => tell("`from` and `to` must both be days as YYYY-MM-DD"),
        key if key.strip_prefix("error.").is_some_and(|k| !k.contains(' ')) => Fault(f.0, app.env().texts.t("en", key, &[])),
        _ => f,
    }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|f| plain(app, f))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        if name != EDIT {
            return Err(tell(format!("unknown tool: {name}")));
        }
        let c = app.db()?;
        let texts = app.env().texts;
        let money = Money { lang: lang.into(), ..app.money(&c)? };
        let plan = plan(app, &c, act_of(args)?, args, &Say { texts: &texts, money: &money })?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    make().map_err(|f| plain(app, f))
}
