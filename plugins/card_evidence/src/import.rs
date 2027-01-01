//! A statement becomes card uses in two steps: the table is shown with what was understood, and only what the person leaves checked
//! is stored. The model says what the columns are. The values are read here, from the cells as they are.
use crate::book::{Book, Card};
use crate::edit;
use crate::money::Named;
use crate::table::{self, ROWS, Sheet};
use crate::undo::Keep;
use crate::{ask, dates, files, headings, money, rules};
use plugin_kit::rpc::{Out, Rpc, lock, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, Env, unique};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BIG: i64 = 10 * 1024 * 1024;
const KEPT: Duration = Duration::from_secs(30 * 60);
/// Tables held at once.
const HELD: usize = 8;
const NEEDED: [&str; 3] = ["day", "shop", "amount"];

struct Table {
    at: Instant,
    sheets: Vec<Sheet>,
    /// Which sheet, which of its rows names the columns, and what the columns are.
    chosen: usize,
    head: Option<usize>,
    fields: Vec<Option<String>>,
    by: &'static str,
    lang: String,
}

/// The tables that were read and not stored yet, by token.
#[derive(Default)]
pub struct Tables(Mutex<HashMap<String, Arc<Table>>>);

impl Tables {
    fn put(&self, token: &str, table: Table) {
        let mut all = lock(&self.0);
        all.retain(|_, t| t.at.elapsed() < KEPT);
        while all.len() >= HELD && !all.contains_key(token) {
            let Some(oldest) = all.iter().min_by_key(|(_, t)| t.at).map(|(k, _)| k.clone()) else {
                break;
            };
            all.remove(&oldest);
        }
        all.insert(token.into(), Arc::new(table));
    }

    fn get(&self, token: &str) -> Out<Arc<Table>> {
        lock(&self.0)
            .get(token)
            .filter(|t| t.at.elapsed() < KEPT)
            .cloned()
            .ok_or_else(|| user("error.import_gone"))
    }
}

/// One row as a card use, and what is wrong with it.
struct Use {
    n: usize,
    set: Map<String, Value>,
    marks: Vec<&'static str>,
}

impl Use {
    fn text(&self, k: &str) -> &str {
        self.set[k].as_str().unwrap_or_default()
    }

    fn amount(&self) -> i64 {
        self.set["amount"].as_i64().unwrap_or(0)
    }

    fn can_go(&self) -> bool {
        !self
            .marks
            .iter()
            .any(|m| matches!(*m, "bad_day" | "bad_amount" | "bad_currency" | "bad_shop"))
    }
}

impl Table {
    fn rows(&self) -> &[Vec<String>] {
        &self.sheets[self.chosen].rows[self.head.map_or(0, |h| h + 1)..]
    }

    fn heads(&self) -> Vec<String> {
        let width = self.sheets[self.chosen]
            .rows
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0);
        let mut heads = self
            .head
            .map(|h| self.sheets[self.chosen].rows[h].clone())
            .unwrap_or_default();
        heads.resize(width, String::new());
        heads
    }

    fn missing(&self) -> Vec<&'static str> {
        let has = |k: &str| self.fields.iter().flatten().any(|f| f == k);
        NEEDED
            .into_iter()
            .filter(|k| {
                !has(k) && !(*k == "day" && has("datetime")) && !(*k == "amount" && has("refund"))
            })
            .collect()
    }
}

/// Numbers of cards are covered before a table goes to the model.
fn covered(cell: &str) -> String {
    let digits = cell
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '*')
        .count();
    let is_card = digits >= 12
        && cell
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ' ' | '*'));
    if is_card {
        "****-****-****-****".into()
    } else {
        cell.chars().take(60).collect()
    }
}

/// Chooses the sheet and finds out what its columns are.
fn understand(app: &App, mut table: Table, sheet: &str) -> Out<Table> {
    let named = table
        .sheets
        .iter()
        .position(|s| !sheet.is_empty() && s.name == sheet);
    // A workbook often begins with a cover: the sheet whose columns are known best is meant.
    let known = |s: &Sheet| {
        headings::row(&s.rows).map_or(0, |h| headings::fields(&s.rows[h]).iter().flatten().count())
    };
    let best = (0..table.sheets.len())
        .rev()
        .max_by_key(|n| known(&table.sheets[*n]))
        .unwrap_or(0);
    table.chosen = named.unwrap_or(best);
    table.head = headings::row(&table.sheets[table.chosen].rows);
    if table.rows().len() > ROWS {
        return Err(user("bad.table_big"));
    }
    let heads = table.heads();
    if heads.len() < 2 || table.rows().is_empty() {
        return Err(user("error.no_table"));
    }
    let first: Vec<Vec<String>> = table
        .rows()
        .iter()
        .take(5)
        .map(|r| r.iter().map(|c| covered(c)).collect())
        .collect();
    let covered_heads: Vec<String> = heads.iter().map(|h| covered(h)).collect();
    table.fields = headings::fields(&heads);
    table.by = "rules";
    let plain = table.missing().len();
    if let Some(told) = ask::columns(app, &covered_heads, &first, &headings::FIELDS) {
        let own = std::mem::replace(&mut table.fields, told);
        table.by = "model";
        // An answer that misses what the headings say, or takes a column of texts for days, is worse than none.
        if table.missing().len() > plain || !days_are_days(&table) {
            table.fields = own;
            table.by = "rules";
        }
    }
    Ok(table)
}

