//! What an assistant can do here: the same data and actions as the screen, with the same checks. No tool asks a model.
//! What cannot be taken back shows a card first. The card and the work are one plan, made again when it runs: when what it would
//! touch is no longer what the card showed, nothing is done.
use crate::amount::{CURRENCIES, Money};
use crate::app::App;
use crate::cycle::{Unit, round};
use crate::rpc::{Fault, Out, Rpc, opt, s};
use crate::shape::{fits, schema, tell, ticks};
use crate::subs::{self, Bad, Book, Payment, Sub};
use crate::text::Texts;
use crate::{cats, day, finder, review, sample};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

pub const OVERVIEW: &str = "subscriptions_overview";
pub const LIST: &str = "subscriptions_list";
pub const RATES: &str = "subscriptions_rates";
const MONTH_PAYMENTS: &str = "subscriptions_month_payments";
pub const EDIT: &str = "subscriptions_edit";
pub const RATE: &str = "subscriptions_edit_rate";
pub const SETTINGS: &str = "subscriptions_settings";
pub const SAMPLE: &str = "subscriptions_sample";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 1] = [MONTH_PAYMENTS];
const MOST: usize = 60;
const MOST_DECIDED: usize = 20;
const MOST_LISTED: usize = 100;
/// Subscriptions named on a card.
const NAMED: usize = 5;

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may: &[], asks: false, covers }
}

const fn may(mut a: Act, may: &'static [&'static str]) -> Act {
    a.may = may;
    a
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

struct Edit {
    name: &'static str,
    does: &'static str,
    acts: &'static [Act],
}

static EDITS: [Edit; 4] = [
    Edit { name: EDIT, does: "Changes the user's subscriptions and other payments that come round again.", acts: &[
        may(act("add", "Adds 1 to 60 subscriptions and gives their ids. Only payments that come round again, never something bought once. One whose name and currency are there already is left out and named in `already_there`.", &["subs"], &["subs.save"]), &["allow_duplicate"]),
        act("update", "Changes the given fields of one subscription.", &["id", "set"], &["subs.update", "subs.usage"]),
        may(act("decide", "Notes for 1 to 20 subscriptions what the user decided, and gives how much less goes out in a year. Use `to_cancel` and `cancelled` only when the user says they will cancel or did. It cancels nothing at the service itself: the user has to do that there.", &["ids", "to"], &["subs.decide"]), &["cancelled_on"]),
        asks(act("delete", "Removes 1 to 60 subscriptions. One the user cancelled is better set to `cancelled`, so the money saved still counts.", &["ids"], &["subs.delete"])),
    ] },
    Edit { name: RATE, does: "Changes the exchange rates that subscriptions_rates gives. Without a rate, subscriptions in that currency are left out of the sums.", acts: &[
        act("set", "Notes the rate of one other currency. Gives the rate before. Only a rate the user gave: never make one up.", &["currency", "rate"], &["rates.save"]),
        act("remove", "Removes the rate of one other currency and gives it back.", &["currency"], &["rates.save"]),
    ] },
    Edit { name: SETTINGS, does: "The user's choices for all subscriptions.", acts: &[
        asks(act("set_currency", "Sets the main currency, in which everything is added up. The exchange rates noted before are removed.", &["currency"], &["currency.set"])),
    ] },
    Edit { name: SAMPLE, does: "The made-up subscriptions to look around with.", acts: &[
        act("load", "Fills them in. Refused when there are any subscriptions.", &[], &["sample.load"]),
        asks(act("clear", "Removes them. The user's own stay.", &[], &["sample.clear"])),
    ] },
];

const LEFT_OUT: [(&str, &str); 13] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("clock.set", "Puts another day in place of today, for the pictures of the plugin's page and the tests. No button does it."),
    ("find", "Has a model pick the subscriptions out of a text. The assistant reads the text itself and calls subscriptions_edit."),
    ("find.stop", "Stops that search."),
    ("draft.save", "Keeps what the person is writing in the box until they come back to it."),
    ("line.take", "Makes a row to check from a line the search left out. The assistant reads the line itself and calls subscriptions_edit."),
    ("file.read", "Takes the text of a file the person dropped on the screen into the box, once."),
    ("sum", "Adds up rows the person has not saved yet. What is saved is in subscriptions_overview."),
    ("subs.undo", "Takes back what the person has just saved on the screen, which only the running plugin remembers. The assistant corrects or removes with subscriptions_edit."),
    ("subs.undecide", "Takes back the decision just made on the screen, from a copy only the open screen holds. The assistant decides again with subscriptions_edit."),
    ("review.run", "Has a model group subscriptions that do the same job and write a sentence about each. The assistant does that itself, from `worth_a_look` of subscriptions_overview."),
    ("review.stop", "Stops that look."),
    ("sample.text", "Gives a made-up statement to try the search of the screen with."),
];

