//! Reads what people wrote: the terms of a recap, what changed in a charter, the days it asks for, and a shipper's plan of liftings.
//! The model says which words are about what. Every number and day comes from those words, and the words have to stand in the text.
use crate::ask::{self, list_of, one_of, strict};
use crate::doc::{self, NAME, SOURCE, Spot, fit, get, put, rows, spot, text};
use crate::extract::{self, Got};
use crate::num::comma;
use crate::rules::{self, Item, Piece, Reader, stored};
use crate::save::{By, at_once, sends};
use crate::store::{self, Rec};
use crate::words::{self, doubt, find_range, num_at, tokens, window};
use crate::{clock, files, options, period, tasks, view};
use chrono::NaiveDate;
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::ops::Range;

/// Made up, for a look at how reading works.
pub const SAMPLE: &str = "FIXTURE RECAP - 28 DEC 2026\n\nMV SOLBARAM STAR\nOWNERS: NARAE MARITIME\nCHARTERERS: DAON BULK\nDELIVERY DLOSP BUSAN\nLAYCAN 15-28 JAN 2027\nPERIOD ABT 5/7 MONTHS 15 DAYS MOL IN CHOPT\nHIRE USD 12,500 PER DAY PAYABLE 15 DAYS IN ADVANCE\n3.75 PCT ADDRESS COMM + 1.25 PCT BROKERAGE\nREDELIVERY NOTICE 20/15/10/7/5/3/2/1 DAYS\nBOD VLSFO ABT 620 MT AT USD 560";
const MOST: usize = 200;
const FIELDS: &[&str] = &[
    "vessel", "party_owner", "party_charterer", "cp_date", "form", "area", "place", "pay_terms", "laycan", "delivery", "redelivery", "period", "coa_period", "hire", "commission", "extra", "fuel_delivery",
    "fuel_redelivery", "speed", "notice", "extension", "purchase", "cargo", "load_port", "discharge_port", "load_rate", "freight", "demurrage", "liftings", "vessel_type", "supplier", "receiver",
];
const TERMS: &str = "You read a recap, a mail or a contract about the charter of a ship. Give every term that stands in it, once.
kind: tc is a time charter, voyage one voyage, coa several liftings under one contract. side: in when the reader takes the ship (pays), out when the reader gives it (is paid), unknown when the text does not say who reads it.
For each term: field; quote, the words copied exactly as they stand in one line, with every number, unit and day of that term and nothing else; name, the bare name of the ship, company, port, cargo or place when the field is one, else empty.
One item for each rate, commission, fuel, port, notice line and option. cargo is the quantity with its tolerance and the goods. Do not calculate, translate or complete anything. Leave out what the text does not say.";
const DUTIES: &str = "You read the clauses of a ship charter. Give everything that must be done or told by a certain day.
as: notice for notices of delivery or redelivery, extension for an option to extend the period, purchase for an option to buy the ship, task for any other duty. name: what has to be done, at most eight words, in the language `lang`.
base and when: the day it is counted from, and whether it is before or after that day; none when a date is written. quote: the words copied exactly as they stand, with the number of days or the date.";
const LIFTINGS: &str = "You read a shipper's plan of cargoes. Give one item for every shipment, in the order of the text. quantity, laycan, load, discharge and vessel are copied exactly as they stand, or empty when the text does not say.
quote: the whole line of that shipment copied exactly. Do not calculate or complete anything.";

/// What is read: words, or a picture for the model.
struct Source {
    text: String,
    look: Option<(Vec<u8>, &'static str)>,
    cut: bool,
}

fn source(app: &App, args: &Value) -> Out<Source> {
    let token = s(args, "token");
    let (text, look, cut) = if token.is_empty() {
        (args["text"].as_str().unwrap_or_default().to_string(), None, false)
    } else {
        let (name, bytes) = files::sent(&app.env(), &token)?;
        match extract::read(&name, &bytes)? {
            Got::Text(text, cut) => (text, None, cut),
            Got::Look(kind) => (String::new(), Some((bytes, kind)), false),
        }
    };
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text: String = text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
    let long = text.chars().count() > SOURCE;
    if look.is_none() && text.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    Ok(Source { text: if long { text.chars().take(SOURCE).collect() } else { text }, look, cut: cut || long })
}

fn ask(app: &App, from: &Source, system: &str, schema: &Value) -> Option<Value> {
    let lang = app.env().lang;
    match &from.look {
        Some((bytes, kind)) => ask::file(app, bytes, kind, &format!("{system}\nlang: {lang}"), schema),
        None => ask::text(app, system, &json!({ "text": from.text, "lang": lang }), schema),
    }
}

/// Finds quoted words in a text, whatever their case and spaces.
struct Finder {
    flat: String,
    /// For each byte of `flat`, the byte of the text it came from.
    at: Vec<usize>,
}

impl Finder {
    fn new(text: &str) -> Self {
        let (mut flat, mut at) = (String::new(), vec![]);
        for (i, c) in text.char_indices().filter(|(_, c)| !c.is_whitespace()) {
            for l in c.to_lowercase() {
                flat.push(l);
                at.extend(std::iter::repeat_n(i, l.len_utf8()));
            }
        }
        Finder { flat, at }
    }

