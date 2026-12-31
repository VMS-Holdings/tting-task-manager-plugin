//! What was read, before it is put in. Kept in the settings as the texts a person sees and corrects; every number and warning is
//! worked out from those texts each time.
use crate::amount::{self, Money, TOP, typed_qty};
use crate::book::{self, GROUPS, Item, Items, Line, Month, NAME_MAX, Owed, PRODUCT_MAX, Stock};
use crate::rpc::{Out, Rpc, s, user};
use crate::view::{self, View};
use crate::{day, db};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashSet};

/// A reading that has not come back by then was lost.
const READING_MS: i64 = 200_000;

pub fn kept(c: &Connection) -> Out<Value> {
    let mut d = db::setting(c, "draft")?;
    if d["status"] == "reading" && day::now_ms() - d["at"].as_i64().unwrap_or(0) > READING_MS {
        d["status"] = json!("failed");
    }
    Ok(d)
}

pub fn keep(c: &Connection, d: &Value) -> Out<()> {
    Ok(db::put_setting(c, "draft", d)?)
}

type Bad = Map<String, Value>;

#[derive(Default)]
struct Card {
    month: String,
    as_of: Option<NaiveDate>,
    group: Option<usize>,
    lines: Vec<Line>,
    owed: Vec<Owed>,
    stock: Vec<Stock>,
    /// Safety stock and "not stock" as they are on the card.
    items: Vec<(String, Option<i64>, bool)>,
    people: Option<i64>,
    /// The card with what was worked out.
    json: Value,
}

fn name_of(r: &Value, most: usize, bad: &mut Bad) -> String {
    let name = amount::clip(&s(r, "name"));
    if name.is_empty() {
        bad.insert("name".into(), json!("bad.name"));
    } else if name.chars().count() > most {
        bad.insert("name".into(), json!("bad.long"));
    }
    name
}

fn told(bad: Bad) -> Value {
    if bad.is_empty() { Value::Null } else { Value::Object(bad) }
}

fn blank(r: &Value, keys: &[&str]) -> bool {
    keys.iter().all(|k| s(r, k).is_empty())
}

/// An amount in a box, or why it is not one. An empty box is `None` when it may be empty.
fn money_box(v: &View, text: &str, may: bool) -> Result<Option<i64>, &'static str> {
    match v.money.typed(text) {
        Some(n) => Ok(Some(n)),
        None if may && text.trim().is_empty() => Ok(None),
        None => Err("bad.amount"),
    }
}

pub struct StockRow {
    pub stock: Stock,
    pub safety: Option<i64>,
}

/// One product as a person wrote it. Also for the panel of the stock screen.
pub fn stock_row(v: &View, r: &Value) -> Result<StockRow, Value> {
    let mut bad = Bad::new();
    let name = name_of(r, PRODUCT_MAX, &mut bad);
    let qty = typed_qty(&s(r, "qty_text"), &v.money.lang);
    if qty.is_none() {
        bad.insert("qty".into(), json!("bad.qty"));
    }
    let mut money = |field: &str| money_box(v, &s(r, &format!("{field}_text")), true).unwrap_or_else(|k| {
        bad.insert(field.into(), json!(k));
        None
    });
    let (price, given) = (money("price"), money("amount"));
    let text = s(r, "safety_text");
    let safety = typed_qty(&text, &v.money.lang).filter(|n| *n >= 0);
    if !text.is_empty() && safety.is_none() {
        bad.insert("safety".into(), json!("bad.safety"));
    }
    let qty = qty.unwrap_or(0);
    if price.is_some_and(|p| (qty as i128 * p as i128 / 1000).abs() > TOP as i128) {
        bad.insert("price".into(), json!("bad.amount"));
    }
    if !bad.is_empty() {
        return Err(Value::Object(bad));
    }
    let given = given.filter(|g| price.is_none_or(|p| book::by_price(qty, p) != *g));
    Ok(StockRow { stock: Stock { id: 0, key: amount::key(&name), name, qty, price, given }, safety })
}

/// One customer as a person wrote it.
pub fn owed_row(v: &View, r: &Value, as_of: Option<NaiveDate>) -> Result<Owed, Value> {
    let mut bad = Bad::new();
    let name = name_of(r, NAME_MAX, &mut bad);
    let balance = money_box(v, &s(r, "balance_text"), false).unwrap_or_else(|k| {
        bad.insert("balance".into(), json!(k));
        None
    });
    let text = s(r, "oldest");
    let oldest = day::read(&text);
    if !text.is_empty() && (oldest.is_none() || as_of.is_some() && oldest > as_of) {
        bad.insert("oldest".into(), json!("bad.oldest"));
    }
    if bad.is_empty() { Ok(Owed { id: 0, key: amount::key(&name), name, balance: balance.unwrap_or(0), oldest }) } else { Err(Value::Object(bad)) }
}