/// Every table: the tools that read it, the ones that change it, and why something is missing.
const DATA: [(&str, &[&str], &[&str], &str); 3] = [
    ("settings", &[OVERVIEW, RATES], &[SETTINGS], "The main currency is the person's. The rest is the plugin's own: the language and the settings of the app, a counter of changes, the last id, the text being written in the box with the rows found in it, and the groups and sentences of the last look."),
    ("subs", &[LIST, OVERVIEW, MONTH_PAYMENTS], &[EDIT, SAMPLE], ""),
    ("rates", &[RATES, OVERVIEW], &[RATE, SETTINGS], ""),
];

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn one_of(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}

fn up_to(letters: usize, about: &str) -> Value {
    json!({ "type": "string", "maxLength": letters, "description": format!("{about} At most {letters} characters.") })
}

fn fields() -> Value {
    json!({
        "name": up_to(subs::NAME, "What the user calls it."),
        "note": up_to(subs::NOTE, "What it is for or whose it is."),
        "category": one_of(&cats::ALL, "Default other. subscriptions_overview gives the ids with their names."),
        "amount": { "type": "number", "exclusiveMinimum": 0, "description": "Of one payment, in the usual notation of its currency, such as 17000 won or 12.5 dollars." },
        "currency": one_of(&CURRENCIES, "Default: the main currency."),
        "every": { "type": "integer", "minimum": 1, "maximum": 99, "description": "With `unit`: 3 and month is every three months. Default 1." },
        "unit": one_of(&Unit::NAMES, "Default month."),
        "next_payment": { "type": ["string", "null"], "description": "YYYY-MM-DD. For a trial, the day of the first payment. Without autorenew, the day it ends. A past day of a payment is counted on to the next one. Null when it is not known: do not guess it." },
        "trial": { "type": "boolean", "description": "Free now, paid from `next_payment` on. Default false." },
        "autorenew": { "type": "boolean", "description": "Default true. False when it ends by itself on `next_payment`." },
        "remind": { "type": "integer", "enum": subs::REMINDS, "description": "Days before the payment the app gives a notice. 0: none. Default 7." },
        "usage": { "type": ["string", "null"], "enum": ["often", "sometimes", "rarely", null], "description": "How much the user uses it, only when the user said so." },
        "url": up_to(subs::URL, "Where the user cancels it, http or https. Only one the user gave."),
    })
}

fn props() -> Value {
    json!({
        "subs": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(fields(), &["name", "amount"]) },
        "allow_duplicate": { "type": "boolean", "description": "Adds them although the same name is there. Only when the user says so." },
        "id": { "type": "integer", "description": "Of one subscription, from subscriptions_list." },
        "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "Of subscriptions, from subscriptions_list." },
        "set": schema(fields(), &[]),
        "to": one_of(&subs::DECISIONS, "`keep`: looked at and kept. `to_cancel`: will be cancelled, still paid until then. `cancelled`: was cancelled. `active`: in use again."),
        "cancelled_on": text("The day the user cancelled, YYYY-MM-DD, not after today. Only with `to` `cancelled`. Without it: today, or the day noted before."),
        "currency": one_of(&CURRENCIES, "Three letters."),
        "rate": { "type": "number", "exclusiveMinimum": 0, "description": "What one unit of `currency` is in the main currency, such as 1400 for a dollar in won. At most 6 decimals." },
    })
}