    fn find(&self, text: &str, quote: &str) -> Option<Range<usize>> {
        let want: String = quote.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
        if want.is_empty() {
            return None;
        }
        let i = self.flat.find(&want)?;
        let last = *self.at.get(i + want.len() - 1)?;
        Some(*self.at.get(i)?..last + text[last..].chars().next().map_or(1, char::len_utf8))
    }
}

/// Places on the screen count in the units of its strings.
fn place(text: &str, span: &Option<Range<usize>>) -> Value {
    let units = |n: usize| text.get(..n).map_or(0, |t| t.encode_utf16().count());
    span.as_ref().map_or(Value::Null, |r| json!([units(r.start), units(r.end)]))
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let r = match args["id"].as_i64() {
        Some(id) => Some(store::need(&app.db()?, id)?),
        None => None,
    };
    let from = source(app, args)?;
    let mut out = match s(args, "what").as_str() {
        "duties" => duties(app, &from, r.as_ref()),
        "liftings" => liftings(app, &from, r.as_ref())?,
        _ => terms(app, &from, r.as_ref()),
    };
    if from.look.is_some() && out["by"] == "rules" {
        return Err(user("error.reading"));
    }
    out["text"] = json!(from.text);
    out["picture"] = json!(from.look.is_some());
    out["cut"] = json!(from.cut);
    out["none"] = json!(out["items"].as_array().is_none_or(Vec::is_empty));
    Ok(out)
}

// ---------- terms ----------
fn terms(app: &App, from: &Source, r: Option<&Rec>) -> Value {
    let schema = strict(json!({
        "kind": one_of(&["tc", "voyage", "coa"]), "side": one_of(&["in", "out", "unknown"]),
        "items": list_of(json!({ "field": one_of(FIELDS), "name": { "type": "string" }, "quote": { "type": "string" } })),
    }));
    let answer = ask(app, from, TERMS, &schema);
    let known = |key: &str, all: &[&str]| answer.as_ref().and_then(|a| a[key].as_str()).filter(|v| all.contains(v)).map(String::from);
    let kind = r.map(|r| r.kind.clone()).or_else(|| known("kind", &["tc", "voyage", "coa"])).unwrap_or_else(|| rules::kind(&from.text).into());
    let after = r.and_then(|r| clock::date(&r.doc["cp_date"]));
    let t = |key: &str| app.t(key, &[]);
    let given = |label: &str| answer.as_ref().is_some_and(|a| rows(a, "items").iter().any(|x| x["field"] == *label && x["name"] != ""));
    let guess = match (given("party_owner"), given("party_charterer")) {
        (true, false) => "in",
        (false, true) => "out",
        _ if kind == "tc" => "in",
        _ => "out",
    };
    let side = r.map(|r| r.side.clone()).or_else(|| known("side", &["in", "out"])).unwrap_or_else(|| guess.into());
    let reader = |after: Option<NaiveDate>, loose: bool| Reader { kind: &kind, side: &side, after, today: clock::today(), t: &t, out: vec![], loose };

    let by_rules = |after: Option<NaiveDate>| {
        let mut own = reader(after, false);
        rules::lines(&from.text).filter(|(l, _)| l.len() < 600).for_each(|(l, at)| own.line(l, at));
        (own.after, own.out)
    };
    // The date of the charter may stand below days that follow it.
    let (after, mut found) = by_rules(after);
    found = if after.is_some() { by_rules(after).1 } else { found };
    if let Some(a) = &answer {
        let finder = Finder::new(&from.text);
        let mut sure = reader(after, false);
        let mut unsure = reader(after, true);
        for x in rows(a, "items").iter().take(MOST) {
            let (field, name, quote) = (text(x, "field"), text(x, "name"), text(x, "quote"));
            // The days more or less, and the day a rate begins, often stand behind the words the model took, in the same line.
            let whole = |r: Range<usize>| r.start..from.text[r.end..].find('\n').map_or(from.text.len(), |n| r.end + n);
            let span = finder.find(&from.text, quote).map(|r| if matches!(field, "period" | "hire") { whole(r) } else { r });
            let line = span.as_ref().map(|r| line_of(&from.text, r));
            let lined = |r: &Range<usize>| Piece::new(&from.text[r.clone()], r.start);
            let into = if span.is_some() { &mut sure } else { &mut unsure };
            let mut piece = span.as_ref().map_or_else(|| Piece::new(quote, 0), lined);
            let Some(field) = rules::meant(field, &piece, line.as_ref().map(lined).as_ref().unwrap_or(&piece)) else { continue };
            // A rate that follows another one begins where that one ends, so both are read together.
            if let Some(line) = line.as_ref().filter(|_| field == "hire").map(lined).filter(rules::changes_later) {
                piece = line;
            }
            let named = !name.trim().is_empty() && into.named(field, name, &piece);
            if !named || !field.ends_with("_port") {
                into.field(field, &piece);
            }
        }
        let mut all = sure.out;
        let add = |all: &mut Vec<Item>, more: Vec<Item>| {
            let before = all.len();
            for x in more {
                let there = all[..before].iter().any(|y| y.at == x.at && (x.at.ends_with('+') || x.label == y.label));
                if !there {
                    all.push(x);
                }
            }
        };
        add(&mut all, found);
        let check = if from.look.is_some() { "picture" } else { "no_source" };
        add(&mut all, unsure.out.into_iter().map(|x| Item { check: Some(check), ..x }).collect());
        found = all;
    }
    settle_counts(&mut found, r, &kind);
    let mine = if side == "in" { "party_owner" } else { "party_charterer" };
    let picture = from.look.is_some();
    let item = |x: &Item| {
        json!({ "at": x.at, "label": x.label, "value": x.value, "show": show(app, &x.at, &x.value), "quote": x.quote, "from": if picture { Value::Null } else { place(&from.text, &x.span) }, "check": x.check,
            "on": !matches!(x.check, Some("no_source" | "day_order")) && (x.at != "party" || x.label == mine) })
    };
    let mut items: Vec<Value> = match r {
        None => found.iter().map(item).collect(),
        Some(r) => found.iter().filter(|x| x.at != "party" || x.label == mine).flat_map(|x| against(app, r, &found, x, item(x))).collect(),
    };
    items.truncate(MOST);
    for (n, x) in items.iter_mut().enumerate() {
        x["key"] = json!((n + 1).to_string());
        if x["at"].as_str().is_some_and(|at| at.ends_with("/+")) {
            x["value"]["id"] = json!(format!("nr{}", n + 1));
        }
    }
    json!({ "by": if answer.is_some() { "model" } else { "rules" }, "kind": kind, "side": side, "items": items })
}

/// The whole lines a span touches.
fn line_of(text: &str, r: &Range<usize>) -> Range<usize> {
    text[..r.start].rfind('\n').map_or(0, |n| n + 1)..text[r.end..].find('\n').map_or(text.len(), |n| r.end + n)
}

/// Days told as so long after the delivery or before the redelivery, by the charter or by what the same text says. Those that
/// cannot be told are marked.
fn settle_counts(found: &mut [Item], r: Option<&Rec>, kind: &str) {
    if found.iter().all(|x| x.count.is_none()) {
        return;
    }
    let said = |at: &str| found.iter().find(|x| x.at == at && x.check != Some("no_source")).map(|x| x.value.clone());
    let mut doc = r.map_or_else(|| doc::whole(kind, &json!({}), &mut vec![]), |r| r.doc.clone());
    if let Some(est) = said("delivery/est").filter(|_| doc["delivery"]["act"].is_null()) {
        doc["delivery"]["est"] = est;
    }
    if let Some(p) = said("period").filter(|_| r.is_none()) {
        doc["period"] = p;
    }
    let span = period::span(&doc);
    for x in found.iter_mut() {
        let Some(count) = &x.count else { continue };
        if count.base == "delivery" {
            if let Some(start) = span.start {
                x.value["from"] = json!(clock::show(clock::add_months(start, count.months) + count.n * clock::DAY));
                x.value["own_from"] = json!(true);
                x.check = x.check.filter(|c| *c != "later");
            }
        } else if let Some(end) = span.end {
            x.value["deadline"] = json!(clock::show_day(clock::plus(clock::local_day(end), -count.n)));
        } else {
            x.check = x.check.or(Some("deadline"));
        }
    }
}

/// The parts of a laycan or a period a text can say something about.
fn told_parts(name: &str) -> &'static [&'static str] {
    match name {
        "laycan" => &["from", "to"],
        "period" => &["min", "min_unit", "max", "max_unit", "less", "more"],
        _ => &[],
    }
}