/// One line of a month as a person wrote it.
pub fn line_row(v: &View, r: &Value) -> Result<Line, Value> {
    let mut bad = Bad::new();
    let name = name_of(r, NAME_MAX, &mut bad);
    match money_box(v, &s(r, "amount_text"), false) {
        Ok(n) if bad.is_empty() => Ok(book::line(&name, n.unwrap_or(0))),
        Err(k) => {
            bad.insert("amount".into(), json!(k));
            Err(told(bad))
        }
        _ => Err(told(bad)),
    }
}

pub fn people(text: &str, lang: &str) -> Option<i64> {
    typed_qty(text, lang).filter(|n| n % 1000 == 0).map(|n| n / 1000).filter(|n| (0..=book::PEOPLE_MAX).contains(n))
}

fn read_card(v: &View, c: &Connection, given: &Value) -> Out<Card> {
    let kind = s(given, "kind");
    let mut out = Card { month: s(given, "month"), group: book::group(&s(given, "group")), ..Card::default() };
    let mut bad = None;
    let list = kind == "receivables" || kind == "stock";
    if list {
        out.as_of = day::read(&s(given, "as_of"));
        out.month = out.as_of.map(day::month_of).unwrap_or_default();
        if out.as_of.is_some_and(|d| d > v.today) {
            bad = Some("bad.as_of");
        }
    }
    if day::first(&out.month).is_none() {
        out.month.clear();
        bad = Some(if list { "bad.no_as_of" } else { "bad.month" });
    } else if bad.is_none() && out.month > day::month_of(v.today) {
        bad = Some("bad.month_late");
    }
    if kind == "amounts" && out.group.is_none() {
        bad = bad.or(Some("bad.group"));
    }
    let mut rows = vec![];
    for r in given["rows"].as_array().into_iter().flatten() {
        let mut row = json!({ "name": s(r, "name"), "bad": null });
        match kind.as_str() {
            "amounts" => {
                row["amount_text"] = json!(s(r, "amount_text"));
                if !blank(r, &["name", "amount_text"]) {
                    match line_row(v, r) {
                        Ok(l) => {
                            row["amount"] = json!(l.amount);
                            out.lines.push(l);
                        }
                        Err(b) => row["bad"] = b,
                    }
                }
            }
            "receivables" => {
                row["balance_text"] = json!(s(r, "balance_text"));
                row["oldest"] = json!(s(r, "oldest"));
                if !blank(r, &["name", "balance_text", "oldest"]) {
                    match owed_row(v, r, out.as_of) {
                        Ok(l) => {
                            row["balance"] = json!(l.balance);
                            out.owed.push(l);
                        }
                        Err(b) => row["bad"] = b,
                    }
                }
            }
            "stock" => {
                let not_stock = r["not_stock"] == true;
                for k in ["qty_text", "price_text", "amount_text", "safety_text"] {
                    row[k] = json!(s(r, k));
                }
                row["not_stock"] = json!(not_stock);
                row["marks"] = json!([]);
                if !blank(r, &["name", "qty_text", "price_text", "amount_text", "safety_text"]) {
                    match stock_row(v, r) {
                        Ok(StockRow { stock: x, safety }) => {
                            let item = Item { name: String::new(), safety, not_stock };
                            row["qty"] = json!(x.qty);
                            row["price"] = json!(x.price);
                            row["amount"] = json!(x.amount());
                            row["marks"] = json!(view::marks(&x, Some(&item)));
                            out.items.push((x.name.clone(), safety, not_stock));
                            out.stock.push(x);
                        }
                        Err(b) => row["bad"] = b,
                    }
                }
            }
            _ => {}
        }
        rows.push(row);
    }
    if kind == "people" {
        out.people = people(&s(given, "people_text"), &v.money.lang);
        if out.people.is_none() {
            bad = bad.or(Some("bad.people"));
        }
    } else if out.lines.is_empty() && out.owed.is_empty() && out.stock.is_empty() && rows.iter().all(|r| r["bad"].is_null()) {
        bad = bad.or(Some("bad.empty"));
    }
    let most = match kind.as_str() {
        "amounts" => book::LINES_MAX,
        "receivables" => book::OWED_MAX,
        _ => book::STOCK_MAX,
    };
    if rows.len() > most {
        bad = bad.or(Some("bad.many"));
    }
    let how = Some(s(given, "how")).filter(|h| ["merge", "keep"].contains(&h.as_str())).unwrap_or_else(|| "replace".into());
    let there = if out.month.is_empty() { Month::default() } else { book::month(c, &out.month)? };
    let sums = put_together(&there, &out, &kind, how == "merge", &v.items);
    let known = sums.now.is_some();
    out.json = json!({ "id": s(given, "id"), "kind": kind, "on": given["on"] != false, "month": out.month, "as_of": out.as_of.map(day::write).unwrap_or_default(),
        "group": out.group.map_or("", |g| GROUPS[g]), "how": how, "rows": rows, "people_text": s(given, "people_text"), "two_tables": given["two_tables"] == true,
        "sum": sums.sum, "now": sums.now.map(|(n, sum)| json!({ "n": n, "sum": sum })), "after": sums.after.filter(|_| known), "gone": sums.gone, "left_out": sums.left_out,
        "checks": [], "bad": bad });
    Ok(out)
}