impl Edit {
    /// `None` outside the app when a person would have to approve everything it does.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let all = props();
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut tool = json!({ "name": self.name, "description": format!("{}\n{}", self.does, acts.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
        if !outside {
            tool["covers"] = json!(self.covers());
        }
        if !asking.is_empty() {
            tool["ask"] = json!(asking);
        }
        Some(tool)
    }

    fn covers(&self) -> Vec<&'static str> {
        let mut all: Vec<&str> = self.acts.iter().flat_map(|a| a.covers).copied().collect();
        all.dedup();
        all
    }

    fn act_of(&self, args: &Value) -> Out<&'static Act> {
        let name = args["action"].as_str().unwrap_or_default();
        let act = self.acts.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
        let all = props();
        let takes = Map::from_iter(["action"].iter().chain(act.needs).chain(act.may).map(|k| (k.to_string(), all.get(k).cloned().unwrap_or_else(|| text("")))));
        fits(&schema(Value::Object(takes), act.needs), args, name)?;
        Ok(act)
    }
}

fn edit_of(name: &str) -> Out<&'static Edit> {
    EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))
}

pub fn contract() -> Value {
    let asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "asks": asks, "left_out": Map::from_iter(LEFT_OUT.map(|(m, why)| (m.to_string(), json!(why)))), "data": data })
}