/// The items of a text about a charter that is there: only what differs, with what stands there now.
fn against(app: &App, r: &Rec, all: &[Item], x: &Item, item: Value) -> Vec<Value> {
    let locked = |at: &str| {
        let top = at.split('/').next().unwrap_or_default();
        r.dead() || (r.locked() && view::AGREED.contains(&top))
    };
    let put = |at: String, value: Value, was: Value| {
        let mut out = item.clone();
        let shut = locked(&at);
        out["show"] = json!(show(app, &at, &value));
        out["was"] = json!(if was.is_null() { String::new() } else { show(app, &at, &was) });
        out["locked"] = json!(shut);
        if shut {
            out["on"] = json!(false);
        }
        (out["at"], out["value"]) = (json!(at), value);
        out
    };
    let Some(list) = x.at.strip_suffix("/+") else {
        let now = spot(&r.kind, &x.at).and_then(|s| get(&r.doc, &s)).unwrap_or(Value::Null);
        let mut value = x.value.clone();
        let parts = told_parts(&x.at);
        if !parts.is_empty() {
            value = now.clone();
            for k in parts {
                value[*k] = x.value[*k].clone();
            }
        }
        let same = match (&now, &value) {
            (Value::String(a), Value::String(b)) if x.at == "vessel" => store::ship_key(a) == store::ship_key(b),
            (Value::String(a), Value::String(b)) => a.trim().to_lowercase() == b.trim().to_lowercase(),
            _ => now == value,
        };
        return if same { vec![] } else { vec![put(x.at.clone(), value, now)] };
    };
    let there = rows(&r.doc, list);
    // A rate that begins later does not take the place of the one that is there.
    let later = |y: &Item| list == "hire" && (y.value["from"].is_string() || y.check == Some("later"));
    let only = all.iter().filter(|y| y.at == x.at && !later(y)).count() == 1;
    let like = |o: &Value, keys: &[&str]| keys.iter().all(|k| o[*k] == x.value[*k] || (o[*k].is_string() && text(o, k).to_lowercase() == text(&x.value, k).to_lowercase()));
    let one = |keys: &[&str]| {
        let mut same = there.iter().filter(|o| like(o, keys));
        same.next().filter(|_| same.next().is_none())
    };
    let alone = || there.first().filter(|_| there.len() == 1 && only);
    let (old, cells): (Option<&Value>, &[&str]) = match list {
        // A rate from a day on is a row of its own: what was paid before that day stays as it is.
        "hire" if later(x) => (there.iter().find(|o| like(o, &["rate", "unit", "from"])), &[]),
        "hire" => (there.iter().find(|o| like(o, &["rate", "unit"])).or_else(alone), &["rate", "unit"]),
        "comms" => (there.iter().find(|o| like(o, &["address", "rate"])).or_else(|| one(&["address"])), &["rate"]),
        "extras" => (there.iter().find(|o| like(o, &["unit", "amount"])).or_else(|| one(&["name"])), &["amount", "unit"]),
        "fuels" => (one(&["name"]), &["del_est", "del_price", "red_est", "red_price"]),
        "sea" => (one(&["speed", "state"]).or_else(|| one(&["state"])), &["speed"]),
        "ports" => (one(&["way", "port"]).or_else(|| one(&["way"])), &["port", "rate", "terms"]),
        "notices" => (one(&["at", "days"]), &[]),
        "freight" => (one(&["unit", "rate"]).or_else(alone), &["rate", "unit"]),
        "extensions" => (one(&["n", "unit"]).or_else(alone), &["n", "unit", "rate", "rate_unit", "deadline"]),
        "purchases" => (alone(), &["price", "currency", "deadline"]),
        _ => (None, &[]),
    };
    let Some(old) = old else { return vec![put(x.at.clone(), x.value.clone(), Value::Null)] };
    let id = text(old, "id");
    // What an exercised extension was exercised with stays.
    let held = list == "extensions" && old["state"] == "used";
    let new = cells.iter().filter(|k| !held || **k == "deadline").filter(|k| !x.value[**k].is_null() && x.value[**k] != "" && !like(old, &[k]));
    new.map(|k| put(format!("{list}/{id}/{k}"), x.value[*k].clone(), old[*k].clone())).collect()
}