#[derive(Default)]
struct Sums {
    sum: Option<i64>,
    now: Option<(usize, i64)>,
    after: Option<i64>,
    gone: usize,
    left_out: usize,
}

fn with_items(card: &Card, items: &Items) -> Items {
    let mut out = items.clone();
    for (name, safety, not_stock) in &card.items {
        out.insert(amount::key(name), Item { name: name.clone(), safety: *safety, not_stock: *not_stock });
    }
    out
}

fn put_together(there: &Month, card: &Card, kind: &str, merge: bool, items: &Items) -> Sums {
    let gone = |old: Vec<&String>, new: HashSet<&String>| old.into_iter().filter(|k| !new.contains(k)).count();
    if let Some(n) = card.people {
        return Sums { sum: Some(n), now: there.people.map(|p| (1, p)), after: Some(n), ..Sums::default() };
    }
    if kind == "amounts" {
        let g = card.group.unwrap_or(0);
        let old: &[Line] = if card.group.is_some() { &there.groups[g] } else { &[] };
        let sum = |l: &[Line]| l.iter().map(|l| l.amount).sum::<i64>();
        return Sums {
            sum: Some(sum(&card.lines)),
            now: (!old.is_empty()).then(|| (old.len(), sum(old))),
            after: Some(sum(&book::join_lines(old, &card.lines, merge))),
            gone: gone(old.iter().map(|l| &l.key).collect(), card.lines.iter().map(|l| &l.key).collect()),
            left_out: 0,
        };
    }
    let as_of = card.as_of.unwrap_or_default();
    if card.stock.is_empty() {
        let old = there.owed.as_ref().map_or(&[][..], |l| &l.rows);
        let of = |rows: Vec<Owed>| Month { owed: Some(book::List { as_of, rows }), ..Month::default() }.owed_sum();
        if !card.owed.is_empty() {
            return Sums {
                sum: of(card.owed.clone()),
                now: there.owed_sum().map(|x| (old.len(), x)),
                after: of(book::join_owed(old, &card.owed, merge)),
                gone: gone(old.iter().map(|l| &l.key).collect(), card.owed.iter().map(|l| &l.key).collect()),
                left_out: 0,
            };
        }
        return Sums::default();
    }
    let old = there.stock.as_ref().map_or(&[][..], |l| &l.rows);
    let all = with_items(card, items);
    let of = |rows: Vec<Stock>| Month { stock: Some(book::List { as_of, rows }), ..Month::default() }.stock_sum(&all);
    Sums {
        sum: of(card.stock.clone()),
        now: there.stock_sum(items).map(|x| (old.len(), x)),
        after: of(book::join_stock(old, &card.stock, merge)),
        gone: gone(old.iter().map(|l| &l.key).collect(), card.stock.iter().map(|l| &l.key).collect()),
        left_out: card.stock.iter().filter(|r| r.out(all.get(&r.key)).is_some()).count(),
    }
}

/// Goes in when it is put in: checked, and not left as the month is.
fn goes(card: &Value) -> bool {
    card["on"] == true && (card["how"] != "keep" || card["now"].is_null())
}