fn looks() -> [(&'static str, &'static [&'static str], &'static str, Value); 4] {
    [
        (OVERVIEW, &["state"], "The user's subscriptions in numbers: what goes out a month and a year, what a trial adds when it ends, the payments of the next 7 and 30 days and what is left this month, the next twelve months, the share of each category, what cancelling saved, and facts that help decide what to stop. Also the main currency and the exchange rates, the category ids with their names, what is left out of the sums for want of a rate (`left_out_no_rate`), and how many are made-up samples (`sample`): tell the user about those two.", schema(json!({}), &[])),
        (LIST, &["state"], "Finds subscriptions, the next payment first, at most 100. `more` tells how many were left out. `a_month` and `a_year` are in the main currency, null without an exchange rate.",
            schema(json!({
                "status": one_of(&subs::STATUSES, "Only these. Default: all."), "category": one_of(&cats::ALL, "Only this category."), "text": text("Letters in the name or the note."),
            }), &[])),
        (RATES, &["state"], "The main currency, in which everything is added up, and the exchange rates the user noted: `rate` is what one unit of `currency` is in the main currency, null when it is missing. `used`: a subscription is paid in that currency. A rate stays as the user wrote it and does not follow the market.", schema(json!({}), &[])),
        (MONTH_PAYMENTS, &[], "Every payment of one calendar month, past and coming, by day, always without the made-up samples and without subscriptions that were cancelled or do not renew. A payment of the past has the price of today too, so it is not proof of what was paid when the price has changed. Nothing is known of payments before the day the user wrote for a subscription. `rows`: `name`, `date`, `amount` as a whole number in the smallest unit of its `currency` (1250 is 12.50 dollars, or 1250 won), and `id`, which names the subscription and the day and is not an id for subscriptions_edit. Do not add up different currencies. For sums, or the next 7 or 30 days, take subscriptions_overview.",
            schema(json!({ "month": text("YYYY-MM.") }), &["month"])),
    ]
}

pub fn list(outside: bool) -> Vec<Value> {
    let look = |(name, covers, about, takes)| {
        let mut tool = json!({ "name": name, "annotations": { "readOnlyHint": true }, "description": about, "inputSchema": takes });
        if !outside {
            tool["covers"] = json!(covers);
        }
        tool
    };
    looks().into_iter().map(look).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect()
}

/// Without what is null at the top or in a new subscription, which is how some assistants leave a field out.
fn given(args: &Value) -> Value {
    let kept = |v: &Value| Value::Object(v.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect());
    let mut out = kept(args);
    for sub in out.get_mut("subs").and_then(Value::as_array_mut).into_iter().flatten().filter(|x| x.is_object()) {
        *sub = kept(sub);
    }
    out
}

/// The reason a value was refused, and what it can be.
fn plain_bad(bad: &Bad) -> String {
    match bad.1 {
        "bad.name" => "`name` must not be empty".into(),
        "bad.amount_top" => "`amount` is too large".into(),
        "bad.amount" => "`amount` must be above 0, with no more decimals than the currency has. Ask the user when it is not known".into(),
        "bad.currency" => format!("`currency` must be one of: {}", CURRENCIES.join(", ")),
        "bad.cycle" => "`every` must be a whole number from 1 to 99, and `unit` day, week, month or year".into(),
        "bad.trial_date" => "a trial needs `next_payment`, the day of its first payment".into(),
        "bad.trial_past" => "`next_payment` of a trial must be after today".into(),
        "bad.end_date" => "without `autorenew`, `next_payment` must be the day it ends".into(),
        "bad.date" => "`next_payment` must be a real day as YYYY-MM-DD, or null".into(),
        "bad.url" => "`url` must be an address that starts with http:// or https://".into(),
        _ => format!("`category` must be one of: {}", cats::ALL.join(", ")),
    }
}

/// The fields of a tool as the screen sends them.
fn item(v: &Value) -> Value {
    let mut out = v.clone();
    out["date"] = v["next_payment"].clone();
    out
}

fn bad(all: &[Bad]) -> Fault {
    tell(all.iter().map(plain_bad).collect::<Vec<_>>().join("; "))
}

fn of_currency(sub: &Sub, book: &Book) -> Money {
    Money { cur: sub.currency.into(), lang: book.money.lang.clone() }
}

/// The fields a tool takes, with their values now.
fn as_fields(x: &Sub, book: &Book) -> Value {
    json!({ "name": x.name, "note": x.note, "category": x.category, "amount": of_currency(x, book).plain(x.amount), "currency": x.currency,
        "every": x.cycle.every, "unit": x.cycle.unit.name(), "next_payment": x.next(book.today).map(day::write), "trial": x.on_trial(book.today),
        "autorenew": x.autorenew, "remind": x.remind, "usage": x.usage, "url": x.url })
}

fn shown(x: &Sub, book: &Book) -> Value {
    let mut v = as_fields(x, book);
    let full = book.sub_json(x);
    let plain = |k: &str| full[k].as_i64().map(|n| book.money.plain(n));
    let more = json!({
        "id": x.id, "status": x.status, "ended": full["ended"], "kept_on": full["kept_on"], "to_cancel_on": full["to_cancel_on"], "cancelled_on": full["cancelled_on"],
        "amount_before": x.was_amount.map(|n| of_currency(x, book).plain(n)), "a_month": plain("month"), "a_year": plain("year"),
        "saved_a_year": plain("saved_year"), "saved_so_far": plain("saved_so_far"), "maybe_paid_since_deciding": full["maybe_paid"], "sample": x.sample,
    });
    v.as_object_mut().into_iter().for_each(|o| o.extend(more.as_object().cloned().unwrap_or_default()));
    v
}

fn payments(list: &[Payment], book: &Book) -> Value {
    let one = |p: &Payment| {
        json!({ "date": day::write(p.date), "id": p.sub.id, "name": p.sub.name, "amount": of_currency(p.sub, book).plain(p.sub.amount), "currency": p.sub.currency,
            "first_after_trial": p.after_trial() })
    };
    json!({ "count": list.len(), "sum": book.money.plain(subs::sum(list)), "payments": list.iter().take(MOST_LISTED).map(one).collect::<Vec<_>>(), "more": list.len().saturating_sub(MOST_LISTED) })
}

fn overview(app: &App, c: &Connection, book: &Book) -> Rpc {
    let texts = app.env().texts;
    let plain = |n: i64| book.money.plain(n);
    let name = |id: &str| texts.t(&book.money.lang, &format!("cat.{id}"), &[]);
    let named = |ids: &[i64]| book.subs.iter().filter(|x| ids.contains(&x.id)).map(|x| json!({ "id": x.id, "name": x.name, "currency": x.currency })).collect::<Vec<_>>();
    let totals = book.totals();
    let (month, year) = (round(totals.month), round(totals.month * 12.0));
    let (saved, so_far) = book.saved();
    let (months, peak) = book.months();
    let left = book.left();
    let shares: Vec<Value> = book.shares().iter().map(|(id, m, percent)| json!({ "category": id, "a_month": plain(*m), "percent": percent })).collect();
    let fact = |x: &Sub, f: &review::Fact| {
        let mut v = f.json();
        if let review::Fact::PriceUp { from, to, .. } = f {
            (v["from"], v["to"]) = (of_currency(x, book).plain(*from), of_currency(x, book).plain(*to));
        }
        v
    };
    let facts: Vec<Value> = review::targets(book)
        .iter()
        .filter(|(_, facts)| !facts.is_empty())
        .map(|(x, facts)| json!({ "id": x.id, "name": x.name, "a_year": book.year(x).map(plain), "facts": facts.iter().map(|f| fact(x, f)).collect::<Vec<_>>() }))
        .collect();
    let rates: Vec<Value> = book.others().iter().map(|(cur, rate, used)| json!({ "currency": cur, "rate": rate.map(in_units), "used": used })).collect();
    let sample = book.subs.iter().filter(|x| x.sample).count();
    let mut summary = format!("{} a month, {} a year.", book.money.show(month), book.money.show(year));
    if !totals.no_rate.is_empty() {
        summary += &format!(" {} left out: no exchange rate.", totals.no_rate.len());
    }
    if sample > 0 {
        summary += &format!(" {sample} of the subscriptions are made-up samples.");
    }
    Ok(json!({ "summary": summary, "result": {
        "today": day::write(book.today), "currency": book.money.cur, "count": book.subs.iter().filter(|x| x.goes_on()).count(),
        "a_month": plain(month), "a_year": plain(year), "a_month_more_after_trials": totals.trial_month.map(|m| plain(round(m))),
        "next_7_days": payments(&book.within(7), book), "next_30_days": payments(&book.within(30), book),
        "left_this_month": { "count": left.len(), "sum": plain(subs::sum(&left)) },
        "next_12_months": months.iter().map(|(m, n)| json!({ "month": m, "sum": plain(*n) })).collect::<Vec<_>>(), "largest_month": peak,
        "by_category": shares, "saved_by_cancelling": { "a_year": plain(saved), "so_far": plain(so_far) },
        "worth_a_look": facts, "overlaps": review::overlaps(app, c, book)?, "left_out_no_rate": named(&totals.no_rate), "no_payment_day": named(&book.no_date()),
        "rates": rates, "categories": cats::ALL.map(|id| json!({ "id": id, "name": name(id) })), "sample": sample } }))
}

fn listed(book: &Book, args: &Value) -> Rpc {
    let (status, category, words) = (opt(args, "status"), opt(args, "category"), opt(args, "text").map(|t| t.to_lowercase()));
    let fits = |x: &&Sub| {
        status.as_ref().is_none_or(|v| v == x.status)
            && category.as_ref().is_none_or(|v| v == x.category)
            && words.as_ref().is_none_or(|w| x.name.to_lowercase().contains(w) || x.note.to_lowercase().contains(w))
    };
    let found: Vec<&Sub> = book.in_order().into_iter().filter(fits).collect();
    let more = found.len().saturating_sub(MOST_LISTED);
    let some: Vec<Value> = found.iter().take(MOST_LISTED).map(|x| shown(x, book)).collect();
    done(
        format!("{} subscriptions{}.", some.len(), if more > 0 { format!(", {more} more left out") } else { String::new() }),
        json!({ "currency": book.money.cur, "subs": some, "more": more }),
    )
}

fn rates(book: &Book) -> Rpc {
    let all: Vec<Value> = book.others().iter().map(|(cur, rate, used)| json!({ "currency": cur, "rate": rate.map(in_units), "used": used })).collect();
    let missing = all.iter().filter(|r| r["rate"].is_null()).count();
    let more = if missing > 0 { format!(" {missing} missing: ask the user for them.") } else { String::new() };
    done(format!("The main currency is {}. {} other currencies.{more}", book.money.cur, all.len()), json!({ "currency": book.money.cur, "rates": all }))
}

fn in_units(micro: i64) -> f64 {
    micro as f64 / 1e6
}

fn month_payments(app: &App, args: &Value) -> Rpc {
    let found = app.month_payments(args).map_err(|f| if f.1 == "bad.date" { tell("`month` must be YYYY-MM") } else { f })?;
    done(format!("{} payments in {}.", found["rows"].as_array().map_or(0, Vec::len), s(&found, "month")), found)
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
    lang: &'a str,
}

impl Say<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }

    fn n(&self, key: &str, n: impl ToString) -> String {
        self.texts.t(self.lang, key, &[("n", n.to_string())])
    }

    fn sub(&self, x: &Sub) -> String {
        let money = Money { cur: x.currency.into(), lang: self.lang.into() };
        let unit = x.cycle.unit.name();
        let often = if x.cycle.every == 1 { self.t(&format!("card.{unit}_one")) } else { self.n(&format!("card.{unit}"), x.cycle.every) };
        format!("{} · {} · {often}", x.name, money.show(x.amount))
    }
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// The ids of a call, each once.
fn ids_of(args: &Value) -> Vec<i64> {
    let mut ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn found(book: &Book, ids: &[i64]) -> Out<Vec<Sub>> {
    ids.iter().map(|id| book.subs.iter().find(|x| x.id == *id).cloned().ok_or_else(|| tell(format!("No subscription {id}. Take ids from {LIST}. Nothing was changed.")))).collect()
}

/// What an action would do now.
fn plan<'a>(app: &'a App, book: &'a Book, (tool, act): (&str, &str), args: &'a Value, say: &Say) -> Out<Plan<'a>> {
    let now = |work: Work<'a>| Ok(Plan { title: String::new(), rows: vec![], stamp: String::new(), work });
    match (tool, act) {
        (EDIT, "add") => {
            let mut new: Vec<Sub> = vec![];
            let mut there = vec![];
            for (n, v) in args["subs"].as_array().into_iter().flatten().enumerate() {
                let read = subs::read(&item(v), &book.money, book.today, None).map_err(|b| bad(&b));
                let sub = read.map_err(|f| tell(format!("Subscription {}: {}. Nothing was added.", n + 1, f.1)))?;
                let same = |x: &&Sub| x.currency == sub.currency && finder::same(&x.name) == finder::same(&sub.name);
                match book.subs.iter().find(same).filter(|_| args["allow_duplicate"] != true) {
                    Some(x) => there.push(shown(x, book)),
                    None => new.push(sub),
                }
            }
            now(Box::new(move |c| {
                let ids = if new.is_empty() { vec![] } else { subs::add(c, &book.money, &new, &subs::batch())? };
                let added: Vec<Value> = new.into_iter().zip(&ids).map(|(x, id)| shown(&Sub { id: *id, ..x }, book)).collect();
                let more = if there.is_empty() { String::new() } else { format!(" {} already there and left out: change them with `update`, or add them with `allow_duplicate` when the user says so.", there.len()) };
                done(format!("{} subscriptions added.{more}", ids.len()), json!({ "ids": ids, "added": added, "already_there": there }))
            }))
        }
        (EDIT, "update") => {
            let id = args["id"].as_i64().unwrap_or(0);
            let was = found(book, &[id])?.remove(0);
            let mut v = as_fields(&was, book);
            for (k, x) in args["set"].as_object().into_iter().flatten() {
                v[k] = x.clone();
            }
            let sub = subs::read(&item(&v), &book.money, book.today, Some(&was)).map_err(|b| bad(&b))?;
            now(Box::new(move |c| {
                subs::put(c, &sub, "")?;
                crate::db::bump(c)?;
                done("Subscription changed.", json!({ "before": shown(&was, book), "sub": shown(&sub, book) }))
            }))
        }
        (EDIT, "decide") => {
            let (to, ids) = (s(args, "to"), ids_of(args));
            if ids.len() > MOST_DECIDED {
                return Err(tell(format!("`ids` must hold 1 to {MOST_DECIDED} to decide on")));
            }
            let on = opt(args, "cancelled_on").map(|d| day::read(&d).filter(|d| *d <= book.today).ok_or_else(|| tell("`cancelled_on` must be a day as YYYY-MM-DD, not after today"))).transpose()?;
            if on.is_some() && to != "cancelled" {
                return Err(tell("`cancelled_on` goes only with `to` `cancelled`"));
            }
            found(book, &ids)?;
            now(Box::new(move |c| {
                let (_, mut subs) = subs::decide(c, &ids, &to, book.today)?;
                for sub in subs.iter_mut().filter(|_| on.is_some()) {
                    sub.cancelled_on = on;
                    subs::put(c, sub, "")?;
                }
                let less = book.cut_of(&subs).map(|n| book.money.plain(n));
                let key = if ["to_cancel", "cancelled"].contains(&to.as_str()) { "less_a_year" } else { "goes_on_a_year" };
                let more = if to == "to_cancel" { " Nothing is cancelled at the service itself: the user has to do that there." } else { "" };
                done(format!("Noted.{more}"), json!({ "currency": book.money.cur, key: less, "subs": subs.iter().map(|x| shown(x, book)).collect::<Vec<_>>() }))
            }))
        }
        (EDIT, "delete") => {
            let ids = ids_of(args);
            let found = found(book, &ids)?;
            let mut lines: Vec<String> = found.iter().take(NAMED).map(|x| say.sub(x)).collect();
            if found.len() > NAMED {
                lines.push(say.n("card.more", found.len() - NAMED));
            }
            let rows = vec![(say.t("card.count"), found.len().to_string()), (say.t("card.which"), lines.join("\n"))];
            let work: Work = Box::new(move |c| {
                let n = subs::delete(c, &ids)?;
                done(format!("{n} subscriptions removed."), json!({ "removed": ids }))
            });
            Ok(Plan { title: say.t("card.delete"), rows, stamp: stamp(&found), work })
        }
        (SETTINGS, "set_currency") => {
            let was = &book.money.cur;
            let to = subs::pick(&CURRENCIES, &s(args, "currency")).unwrap_or_default();
            if to == was {
                return Err(tell(format!("The main currency is {to} already. Nothing was changed.")));
            }
            let rates: Vec<String> = book.rates.iter().map(|(cur, n)| format!("1 {cur} = {} {was}", subs::rate_text(*n, say.lang))).collect();
            let gone = if rates.is_empty() { say.t("card.none") } else { rates.join("\n") };
            let rows = vec![(say.t("card.currency"), format!("{was} → {to}")), (say.t("card.rates"), gone)];
            let work: Work = Box::new(move |c| {
                subs::set_currency(c, &book.money, to)?;
                done("Main currency set.", json!({ "currency": to, "before": was, "rates_removed": rates_json(book) }))
            });
            Ok(Plan { title: say.t("card.set_currency"), rows, stamp: stamp(&(was, to, &book.rates)), work })
        }
        (RATE, act) => {
            let cur = subs::pick(&CURRENCIES, &s(args, "currency")).unwrap_or_default();
            let was = book.rate(cur);
            if cur == book.money.cur {
                return Err(tell(format!("{cur} is the main currency and needs no rate")));
            }
            let rate = subs::read_rate(&args["rate"], "en");
            if act == "set" && rate.is_none() {
                return Err(tell("`rate` must be a number above 0 with at most 6 decimals"));
            }
            if act == "remove" && was.is_none() {
                return Err(tell(format!("There is no rate for {cur}. Nothing was changed.")));
            }
            now(Box::new(move |c| {
                subs::set_rate(c, &book.money, cur, rate)?;
                done(if rate.is_some() { "Rate noted." } else { "Rate removed." }, json!({ "currency": cur, "in": book.money.cur, "rate": rate.map(in_units), "before": was.map(in_units) }))
            }))
        }
        (SAMPLE, "load") => now(Box::new(move |c| {
            let ids = sample::load(c, &book.money, &app.env().texts, book.today)?;
            done("Made-up subscriptions added.", json!({ "ids": ids }))
        })),
        (SAMPLE, "clear") => {
            let found: Vec<&Sub> = book.subs.iter().filter(|x| x.sample).collect();
            if found.is_empty() {
                return Err(tell("There is no sample to remove."));
            }
            let work: Work = Box::new(move |c| {
                let n = sample::clear(c)?;
                done(format!("{n} made-up subscriptions removed."), json!({ "removed": n }))
            });
            let ids: Vec<i64> = found.iter().map(|x| x.id).collect();
            Ok(Plan { title: say.t("card.clear_sample"), rows: vec![(say.t("card.count"), ids.len().to_string())], stamp: stamp(&ids), work })
        }
        _ => Err(tell("unknown action")),
    }
}