/// A value as a person reads it.
fn show(app: &App, at: &str, v: &Value) -> String {
    let t = |key: String| app.t(&key, &[]);
    let n = |v: &Value| v.as_str().map(comma).unwrap_or_default();
    let join = |all: Vec<String>, by: &str| all.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(by);
    let rate = |v: &Value, rate: &str, unit: &str| if v[rate].is_null() { t("turn.rate_open".into()) } else { format!("{} / {}", n(&v[rate]), t(format!("unit.per_{}", text(v, unit)))) };
    let parts: Vec<&str> = at.split('/').collect();
    match parts[..] {
        ["laycan"] => join(["from", "to"].iter().map(|k| text(v, k).to_string()).collect(), " ~ "),
        ["period"] => {
            let (a, b) = (n(&v["min"]), n(&v["max"]));
            let main = if a == b || a.is_empty() { b } else { format!("{a} ~ {b}") };
            let main = t(format!("span.{}", text(v, "max_unit"))).replace("{n}", &main);
            let margin = v["more"].as_str().filter(|m| *m != "0").map(|m| app.t("read.margin", &[("n", m.to_string())]));
            join(vec![main, margin.unwrap_or_default()], ", ")
        }
        ["hire", "+"] => join(vec![rate(v, "rate", "unit"), v["from"].as_str().map(|d| format!("{d} ~")).unwrap_or_default()], ", "),
        ["comms", "+"] => format!("{} {}%", text(v, "name"), n(&v["rate"])),
        ["extras", "+"] => format!("{} {} / {}", text(v, "name"), n(&v["amount"]), t(format!("unit.{}", text(v, "unit")))).trim().into(),
        ["fuels", "+"] => {
            let side = |q: &str, p: &str, name: &str| join(vec![n(&v[q]), n(&v[p])], " × ").chars().next().map(|_| format!("{} {}", t(format!("f.{name}")), join(vec![n(&v[q]), n(&v[p])], " × "))).unwrap_or_default();
            format!("{} {}", text(v, "name"), join(vec![side("del_est", "del_price", "delivery"), side("red_est", "red_price", "redelivery")], ", "))
        }
        ["sea", "+"] => format!("{} kn, {}", n(&v["speed"]), join(rows(v, "fuels").iter().map(|f| format!("{} {}", text(f, "name"), n(&f["qty"]))).collect(), ", ")),
        ["notices", "+"] => {
            let days = v["days"].as_i64().unwrap_or(0);
            app.t(&format!("notice_name.{}{}", text(v, "at"), if days == 0 { "_day" } else { "" }), &[("days", days.to_string())])
        }
        ["extensions", "+"] => join(vec![options::said(|k| app.t(k, &[]), "", v).replace("  ", " "), text(v, "deadline").into()], ", "),
        ["purchases", "+"] => join(vec![format!("{} {}", text(v, "currency"), n(&v["price"])), text(v, "deadline").into()], ", "),
        ["ports", "+"] => join(vec![text(v, "port").into(), n(&v["rate"]), text(v, "terms").into()], " · "),
        ["freight", "+"] => format!("{} / {}", n(&v["rate"]), t(format!("unit.{}", if v["unit"] == "day" { "per_day" } else { text(v, "unit") }))),
        ["cycle"] => if v == "month" { t("ct.whole_month".into()) } else { app.t("span.day", &[("n", v.as_str().unwrap_or_default().to_string())]) },
        [_, _, "unit" | "rate_unit"] => t(format!("unit.{}", match v.as_str() { Some("day") => "per_day", Some("month") => "per_month", Some(u) => u, None => "" })),
        _ => match v {
            Value::Bool(b) => t(format!("act.{}", if *b { "yes" } else { "no" })),
            Value::String(s) if crate::num::dec(s).is_some() => comma(s),
            v => store::said(v),
        },
    }
}

// ---------- into a charter ----------
fn chosen(args: &Value) -> impl Iterator<Item = &Value> {
    args["items"].as_array().into_iter().flatten().filter(|x| x["on"] != false).take(MOST)
}

/// The terms of a new charter from the items a person kept. Not stored.
pub fn apply(c: &Connection, args: &Value) -> Rpc {
    let (kind, side) = crate::save::kind_side(args)?;
    let settings = store::settings(c)?;
    let mut doc = view::blank(&settings, &kind);
    for x in chosen(args) {
        let at = text(x, "at");
        let (Some(place), Some(mut value)) = (spot(&kind, at), stored(&kind, at, &x["value"])) else { continue };
        if at == "notices/+" {
            value["send"] = json!(sends(&side, text(&value, "at")));
        }
        put(&kind, &mut doc, &place, value, &mut vec![]);
    }
    if let Some(source) = args["source"].as_str() {
        doc["source"] = json!(source.chars().take(SOURCE).collect::<String>());
    }
    let doc = doc::whole(&kind, &doc, &mut vec![]);
    Ok(view::draft(&settings, &kind, &side, &doc, None))
}