fn read_all(v: &View, c: &Connection, cards: &Value) -> Out<Vec<Card>> {
    let mut out = cards.as_array().into_iter().flatten().map(|x| read_card(v, c, x)).collect::<Out<Vec<_>>>()?;
    let target = |x: &Card| (x.month.clone(), x.json["kind"].clone(), x.group.filter(|_| x.json["kind"] == "amounts"));
    let mut seen = vec![];
    for x in &mut out {
        if goes(&x.json) && x.json["bad"].is_null() {
            if seen.contains(&target(x)) {
                x.json["bad"] = json!("bad.same_card");
            }
            seen.push(target(x));
        }
    }
    Ok(out)
}

/// The totals written in the reports against the sums of what was read.
fn check(v: &View, cards: &mut [Card], totals: &Value) -> Vec<Value> {
    let mut apart = vec![];
    for t in totals.as_array().into_iter().flatten() {
        let (month, of, name, amount) = (s(t, "month"), s(t, "of"), s(t, "name"), t["amount"].as_i64().unwrap_or(0));
        let line = |sum: i64| json!({ "name": name, "ok": sum == amount, "diff": sum - amount });
        let of_group = |g: usize| cards.iter().find(|x| x.month == month && x.json["kind"] == "amounts" && x.group == Some(g)).map(|x| x.lines.iter().map(|l| l.amount).sum::<i64>());
        // A total of no month belongs to the only card of its kind, also after a person gave that card its month.
        let at = |g: Option<usize>, kind: &str| {
            let of_kind = |x: &Card| x.json["kind"] == kind && (g.is_none() || x.group == g);
            let one = month.is_empty() && cards.iter().filter(|x| of_kind(x)).count() == 1;
            cards.iter().position(|x| of_kind(x) && (one || x.month == month))
        };
        let found: Option<(usize, i64)> = match of.as_str() {
            "wages" => {
                let wages = amount::key(&v.say.t("sample.wages", &[]));
                at(Some(book::LABOR), "amounts").map(|i| (i, cards[i].lines.iter().find(|l| l.key == wages).map_or_else(|| cards[i].lines.iter().map(|l| l.amount).sum(), |l| l.amount)))
            }
            "receivables" => at(None, "receivables").map(|i| {
                let rows = &cards[i].owed;
                let all: i64 = rows.iter().map(|r| r.balance).sum();
                (i, if all == amount { all } else { rows.iter().map(|r| r.balance.max(0)).sum() })
            }),
            "stock" => at(None, "stock").map(|i| {
                let all: i64 = cards[i].stock.iter().filter_map(Stock::amount).sum();
                (i, if all == amount { all } else { cards[i].json["sum"].as_i64().unwrap_or(0) })
            }),
            g => match book::group(g) {
                Some(g) => at(Some(g), "amounts").map(|i| (i, cards[i].lines.iter().map(|l| l.amount).sum())),
                None => {
                    let sum = |gs: &[usize]| gs.iter().any(|g| of_group(*g).is_some()).then(|| gs.iter().map(|g| of_group(*g).unwrap_or(0)).sum::<i64>());
                    let got = match g {
                        "gross" => sum(&[book::SALES]).map(|x| x - sum(&[book::COGS]).unwrap_or(0)),
                        "expenses" => sum(&[book::LABOR, book::OTHER]),
                        "profit" => sum(&[book::SALES]).map(|x| x - sum(&[book::COGS, book::LABOR, book::OTHER]).unwrap_or(0)),
                        _ => None,
                    };
                    if let Some(x) = got {
                        let mut l = line(x);
                        l["month"] = json!(month);
                        apart.push(l);
                    }
                    None
                }
            },
        };
        if let Some((i, sum)) = found
            && let Some(list) = cards[i].json["checks"].as_array_mut()
        {
            list.push(line(sum));
        }
    }
    apart
}

/// The draft as the screen shows it.
pub fn shown(v: &View, c: &Connection, d: &Value) -> Rpc {
    if d.is_null() {
        return Ok(Value::Null);
    }
    let mut out = json!({ "text": d["text"], "csv": d["csv"] == true, "sample": d["sample"] == true, "status": d["status"], "cards": [], "checks": [], "skipped": [] });
    if d["status"] == "ready" {
        let mut cards = read_all(v, c, &d["cards"])?;
        out["checks"] = json!(check(v, &mut cards, &d["totals"]));
        out["cards"] = json!(cards.into_iter().map(|x| x.json).collect::<Vec<_>>());
        out["skipped"] = d["skipped"].clone();
    }
    Ok(out)
}