fn days_are_days(table: &Table) -> bool {
    let Some(n) = table
        .fields
        .iter()
        .position(|f| f.as_deref().is_some_and(|f| f == "day" || f == "datetime"))
    else {
        return true;
    };
    let cells: Vec<&String> = table
        .rows()
        .iter()
        .take(20)
        .filter_map(|r| r.get(n))
        .filter(|c| !c.is_empty())
        .collect();
    let good = cells
        .iter()
        .filter(|c| dates::read_day(dates::apart(c).0, &table.lang, dates::today()).is_some())
        .count();
    cells.is_empty() || good * 2 >= cells.len()
}

pub fn read(app: &App, tables: &Tables, args: &Value) -> Rpc {
    let env = app.env();
    let sheets = if args["path"].is_string() {
        table::read(
            files::dropped(&env, &s(args, "path"), BIG, "bad.table_big")?,
            &env.lang,
        )?
    } else if args["data"].is_string() {
        table::read(
            files::decode(
                args["data"].as_str().unwrap_or_default(),
                BIG,
                "bad.table_big",
            )?,
            &env.lang,
        )?
    } else {
        let text = args["text"].as_str().unwrap_or_default();
        if text.len() as i64 > BIG {
            return Err(user("bad.table_big"));
        }
        table::paste(text)?
    };
    let table = Table {
        at: Instant::now(),
        sheets,
        chosen: 0,
        head: None,
        fields: vec![],
        by: "rules",
        lang: env.lang.clone(),
    };
    let token = unique();
    let table = understand(app, table, &s(args, "sheet"))?;
    let out = show(app, &table, &token)?;
    tables.put(&token, table);
    Ok(out)
}

pub fn map(app: &App, tables: &Tables, args: &Value) -> Rpc {
    let token = s(args, "token");
    let old = tables.get(&token)?;
    let sheet = s(args, "sheet");
    let sheets = old
        .sheets
        .iter()
        .map(|s| Sheet {
            name: s.name.clone(),
            rows: s.rows.clone(),
        })
        .collect();
    let mut table = Table {
        at: Instant::now(),
        sheets,
        chosen: old.chosen,
        head: old.head,
        fields: old.fields.clone(),
        by: old.by,
        lang: old.lang.clone(),
    };
    if !sheet.is_empty() && sheet != old.sheets[old.chosen].name {
        table = understand(app, table, &sheet)?;
    } else if let Some(fields) = args["fields"].as_array() {
        let mut out: Vec<Option<String>> = vec![];
        for f in fields.iter().take(table.fields.len()) {
            let f = f
                .as_str()
                .filter(|f| headings::FIELDS.contains(f))
                .map(String::from);
            // The last choice counts: the field leaves the column that had it.
            if f.is_some() {
                out.iter_mut().filter(|o| **o == f).for_each(|o| *o = None);
            }
            out.push(f);
        }
        out.resize(table.fields.len(), None);
        table.fields = out;
    }
    let out = show(app, &table, &token)?;
    tables.put(&token, table);
    Ok(out)
}

fn has(text: &str, words: &[&str]) -> bool {
    let low = text.to_lowercase();
    words.iter().any(|w| low.contains(w))
}

const CANCELED: [&str; 11] = [
    "취소",
    "환불",
    "cancel",
    "void",
    "refund",
    "取消",
    "返金",
    "キャンセル",
    "退款",
    "anul",
    "rembours",
];