/// The chosen items as fields of a new charter.
pub fn given(args: &Value) -> Vec<Value> {
    let kind = text(args, "kind");
    let each = chosen(args).filter_map(|x| {
        let at = text(x, "at");
        spot(kind, at)?;
        stored(kind, at, &x["value"]).map(|v| json!({ "at": at, "value": v }))
    });
    each.collect()
}

/// The chosen items as changes of the form. A person still saves them.
pub fn changes(c: &Connection, args: &Value) -> Rpc {
    let r = store::need(c, args["id"].as_i64().unwrap_or(0))?;
    let mut set = vec![];
    for x in chosen(args) {
        let at = text(x, "at");
        let Some(place) = spot(&r.kind, at) else { continue };
        match place {
            Spot::Add(_) => set.extend(stored(&r.kind, at, &x["value"]).map(|v| json!({ "at": at, "old": null, "value": v }))),
            Spot::Field(name) if !told_parts(name).is_empty() => {
                for k in told_parts(name) {
                    let (now, at) = (&r.doc[name][*k], format!("{name}/{k}"));
                    let new = spot(&r.kind, &at).map(|s| fit(&r.kind, &s, &x["value"][*k], &at, &mut vec![])).unwrap_or_default();
                    if new != *now {
                        set.push(json!({ "at": at, "old": now, "value": new }));
                    }
                }
            }
            place => {
                let mut bad = vec![];
                let new = fit(&r.kind, &place, &x["value"], at, &mut bad);
                if let Some(now) = get(&r.doc, &place).filter(|now| bad.is_empty() && *now != new) {
                    set.push(json!({ "at": at, "old": now, "value": new }));
                }
            }
        }
    }
    Ok(json!({ "set": set }))
}

// ---------- duties ----------
/// Sentences and lines with their places.
fn clauses(text: &str) -> Vec<(&str, usize)> {
    let mut out = vec![];
    for (line, from) in rules::lines(text) {
        let mut at = 0;
        for (i, m) in line.match_indices([';', '.']) {
            if m == ";" || line[i + 1..].starts_with(' ') {
                out.push((&line[at..i], from + at));
                at = i + 1;
            }
        }
        out.push((&line[at..], from + at));
    }
    out
}

/// The whole sentence a span stands in, within its lines.
fn sentence<'a>(text: &'a str, r: &Range<usize>) -> (&'a str, usize) {
    let line = line_of(text, r);
    let ends = |s: &str, i: usize| s[i..].starts_with(';') || s[i..].starts_with(". ");
    let from = text[line.start..r.start].match_indices([';', '.']).rfind(|(i, _)| ends(&text[line.start..], *i)).map_or(line.start, |(i, _)| line.start + i + 1);
    let to = text[r.end..line.end].match_indices([';', '.']).find(|(i, _)| ends(&text[r.end..line.end], *i)).map_or(line.end, |(i, _)| r.end + i);
    (&text[from..to], from)
}

struct Duty {
    kind: &'static str,
    name: String,
    base: &'static str,
    days: Option<i64>,
    date: Option<String>,
    /// The row an option becomes.
    row: Value,
    quote: String,
    span: Option<Range<usize>>,
    sure: bool,
}

const LAYCAN: &[&str] = &["LAYCAN", "LAYDAYS", "LOADING", "ETA"];
const BACK: &[&str] = &["REDELIVERY", "REDELIVERED", "REDELY", "EXPIRY", "EXPIRATION"];
const GIVEN: &[&str] = &["DELIVERY", "DELIVERED", "DELY"];

/// What a clause asks for. `hint`: what the model takes it for.
#[allow(clippy::too_many_arguments)]
fn duty(kind: &str, side: &str, t: &dyn Fn(&str) -> String, today: NaiveDate, after: Option<NaiveDate>, clause: &str, at: usize, hint: Option<&Value>) -> Vec<Duty> {
    let p = Piece::new(clause, at);
    let has = |all: &[&str]| p.t.iter().any(|x| x.word(all));
    let hinted = hint.map_or("", |h| text(h, "as"));
    let quote = clause.trim().to_string();
    let begin = at + (clause.len() - clause.trim_start().len());
    let new = |kind: &'static str, name: String| Duty { kind, name, base: "none", days: None, date: None, row: Value::Null, quote: quote.clone(), span: Some(begin..begin + quote.len()), sure: true };
    let option = hinted == "extension" || hinted == "purchase" || (hint.is_none() && has(&["OPTION", "OPTIONS"]) && (has(&["PURCHASE"]) || (has(&["FURTHER", "EXTEND", "EXTENSION", "PERIOD"]) && has(&["MONTHS", "MOS", "DAYS", "MONTH"]))));
    if kind == "tc" && option {
        let buy = hinted == "purchase" || (hint.is_none() && has(&["PURCHASE"]));
        let mut r = Reader { kind, side, after, today, t, out: vec![], loose: true };
        r.field(if buy { "purchase" } else { "extension" }, &p);
        // Without a length there is no option to add, but a day to tell it by may still stand here.
        if !r.out.is_empty() {
            return r.out.into_iter().map(|x| Duty { date: x.value["deadline"].as_str().map(String::from), days: x.count.as_ref().map(|c| -c.n), row: x.value, ..new(if buy { "buy" } else { "ext" }, String::new()) }).collect();
        }
    }
    let list = p.day_list();
    if kind == "tc" && (hinted == "notice" || (hint.is_none() && has(&["NOTICE", "NOTICES"]))) && !list.is_empty() {
        let base = if has(BACK) || !has(GIVEN) { "redelivery" } else { "delivery" };
        return list.into_iter().map(|(n, ..)| Duty { base, days: Some(n), ..new("notice", String::new()) }).collect();
    }
    let given = hint.map(|h| text(h, "name")).filter(|n| !n.trim().is_empty()).unwrap_or(&quote);
    let name: String = given.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME).collect();
    let must = hint.is_some() || has(&["MUST", "SHALL", "TO", "WITHIN", "LATEST", "SHOULD"]);
    if !must || name.is_empty() {
        return vec![];
    }
    let base = if has(BACK) { "redelivery" } else if has(GIVEN) { "delivery" } else if has(LAYCAN) { "laycan" } else { hint.and_then(|h| ["laycan", "delivery", "redelivery"].into_iter().find(|b| h["base"] == *b)).unwrap_or("none") };
    if base != "none" && (kind == "tc" || base == "laycan") && let Some((n, _, end)) = list.first() {
        let word = |all: &[&str]| p.t[*end..].iter().take(4).any(|x| x.word(all));
        let before = word(&["BEFORE", "PRIOR"]) || (!word(&["AFTER", "FROM", "OF"]) && hint.is_none_or(|h| h["when"] != "after"));
        return vec![Duty { base, days: Some(if before { -n } else { *n }), ..new("task", name) }];
    }
    let date = find_range(&p.t, 0).and_then(|(r, ..)| Some((words::settle(r.b, after, today)?, r)));
    date.map(|(d, r)| Duty { date: Some(clock::show_day(d)), sure: doubt(&r) != Some("day_order"), ..new("task", name) }).into_iter().collect()
}