fn rates_json(book: &Book) -> Vec<Value> {
    book.rates.iter().map(|(cur, n)| json!({ "currency": cur, "rate": in_units(*n) })).collect()
}

fn run(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let args = &given(args);
    let mut c = app.db()?;
    if let Some(look) = looks().into_iter().find(|l| l.0 == name) {
        fits(&look.3, args, name)?;
        return match name {
            OVERVIEW => overview(app, &c, &app.book(&c)?),
            LIST => listed(&app.book(&c)?, args),
            RATES => rates(&app.book(&c)?),
            _ => month_payments(app, args),
        };
    }
    let edit = edit_of(name)?;
    let act = edit.act_of(args)?;
    if outside && act.asks {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    let tx = c.transaction()?;
    let book = app.book(&tx)?;
    let texts = app.env().texts;
    let plan = plan(app, &book, (edit.name, act.name), args, &Say { texts: &texts, lang: &book.money.lang })?;
    if act.asks && stamp != Some(&json!(plan.stamp)) {
        return Err(tell(if stamp.is_some_and(|x| !x.is_null()) {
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
    let key = ["error.", "bad."].iter().any(|p| f.1.starts_with(p)) && !f.1.contains(' ');
    if key { Fault(f.0, app.env().texts.t("en", &f.1, &[])) } else { f }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|f| plain(app, f))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        let (edit, args) = (edit_of(name)?, &given(args));
        let book = app.book(&app.db()?)?;
        let texts = app.env().texts;
        let plan = plan(app, &book, (edit.name, edit.act_of(args)?.name), args, &Say { texts: &texts, lang })?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    make().map_err(|f| plain(app, f))
}