/// What was corrected on the screen.
pub fn update(v: &View, c: &Connection, cards: &Value) -> Rpc {
    let mut d = kept(c)?;
    if d["status"] != "ready" {
        return Err(user("error.gone"));
    }
    if cards.is_array() {
        d["cards"] = json!(read_all(v, c, cards)?.into_iter().map(|x| x.json).collect::<Vec<_>>());
        keep(c, &d)?;
    }
    shown(v, c, &d)
}

/// Puts in every checked card or none.
pub fn apply(v: &View, c: &Connection, cards: &Value) -> Rpc {
    let now = update(v, c, cards)?;
    let read = read_all(v, c, &now["cards"])?;
    let going: Vec<&Card> = read.iter().filter(|x| goes(&x.json)).collect();
    if going.is_empty() {
        return Err(user("error.nothing_on"));
    }
    if going.iter().any(|x| !x.json["bad"].is_null() || x.json["rows"].as_array().into_iter().flatten().any(|r| !r["bad"].is_null())) {
        return Ok(json!({ "wrong": true, "draft": now }));
    }
    // What the month has was shown with the choice. When that changed since, nobody chose to replace it.
    let shown = |x: &Card| cards.as_array().into_iter().flatten().find(|y| y["id"] == x.json["id"]).and_then(|y| y.get("now"));
    if going.iter().any(|x| !x.json["now"].is_null() && shown(x).is_some_and(|n| *n != x.json["now"])) {
        return Ok(json!({ "wrong": true, "changed": true, "draft": now }));
    }
    let months: Vec<String> = going.iter().map(|x| x.month.clone()).collect::<BTreeSet<_>>().into_iter().collect();
    let last = months.last().cloned().unwrap_or_default();
    let before = book::snapshot(c, &months)?;
    let draft = kept(c)?;
    let sample = draft["sample"] == true;
    for x in going {
        let merge = x.json["how"] == "merge";
        let there = book::month(c, &x.month)?;
        match (x.json["kind"].as_str().unwrap_or_default(), x.group, x.as_of) {
            ("amounts", Some(g), _) => book::set_lines(c, &x.month, g, &book::join_lines(&there.groups[g], &x.lines, merge), sample)?,
            ("receivables", _, Some(d)) => {
                let old = there.owed.map_or((d, vec![]), |l| (l.as_of, l.rows));
                book::set_owed(c, &x.month, if merge { d.max(old.0) } else { d }, &book::join_owed(&old.1, &x.owed, merge), sample)?;
            }
            ("stock", _, Some(d)) => {
                let old = there.stock.map_or((d, vec![]), |l| (l.as_of, l.rows));
                book::set_stock(c, &x.month, if merge { d.max(old.0) } else { d }, &book::join_stock(&old.1, &x.stock, merge), sample)?;
                for (name, safety, not_stock) in &x.items {
                    book::set_item(c, name, Some(*safety), Some(*not_stock), sample)?;
                }
            }
            _ => book::set_people(c, &x.month, x.people, sample)?,
        }
    }
    book::touch(c, &v.money)?;
    keep(c, &Value::Null)?;
    db::put_setting(c, "undo", &json!({ "month": last, "before": before, "draft": draft }))?;
    Ok(json!({ "month": last }))
}

pub fn undo(v: &View, c: &Connection) -> Rpc {
    let u = db::setting(c, "undo")?;
    if u.is_null() {
        return Err(user("error.no_undo"));
    }
    book::restore(c, &u["before"])?;
    book::touch(c, &v.money)?;
    if !u["draft"].is_null() {
        keep(c, &u["draft"])?;
    }
    Ok(json!({ "month": u["month"], "draft": !u["draft"].is_null() }))
}

/// The boxes hold numbers as the language writes them: they are written again when it changes.
pub fn translate(c: &Connection, from: &Money, lang: &str) -> Out<()> {
    let to = Money { cur: from.cur.clone(), lang: lang.into() };
    let mut d = kept(c)?;
    for card in d["cards"].as_array_mut().into_iter().flatten() {
        for r in card["rows"].as_array_mut().into_iter().flatten() {
            for k in ["amount_text", "balance_text", "price_text"] {
                if let Some(n) = from.typed(&s(r, k)) {
                    r[k] = json!(to.digits(n, false));
                }
            }
            for k in ["qty_text", "safety_text"] {
                if let Some(n) = typed_qty(&s(r, k), &from.lang) {
                    r[k] = json!(amount::show_qty(n, lang));
                }
            }
        }
    }
    if d["cards"].is_array() { keep(c, &d) } else { Ok(()) }
}