fn duties(app: &App, from: &Source, r: Option<&Rec>) -> Value {
    let schema = strict(json!({ "items": list_of(json!({ "as": one_of(&["notice", "extension", "purchase", "task"]), "name": { "type": "string" }, "base": one_of(&["laycan", "delivery", "redelivery", "none"]),
        "when": one_of(&["before", "after"]), "quote": { "type": "string" } })) }));
    let answer = ask(app, from, DUTIES, &schema);
    let (kind, side) = r.map_or_else(|| (rules::kind(&from.text).to_string(), "in".to_string()), |r| (r.kind.clone(), r.side.clone()));
    let after = r.and_then(|r| clock::date(&r.doc["cp_date"]));
    let t = |key: &str| app.t(key, &[]);
    let today = clock::today();
    let mut found: Vec<Duty> = vec![];
    match &answer {
        Some(a) => {
            let finder = Finder::new(&from.text);
            for x in rows(a, "items").iter().take(MOST) {
                let quote = text(x, "quote");
                let span = finder.find(&from.text, quote);
                let (clause, at) = span.as_ref().map_or((quote, 0), |r| (&from.text[r.clone()], r.start));
                let picture = from.look.is_some();
                let whole = span.as_ref().map(|r| sentence(&from.text, r));
                let read = |hint: Option<&Value>, (clause, at): (&str, usize)| duty(&kind, &side, &t, today, after, clause, at, hint);
                let option = matches!(text(x, "as"), "extension" | "purchase");
                let mut got = read(Some(x), (clause, at));
                // The model often takes a part of the sentence, and the rest holds how long, how much or by when.
                if let Some(whole) = whole.filter(|_| option || got.is_empty()) {
                    let more = read(Some(x), whole);
                    let same = |a: &Duty, b: &Duty| a.kind == b.kind && a.row["n"] == b.row["n"] && a.row["price"] == b.row["price"];
                    if !more.is_empty() && (got.first().is_none_or(|g| g.row.is_null()) || more.first().zip(got.first()).is_some_and(|(m, g)| same(m, g))) {
                        got = more;
                    }
                }
                if got.is_empty() && !text(x, "name").trim().is_empty() {
                    // Shown without a day rather than left out unsaid.
                    let name = text(x, "name").chars().take(NAME).collect();
                    got.push(Duty { kind: "task", name, base: "none", days: None, date: None, row: Value::Null, quote: clause.trim().into(), span: span.clone(), sure: false });
                }
                found.extend(got.into_iter().map(|d| if span.is_some() { d } else { Duty { span: None, sure: picture && d.sure, ..d } }));
            }
            // Notices and options the model passed over.
            for (clause, at) in clauses(&from.text) {
                for d in duty(&kind, &side, &t, today, after, clause, at, None).into_iter().filter(|d| d.kind != "task") {
                    if !found.iter().any(|f| f.kind == d.kind && f.base == d.base && (f.kind != "notice" || f.days == d.days) && (f.kind == "notice" || f.span.as_ref().zip(d.span.as_ref()).is_some_and(|(a, b)| a.start < b.end && b.start < a.end))) {
                        found.push(d);
                    }
                }
            }
        }
        None => found.extend(clauses(&from.text).into_iter().flat_map(|(clause, at)| duty(&kind, &side, &t, today, after, clause, at, None))),
    }
    let end = r.and_then(|r| tasks::base_day("redelivery", r));
    let mut told = vec![];
    for d in found.iter_mut().filter(|d| d.kind == "ext" && d.date.is_none()) {
        let Some(days) = d.days.take() else { continue };
        if let Some(end) = end {
            let day = clock::show_day(clock::plus(end, days));
            d.row["deadline"] = json!(day);
            d.date = Some(day);
        } else {
            let name = d.quote.chars().take(NAME).collect();
            told.push(Duty { kind: "task", name, base: "redelivery", days: Some(days), date: None, row: Value::Null, quote: d.quote.clone(), span: d.span.clone(), sure: d.sure });
        }
    }
    found.extend(told);
    let empty = json!({});
    let doc = r.map_or(&empty, |r| &r.doc);
    let old = r.map_or_else(Vec::new, |r| app.db().and_then(|c| tasks::of(&c, r.id)).unwrap_or_default());
    let known = |d: &Duty| match d.kind {
        "notice" => rows(doc, "notices").iter().any(|n| n["at"] == d.base && n["days"].as_i64() == d.days),
        "ext" => rows(doc, "extensions").iter().any(|x| x["n"] == d.row["n"] && x["unit"] == d.row["unit"]),
        "buy" => rows(doc, "purchases").iter().any(|x| x["price"] == d.row["price"] && x["deadline"] == d.row["deadline"]),
        _ => old.iter().any(|t| t.base == d.base && t.days == d.days && (d.base != "none" || t.date == d.date) && t.name.to_lowercase() == d.name.to_lowercase()),
    };
    let mut seen = std::collections::HashSet::new();
    let mut items = vec![];
    for d in found.iter().filter(|d| !known(d)).take(MOST) {
        if !seen.insert(format!("{} {} {:?} {:?} {} {} {} {}", d.kind, d.base, d.days, d.date, if d.kind == "notice" { "" } else { &d.name }, d.row["n"], d.row["unit"], d.row["price"])) {
            continue;
        }
        let name = match d.kind {
            "notice" => show(app, "notices/+", &json!({ "at": d.base, "days": d.days })),
            "ext" => format!("{} {}", app.t("option.ext", &[]), show(app, "extensions/+", &d.row)),
            "buy" => format!("{} {}", app.t("option.buy", &[]), show(app, "purchases/+", &d.row)),
            _ => d.name.clone(),
        };
        let date = match (d.kind, r) {
            ("notice", Some(r)) => period::notice(&r.doc, &period::span(&r.doc), &json!({ "at": d.base, "days": d.days, "sent": null })).0,
            (_, Some(r)) if d.base != "none" => tasks::base_day(d.base, r).zip(d.days).map(|(b, n)| clock::show_day(clock::plus(b, n))),
            _ => d.date.clone(),
        };
        items.push(json!({ "key": (items.len() + 1).to_string(), "as": d.kind, "name": name, "base": d.base, "days": d.days, "date": date, "send": d.kind == "notice" && sends(&side, d.base), "quote": d.quote,
            "from": place(&from.text, &d.span), "on": d.sure, "row": d.row }));
    }
    json!({ "by": if answer.is_some() { "model" } else { "rules" }, "kind": kind, "side": side, "items": items })
}