/// Reads the cells of a row. `None` for a row that holds no card use, such as the sum at the end.
fn understood(
    row: &[String],
    n: usize,
    fields: &[Option<String>],
    lang: &str,
    usual: &str,
) -> Option<Use> {
    let get = |k: &str| {
        fields
            .iter()
            .position(|f| f.as_deref() == Some(k))
            .and_then(|n| row.get(n))
            .map_or("", String::as_str)
    };
    let mut marks = vec![];
    let today = dates::today();
    let (day, with_day) = if get("datetime").is_empty() {
        dates::apart(get("day"))
    } else {
        dates::apart(get("datetime"))
    };
    let time = if get("time").is_empty() {
        with_day
    } else {
        get("time")
    };
    let shop: String = get("shop").chars().take(100).collect();
    let is_day = dates::read_day(day, lang, today).is_some();
    if (day.is_empty() && shop.is_empty())
        || (!is_day
            && row
                .iter()
                .any(|c| has(c, &["합계", "소계", "total", "合計", "合计", "suma"])))
    {
        return None;
    }
    let read_time = dates::read_time(time);
    if read_time.is_none() && !time.is_empty() {
        marks.push("bad_time");
    }
    let next = read_time.as_ref().is_some_and(|t| t.1);
    let on = dates::read_day(day, lang, today)
        .map(|d| dates::plus(d, i64::from(next)))
        .filter(|d| *d <= today)
        .map(dates::iso);
    if on.is_none() {
        marks.push("bad_day");
    }
    if shop.is_empty() {
        marks.push("bad_shop");
    }
    let own = get("currency");
    let paid = if get("amount").is_empty() {
        get("refund")
    } else {
        get("amount")
    };
    let named = match money::named(own, lang) {
        // `840` is a currency too, and not the usual one.
        Named::Nothing if own.contains(|c: char| c.is_ascii_digit()) => Named::Unknown,
        Named::Nothing => money::named(paid, lang),
        named => named,
    };
    let unknown = named == Named::Unknown;
    let currency = match named {
        Named::Known(code) => code,
        _ => usual.to_string(),
    };
    let places = money::digits(&currency).unwrap_or(2);
    let parsed = |k: &str| money::parse(get(k), places).filter(|n| *n != 0);
    let mut status = if has(get("status"), &CANCELED) {
        "canceled"
    } else if has(
        get("status"),
        &["매입", "purchase", "settled", "posted", "売上", "已入账"],
    ) {
        "purchased"
    } else {
        "approved"
    };
    // A canceled amount in a column of its own: alone it is a refund, beside the amount it is taken from it.
    let mut place = "list";
    let amount = match (parsed("amount"), parsed("refund").map(i64::abs)) {
        (Some(a), Some(r)) if a == r => {
            (status, place) = ("canceled", "canceled");
            Some(a)
        }
        (Some(a), Some(r)) if a > r => Some(a - r),
        (None, Some(r)) => Some(-r),
        (a, _) => a,
    };
    if unknown {
        marks.push("bad_currency");
    } else if amount.is_none() {
        marks.push("bad_amount");
    }
    let amount = amount.unwrap_or(0);
    let signed =
        |k: &str| money::parse(get(k), places).map(|v| if amount < 0 { -v.abs() } else { v });
    let (supply, vat) = (signed("supply"), signed("vat"));
    let both = supply.zip(vat);
    if both.is_some_and(|(s, v)| s + v != amount) {
        marks.push("bad_sum");
    }
    let kind = if has(get("kind"), &["개인", "personal", "個人", "个人"]) {
        "personal"
    } else if has(
        get("kind"),
        &["현금", "간이", "기타", "cash", "現金", "现金"],
    ) {
        "other"
    } else {
        "corp"
    };
    let cut = |k: &str, most: usize| get(k).chars().take(most).collect::<String>();
    let set = json!({ "kind": kind, "day": on, "time": read_time.map(|t| t.0), "shop": shop, "issuer": cut("issuer", 40), "number": rules::mask(get("number")), "approval": cut("approval", 30), "amount": amount, "currency": currency,
        "supply": supply.or(vat.map(|v| amount - v)), "vat": vat.or(supply.map(|s| amount - s)), "abroad": has(get("abroad"), &["해외", "overseas", "foreign", "international", "海外", "境外"]), "status": status,
        "biz_number": cut("biz_number", 30), "tax_type": cut("tax_type", 30), "trade": cut("trade", 60), "place": place });
    Some(Use {
        n,
        set: set.as_object().cloned()?,
        marks,
    })
}

/// What two rows of the same use have in common.
fn same(
    day: &str,
    time: &str,
    shop: &str,
    number: &str,
    approval: &str,
    amount: i64,
    currency: &str,
) -> String {
    let card = rules::last4(number);
    if approval.is_empty() {
        format!("{card}|{day}|{time}|{amount}|{currency}|{shop}")
    } else {
        format!("no {approval}|{card}|{day}|{amount}|{currency}")
    }
}

fn uses(book: &Book, table: &Table, usual: &str) -> Vec<Use> {
    let mut out: Vec<Use> = table
        .rows()
        .iter()
        .enumerate()
        .filter_map(|(n, r)| understood(r, n, &table.fields, &table.lang, usual))
        .collect();
    // Some companies write a cancellation with the amount it takes back, and no sign. Then the purchase is there too.
    let bought: HashSet<(String, i64)> = out
        .iter()
        .filter(|u| u.set["status"] != "canceled")
        .map(|u| (u.text("approval").to_string(), u.amount()))
        .chain(
            book.cards
                .iter()
                .filter(|c| c.amount > 0 && c.status != "canceled")
                .map(|c| (c.approval.clone(), c.amount)),
        )
        .filter(|(a, _)| !a.is_empty())
        .collect();
    for u in out
        .iter_mut()
        .filter(|u| u.set["status"] == "canceled" && u.amount() > 0 && u.set["place"] == "list")
    {
        if bought.contains(&(u.text("approval").to_string(), u.amount())) {
            for k in ["amount", "supply", "vat"] {
                if let Some(n) = u.set[k].as_i64() {
                    u.set.insert(k.into(), json!(-n));
                }
            }
        } else {
            u.set.insert("place".into(), json!("canceled"));
        }
    }
    let mut known: HashSet<String> = book
        .cards
        .iter()
        .map(|c| {
            same(
                &c.day,
                c.time.as_deref().unwrap_or(""),
                &c.shop_key,
                &c.number,
                &c.approval,
                c.amount,
                &c.currency,
            )
        })
        .collect();
    let mut here = HashSet::new();
    for u in out.iter_mut().filter(|u| u.can_go()) {
        let key = same(
            u.text("day"),
            u.text("time"),
            &rules::shop(u.text("shop")),
            u.text("number"),
            u.text("approval"),
            u.amount(),
            u.text("currency"),
        );
        if known.contains(&key) {
            u.marks.push("known");
        } else if !here.insert(key) {
            u.marks.push("twice");
        }
    }
    known.clear();
    out
}

/// A purchase a refund can go to by itself.
struct Side<'a> {
    id: i64,
    when: (&'a str, &'a str),
    number: &'a str,
    approval: &'a str,
    amount: i64,
    left: i64,
    currency: &'a str,
}

/// The one purchase with the approval number of a refund. With more than one a person has to choose.
fn purchase<'a>(
    refund: &Side,
    all: &HashMap<&str, Vec<Side<'a>>>,
    taken: &HashMap<i64, i64>,
) -> Option<(i64, bool)> {
    let left = |o: &Side| o.left + taken.get(&o.id).copied().unwrap_or(0);
    let fits = |o: &&Side| {
        let cards = o.number.is_empty()
            || refund.number.is_empty()
            || rules::same_card(o.number, refund.number);
        let earlier = if o.when.1.is_empty() || refund.when.1.is_empty() {
            o.when.0 <= refund.when.0
        } else {
            o.when <= refund.when
        };
        cards && earlier && o.currency == refund.currency && left(o) >= -refund.amount
    };
    match all
        .get(refund.approval)?
        .iter()
        .filter(fits)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [one] => Some((one.id, one.amount == -refund.amount)),
        _ => None,
    }
}

/// `(refund, purchase, whole)` for the refunds among `ids`.
fn matches(refunds: &[Side], purchases: Vec<Side>) -> Vec<(i64, i64, bool)> {
    let mut by: HashMap<&str, Vec<Side>> = HashMap::new();
    for p in purchases {
        by.entry(p.approval).or_default().push(p);
    }
    let (mut taken, mut out) = (HashMap::new(), vec![]);
    for r in refunds.iter().filter(|r| !r.approval.is_empty()) {
        if let Some((to, whole)) = purchase(r, &by, &taken) {
            *taken.entry(to).or_default() += r.amount;
            out.push((r.id, to, whole));
        }
    }
    out
}

fn stored(c: &Card) -> Side<'_> {
    Side {
        id: c.id,
        when: c.when(),
        number: &c.number,
        approval: &c.approval,
        amount: c.amount,
        left: c.left,
        currency: &c.currency,
    }
}

/// Rows of the table stand for card uses that have no id yet: they get one below zero.
fn coming(u: &Use) -> Side<'_> {
    Side {
        id: -1 - u.n as i64,
        when: (u.text("day"), u.text("time")),
        number: u.text("number"),
        approval: u.text("approval"),
        amount: u.amount(),
        left: u.amount(),
        currency: u.text("currency"),
    }
}