/// Adds chosen duties to a charter. With `back` it takes them away again.
pub fn add(c: &Connection, args: &Value, by: &By) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    let r = store::alive(c, id)?;
    let mut doc = r.doc.clone();
    let mut notes = vec![];
    if args["back"].is_object() {
        for at in args["back"]["rows"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if let Some(Spot::Row(list @ ("notices" | "extensions" | "purchases"), row)) = spot(&r.kind, at) {
                if list == "extensions" && doc::find(&doc, list, row).is_some_and(|x| x["state"] == "used") {
                    return Err(user("error.option_kept"));
                }
                put(&r.kind, &mut doc, &Spot::Row(list, row), Value::Null, &mut vec![]);
            }
        }
        for task in args["back"]["tasks"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
            if tasks::get(c, task)?.is_some_and(|t| t.contract == Some(id)) {
                tasks::delete(c, task)?;
            }
        }
        return at_once(c, id, by, &[], Value::Null, |_| Ok(doc));
    }
    let (mut added, mut made, mut bad) = (vec![], vec![], vec![]);
    for x in chosen(args) {
        let (list, row) = match text(x, "as") {
            "notice" => ("notices", json!({ "at": x["base"], "days": x["days"], "send": x["send"] })),
            "ext" => ("extensions", x["row"].clone()),
            "buy" => ("purchases", x["row"].clone()),
            _ => {
                let has_base = ["laycan", "delivery", "redelivery"].contains(&text(x, "base"));
                let task = json!({ "contract": id, "name": x["name"], "base": x["base"], "days": x["days"], "date": if has_base { Value::Null } else { x["date"].clone() }, "note": x["quote"] });
                let saved = tasks::save(c, &task)?;
                match saved["task"]["id"].as_i64() {
                    Some(task) => made.push(task),
                    None => return Ok(saved),
                }
                continue;
            }
        };
        if r.kind != "tc" {
            continue;
        }
        if let Some(row) = put(&r.kind, &mut doc, &Spot::Add(list), row, &mut bad) {
            notes.push((list.to_string(), String::new(), text(x, "name").to_string()));
            added.push(format!("{list}/{row}"));
        }
    }
    if !bad.is_empty() {
        return Ok(crate::save::refused(&bad));
    }
    at_once(c, id, by, &notes, json!({ "method": "read.add", "args": { "id": id, "back": { "rows": added, "tasks": made } } }), |_| Ok(doc))
}

// ---------- liftings ----------
struct Row {
    qty: Option<String>,
    laycan: Option<(i64, i64)>,
    load: String,
    dis: String,
    vessel: String,
    quote: String,
    check: Option<&'static str>,
}

fn quantity(s: &str) -> Option<String> {
    let t = tokens(s, 0);
    let ton = (0..t.len()).find(|i| t.get(i + 1).is_some_and(|x| x.word(&["MT", "MTS", "TONS", "TONNES", "TON", "톤", "KT"]))).and_then(|i| num_at(&t, i));
    ton.or_else(|| (t.len() == 1).then(|| num_at(&t, 0)).flatten())
}

fn days(s: &str, after: Option<NaiveDate>) -> Option<((i64, i64), Option<&'static str>)> {
    let t = tokens(s, 0);
    find_range(&t, 0).and_then(|(r, ..)| Some((window(r, after, clock::today())?, doubt(&r))))
}

/// The cells of a line of a table.
fn cells(line: &str) -> Vec<&str> {
    let sep = |line: &'_ str| ['\t', '|', ';'].into_iter().find(|c| line.contains(*c));
    let cut: Vec<&str> = if let Some(c) = sep(line) {
        line.split(c).collect()
    } else {
        // A comma inside `45,000` parts nothing.
        let mut out = vec![];
        let mut at = 0;
        for (i, _) in line.match_indices(',') {
            let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
            let group = line[i + 1..].chars().take(3).filter(char::is_ascii_digit).count() == 3 && !digit(line[i + 1..].chars().nth(3));
            if !(digit(line[..i].chars().next_back()) && group) {
                out.push(&line[at..i]);
                at = i + 1;
            }
        }
        out.push(&line[at..]);
        out
    };
    cut.into_iter().map(|c| c.trim().trim_matches('"').trim()).collect()
}

const HEADS: &[(&str, &[&str])] = &[
    ("qty", &["qty", "quantity", "mt", "tons", "수량", "물량"]),
    ("laycan", &["laycan", "laydays", "date", "dates", "레이캔", "날짜"]),
    ("load", &["load", "loading", "loadport", "pol", "적하", "선적항", "적하항"]),
    ("dis", &["disch", "discharge", "disport", "pod", "dis", "destination", "양하", "양하항", "도착항"]),
    ("vessel", &["vessel", "ship", "선박", "배"]),
];

fn table(text: &str, after: Option<NaiveDate>) -> Vec<Row> {
    let mut heads: Vec<Option<&str>> = vec![];
    let mut out = vec![];
    for (line, _) in rules::lines(text) {
        let cells = cells(line);
        if cells.len() < 2 {
            continue;
        }
        let head = |c: &str| {
            let words: Vec<String> = c.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
            HEADS.iter().find(|h| words.iter().any(|w| h.1.contains(&w.as_str()))).map(|h| h.0)
        };
        let found: Vec<Option<&str>> = cells.iter().map(|c| head(c)).collect();
        if !line.chars().any(|c| c.is_ascii_digit()) && found.iter().flatten().count() >= 2 {
            heads = found;
            continue;
        }
        let under = |name: &str| heads.iter().position(|h| *h == Some(name)).and_then(|i| cells.get(i)).copied().filter(|c| !c.is_empty());
        let laycan = under("laycan").and_then(|c| days(c, after)).or_else(|| cells.iter().find_map(|c| days(c, after)));
        let qty = under("qty").and_then(quantity).or_else(|| cells.iter().filter(|c| days(c, after).is_none()).find_map(|c| quantity(c).filter(|q| q.len() >= 3)));
        if qty.is_none() || (laycan.is_none() && heads.is_empty()) {
            continue;
        }
        // Without heads the names stand in the order people write them: from, to, ship.
        let names: Vec<&str> = cells.iter().filter(|c| c.chars().any(char::is_alphabetic) && !c.chars().any(|c| c.is_ascii_digit())).flat_map(|c| c.split('/')).map(str::trim).collect();
        let pick = |name: &str, n: usize| {
            let v = if heads.is_empty() { names.get(n).copied() } else { under(name) };
            crate::store::plain_ship(v.unwrap_or_default()).chars().take(NAME).collect::<String>()
        };
        out.push(Row { qty, laycan: laycan.map(|l| l.0), load: pick("load", 0), dis: pick("dis", 1), vessel: pick("vessel", 2), quote: line.trim().into(), check: laycan.and_then(|l| l.1) });
    }
    out
}

fn liftings(app: &App, from: &Source, r: Option<&Rec>) -> Out<Value> {
    let r = r.filter(|r| r.kind != "tc").ok_or_else(|| user("error.failed"))?;
    let after = clock::date(&r.doc["start"]).or_else(|| clock::date(&r.doc["cp_date"]));
    let mut found = table(&from.text, after);
    let mut by = "rules";
    if found.is_empty() {
        let word = json!({ "type": "string" });
        let schema = strict(json!({ "items": list_of(json!({ "quantity": word, "laycan": word, "load": word, "discharge": word, "vessel": word, "quote": word })) }));
        if let Some(a) = ask(app, from, LIFTINGS, &schema) {
            by = "model";
            let finder = Finder::new(&from.text);
            for x in rows(&a, "items").iter().take(MOST) {
                let quote = text(x, "quote");
                let line = Finder::new(quote);
                // What does not stand in the line is not taken over.
                let stands = |key: &str| Some(text(x, key)).filter(|v| line.find(quote, v).is_some()).unwrap_or_default();
                let laycan = days(stands("laycan"), after);
                let check = if from.look.is_some() { Some("picture") } else if finder.find(&from.text, quote).is_none() { Some("no_source") } else { laycan.and_then(|l| l.1) };
                let name = |key: &str| crate::store::plain_ship(stands(key)).chars().take(NAME).collect::<String>();
                let row = Row { qty: quantity(stands("quantity")), laycan: laycan.map(|l| l.0), load: name("load"), dis: name("discharge"), vessel: name("vessel"), quote: quote.into(), check };
                if row.qty.is_some() || row.laycan.is_some() {
                    found.push(row);
                }
            }
        }
    }
    let lifts = if r.kind == "coa" { store::liftings(&app.db()?, r.id)?.iter().filter_map(|l| l.seq).max().unwrap_or(0) } else { 0 };
    let firm = crate::num::frac(&r.doc["firm"]).map_or(i64::MAX, |f| f.floor() as i64);
    let or = |v: String, way: &str| if v.is_empty() { crate::cargo::port(&r.doc, way).to_string() } else { v };
    let items: Vec<Value> = found
        .into_iter()
        .take(MOST)
        .enumerate()
        .map(|(k, x)| {
            json!({ "key": format!("p{}", k + 1), "qty": x.qty, "from": clock::wide(x.laycan.map(|l| l.0)), "to": clock::wide(x.laycan.map(|l| l.1)), "load": or(x.load, "load"), "dis": or(x.dis, "dis"), "status": "enquiry",
                "firm": r.kind != "coa" || lifts + (k as i64) < firm, "vessel": x.vessel, "quote": x.quote, "check": x.check })
        })
        .collect();
    Ok(json!({ "by": by, "kind": r.kind, "side": r.side, "items": items }))
}