fn free(c: &&Card) -> bool {
    c.place == "list" && c.amount > 0 && !c.locked()
}

fn show(app: &App, table: &Table, token: &str) -> Rpc {
    let c = app.db()?;
    let book = Book::read(&c)?;
    let uses = uses(&book, table, &files::usual_currency(&c, &app.env())?);
    let on = |u: &&Use| u.marks.is_empty();
    let refunds: Vec<Side> = uses
        .iter()
        .filter(on)
        .filter(|u| u.amount() < 0)
        .map(coming)
        .collect();
    let purchases = book
        .cards
        .iter()
        .filter(free)
        .map(stored)
        .chain(
            uses.iter()
                .filter(on)
                .filter(|u| u.amount() > 0 && u.set["place"] == "list")
                .map(coming),
        )
        .collect();
    let found = matches(&refunds, purchases);
    let whole = found.iter().filter(|f| f.2).count();
    let known = uses.iter().filter(|u| u.marks.contains(&"known")).count();
    let fresh = uses.iter().filter(on).count();
    let columns: Vec<Value> = table
        .heads()
        .iter()
        .zip(&table.fields)
        .map(|(head, field)| json!({ "head": head, "field": field }))
        .collect();
    let rows: Vec<Value> = uses
        .iter()
        .map(|u| {
            let mut card = u.set.clone();
            card.remove("place");
            if u.marks.iter().any(|m| matches!(*m, "bad_amount" | "bad_currency")) {
                card.insert("amount".into(), Value::Null);
            }
            json!({ "n": u.n, "cells": table.rows()[u.n], "card": card, "on": u.marks.is_empty(), "marks": u.marks })
        })
        .collect();
    Ok(
        json!({ "token": token, "by": table.by, "sheets": table.sheets.iter().map(|s| &s.name).collect::<Vec<_>>(), "sheet": table.sheets[table.chosen].name, "columns": columns, "rows": rows,
        "counts": { "fresh": fresh, "known": known, "odd": uses.len() - fresh - known }, "pairs": whole, "refunds": found.len() - whole, "missing": table.missing() }),
    )
}

pub fn add(c: &Connection, env: &Env, tables: &Tables, args: &Value) -> Rpc {
    let table = tables.get(&s(args, "token"))?;
    let wanted: HashSet<usize> = args["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .map(|n| n as usize)
        .collect();
    if wanted.is_empty() {
        return Err(user("error.nothing_picked"));
    }
    if !table.missing().is_empty() {
        return Err(user("error.no_table"));
    }
    let book = Book::read(c)?;
    let picked: Vec<Use> = uses(&book, &table, &files::usual_currency(c, env)?)
        .into_iter()
        .filter(|u| wanted.contains(&u.n))
        .collect();
    if let Some(bad) = picked
        .iter()
        .filter(|u| !u.can_go())
        .flat_map(|u| &u.marks)
        .find(|m| m.starts_with("bad"))
    {
        return Err(user(bad.replacen('_', ".", 1)));
    }
    let batch = unique();
    let (mut keep, mut ids) = (Keep::default(), HashMap::new());
    for u in &picked {
        let mut set = u.set.clone();
        set.insert("batch".into(), json!(batch));
        if u.marks.contains(&"bad_sum") {
            // Two values that do not fit the amount say nothing about the tax.
            set.insert("supply".into(), Value::Null);
            set.insert("vat".into(), Value::Null);
        }
        let id = edit::put(c, &mut set)?;
        keep.made("cards", id);
        ids.insert(-1 - u.n as i64, id);
    }
    let refunds: Vec<Side> = picked
        .iter()
        .filter(|u| u.amount() < 0)
        .map(coming)
        .collect();
    let purchases = book
        .cards
        .iter()
        .filter(free)
        .map(stored)
        .chain(
            picked
                .iter()
                .filter(|u| u.amount() > 0 && u.set["place"] == "list")
                .map(coming),
        )
        .collect();
    let (mut moved, mut linked) = (0, 0);
    for (refund, to, whole) in matches(&refunds, purchases) {
        if (if whole {
            &args["pairs"]
        } else {
            &args["refunds"]
        }) == &json!(false)
        {
            continue;
        }
        let real = |id: i64| ids.get(&id).copied().unwrap_or(id);
        edit::tie(c, &mut keep, real(refund), Some(real(to)))?;
        *(if whole { &mut moved } else { &mut linked }) += 1;
    }
    Ok(json!({ "n": picked.len(), "moved": moved, "linked": linked, "undo": keep.done(c)? }))
}
