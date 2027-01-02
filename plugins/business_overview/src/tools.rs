//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first. The card
//! and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::amount::{self, show_qty};
use crate::app::App;
use crate::book::{self, GROUPS, Line, List, NAME_MAX, Owed, PRODUCT_MAX, Stock};
use crate::contract::{self, Act, EDIT_AMOUNTS, EDIT_FROM, EDIT_OWED, EDIT_STOCK, EDIT_TODOS, EDITS, FROM, LOOK, OVERVIEW, OWED, PROFIT, SAMPLE, SETTINGS, STOCK, TODOS, TODOS_MOST, tell};
use crate::rpc::{Fault, Out, Rpc, s};
use crate::view::{Say, View};
use crate::{day, db, edit, look, others, sample};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Names on a card, and candidates in an answer.
const NAMED: usize = 5;
/// Lines in a refusal.
const TOLD: usize = 30;

type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

struct Plan<'a> {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work<'a>,
}

fn quiet<'a>(work: Work<'a>) -> Out<Plan<'a>> {
    Ok(Plan { title: String::new(), rows: vec![], stamp: String::new(), work })
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn stamp(of: impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

fn qty(q: i64) -> Value {
    if q % 1000 == 0 { json!(q / 1000) } else { json!(q as f64 / 1000.0) }
}

/// A month given by the assistant.
fn month_of(v: &View, args: &Value, key: &str) -> Out<Option<String>> {
    let m = s(args, key);
    if m.is_empty() {
        return Ok(None);
    }
    match edit::bad_month(v, &m) {
        Some("bad.month_late") => Err(tell(format!("`{key}` is later than this month, {}.", day::month_of(v.today)))),
        Some(_) => Err(tell(format!("`{key}` must be written as YYYY-MM."))),
        None => Ok(Some(m)),
    }
}

fn name_of(r: &Value, key: &str, most: usize) -> Out<String> {
    let name = amount::clip(&s(r, key));
    if name.is_empty() || name.chars().count() > most {
        return Err(tell(format!("Every name must have 1 to {most} characters. Nothing was changed.")));
    }
    Ok(name)
}

fn money(v: &View, r: &Value, key: &str) -> Out<Option<i64>> {
    if r[key].is_null() {
        return Ok(None);
    }
    v.money.of_json(&r[key]).map(Some).ok_or_else(|| tell(format!("`{key}` must be a plain number in {}. Nothing was changed.", v.money.cur)))
}

fn quantity(r: &Value, key: &str) -> Out<Option<i64>> {
    match &r[key] {
        Value::Null => Ok(None),
        x => amount::typed_qty(&x.to_string(), "en").map(Some).ok_or_else(|| tell(format!("`{key}` must be a number with at most three decimals. Nothing was changed."))),
    }
}

fn day_of(r: &Value, key: &str) -> Out<Option<NaiveDate>> {
    let text = s(r, key);
    if text.is_empty() {
        return Ok(None);
    }
    day::read(&text).map(Some).ok_or_else(|| tell(format!("`{key}` must be written as YYYY-MM-DD.")))
}

fn many<'a>(args: &'a Value, key: &str, most: usize) -> Out<&'a Vec<Value>> {
    args[key].as_array().filter(|l| !l.is_empty() && l.len() <= most).ok_or_else(|| tell(format!("`{key}` must hold 1 to {most} entries.")))
}

/// The one row with this name. Several that fit are told, not chosen from.
fn find<'a, T>(rows: &'a [T], name: &str, of: fn(&T) -> &str) -> Out<&'a T> {
    let key = amount::key(name);
    if let Some(r) = rows.iter().find(|r| amount::key(of(r)) == key) {
        return Ok(r);
    }
    let near: Vec<&T> = rows.iter().filter(|r| !key.is_empty() && amount::key(of(r)).contains(&key)).collect();
    match near[..] {
        [one] => Ok(one),
        [] => Err(tell(format!("There is no line named \"{name}\" here. Nothing was changed."))),
        _ => Err(tell(format!("\"{name}\" fits several lines: {}. Ask which one. Nothing was changed.", near.iter().take(NAMED * 2).map(|r| format!("\"{}\"", of(r))).collect::<Vec<_>>().join(", ")))),
    }
}

/// What a card says about names: a few of them and how many more.
fn named(say: &Say, names: &[String]) -> String {
    let mut out: Vec<String> = names.iter().take(NAMED).cloned().collect();
    if names.len() > NAMED {
        out.push(say.t("card.more", &[("n", (names.len() - NAMED).to_string())]));
    }
    out.join("\n")
}

/// The lines of a refusal, and how many more there are.
fn told(lines: &[String]) -> String {
    let more = if lines.len() > TOLD { format!(" and {} more", lines.len() - TOLD) } else { String::new() };
    format!("{}{more}", lines.iter().take(TOLD).cloned().collect::<Vec<_>>().join(", "))
}

/// The answer when there is data already and nothing said what to do with it.
fn there(what: &str, m: &str, now: Vec<String>) -> Fault {
    tell(format!("{m} already has {what}: {}. Nothing was put in. Tell the user, and either merge (`merge: true`) or replace it with `replace_{what}`.", told(&now)))
}

/// `now`, `after` and the lines that go, on the card of a replacement.
fn replaced(say: &Say, what: String, now: (usize, String), after: (usize, String), gone: Vec<String>) -> (String, Vec<(String, String)>) {
    let line = |(n, amount): (usize, String)| say.t("card.lines", &[("n", n.to_string()), ("amount", amount)]);
    let mut rows = vec![(say.t("card.now", &[]), line(now)), (say.t("card.after", &[]), line(after))];
    if !gone.is_empty() {
        rows.push((say.t("card.gone", &[]), named(say, &gone)));
    }
    (say.t("card.replace", &[("what", what)]), rows)
}

/// The names of `old` that are not in `new`.
fn missing<'a>(old: impl Iterator<Item = (&'a String, &'a String)>, new: &[&String]) -> Vec<String> {
    old.filter(|(k, _)| !new.contains(k)).map(|(_, n)| n.clone()).collect()
}

fn put_amounts<'a>(v: &'a View, c: &Connection, args: &Value, replace: bool) -> Out<Plan<'a>> {
    let month = month_of(v, args, "month")?.ok_or_else(|| tell("`month` is needed."))?;
    let now = book::month(c, &month)?;
    let merge = args["merge"] == true;
    let people = args["people"].as_i64();
    if let (Some(n), Some(was)) = (people, now.people)
        && n != was
        && !merge
    {
        return Err(tell(format!("{month} already has {was} people. Nothing was put in. Tell the user, then use `merge: true` to change it.")));
    }
    let g = match book::group(&s(args, "group")) {
        Some(g) => g,
        None if people.is_some() && args["lines"].is_null() && args["none"].is_null() => {
            return quiet(Box::new(move |c| {
                book::set_people(c, &month, people, false)?;
                book::touch(c, &v.money)?;
                done(format!("{month}: {} people.", people.unwrap_or(0)), json!({ "month": month, "people": people }))
            }));
        }
        None => return Err(tell(format!("`group` is needed, one of: {}. Nothing was put in.", GROUPS.join(", ")))),
    };
    let old = now.groups[g].clone();
    if let Some(none) = args["none"].as_bool().filter(|none| *none || args["lines"].is_null()) {
        if none && (!old.is_empty() || !args["lines"].is_null()) {
            return Err(tell(format!("`none` is only for a group without lines. {month} {} has {} lines.", GROUPS[g], old.len())));
        }
        return quiet(Box::new(move |c| {
            book::set_none(c, &month, g, none)?;
            if people.is_some() {
                book::set_people(c, &month, people, false)?;
            }
            book::touch(c, &v.money)?;
            done(format!("{month} {}: {}", GROUPS[g], if none { "none this month." } else { "no longer said to be none." }), json!({ "month": month, "group": GROUPS[g], "none": none }))
        }));
    }
    let lines = many(args, "lines", book::LINES_MAX)?
        .iter()
        .map(|r| Ok(book::line(&name_of(r, "name", NAME_MAX)?, money(v, r, "amount")?.ok_or_else(|| tell("Every line needs an `amount`."))?)))
        .collect::<Out<Vec<Line>>>()?;
    if !old.is_empty() && !merge && !replace {
        return Err(there("amounts", &month, old.iter().map(|l| format!("\"{}\" {}", l.name, v.money.plain(l.amount))).collect()));
    }
    let new = book::join_lines(&old, &lines, merge && !replace);
    let sum = |l: &[Line]| l.iter().map(|l| l.amount).sum::<i64>();
    let keys: Vec<&String> = new.iter().map(|l| &l.key).collect();
    let gone = missing(old.iter().map(|l| (&l.key, &l.name)), &keys);
    let what = format!("{} {}", v.say.month(&month), v.say.group(g));
    let (title, rows) = replaced(&v.say, what, (old.len(), v.money.show(sum(&old))), (new.len(), v.money.show(sum(&new))), gone);
    let mark = stamp(old.iter().map(|l| (&l.name, l.amount)).collect::<Vec<_>>());
    let work: Work = Box::new(move |c| {
        book::set_lines(c, &month, g, &new, false)?;
        if people.is_some() {
            book::set_people(c, &month, people, false)?;
        }
        book::touch(c, &v.money)?;
        done(format!("{month} {}: {} lines, {}.", GROUPS[g], new.len(), v.money.show(sum(&new))), json!({ "month": month, "group": GROUPS[g], "lines": new.len(), "sum": v.money.plain(sum(&new)) }))
    });
    Ok(Plan { title, rows, stamp: mark, work })
}

/// The month and the day of a balance.
fn balance_day(v: &View, args: &Value) -> Out<(String, NaiveDate)> {
    let month = month_of(v, args, "month")?;
    let given = day_of(args, "as_of")?;
    let as_of = match (given, &month) {
        (Some(d), Some(m)) if day::month_of(d) != *m => return Err(tell("`as_of` must be a day in `month`.")),
        (Some(d), _) => d,
        (None, Some(m)) => day::end(m, v.today).unwrap_or(v.today),
        _ => return Err(tell("`month` or `as_of` is needed.")),
    };
    if as_of > v.today {
        return Err(tell("`as_of` is after today."));
    }
    Ok((day::month_of(as_of), as_of))
}

fn put_owed<'a>(v: &'a View, c: &Connection, args: &Value, replace: bool) -> Out<Plan<'a>> {
    let (month, as_of) = balance_day(v, args)?;
    let merge = args["merge"] == true && !replace;
    let given = many(args, "customers", book::OWED_MAX)?
        .iter()
        .map(|r| {
            let name = name_of(r, "name", NAME_MAX)?;
            let balance = money(v, r, "balance")?.ok_or_else(|| tell("Every customer needs a `balance`."))?;
            let oldest = day_of(r, "oldest")?;
            if oldest.is_some_and(|d| d > as_of) {
                return Err(tell(format!("`oldest` of \"{name}\" is after {}.", day::write(as_of))));
            }
            Ok(Owed { id: 0, key: amount::key(&name), name, balance, oldest })
        })
        .collect::<Out<Vec<Owed>>>()?;
    let now = book::month(c, &month)?;
    let was = v.money.show(now.owed_sum().unwrap_or(0));
    let old = now.owed.map_or((as_of, vec![]), |l| (l.as_of, l.rows));
    if !old.1.is_empty() && !merge && !replace {
        return Err(there("receivables", &month, old.1.iter().map(|r| format!("\"{}\" {}", r.name, v.money.plain(r.balance))).collect()));
    }
    let as_of = if merge { as_of.max(old.0) } else { as_of };
    let new = book::join_owed(&old.1, &given, merge);
    let keys: Vec<&String> = new.iter().map(|l| &l.key).collect();
    let gone = missing(old.1.iter().map(|l| (&l.key, &l.name)), &keys);
    let sum = book::Month { owed: Some(List { as_of, rows: new.clone() }), ..Default::default() }.owed_sum().unwrap_or(0);
    let what = format!("{} {}", v.say.month(&month), v.say.t("metric.receivables", &[]));
    let (title, rows) = replaced(&v.say, what, (old.1.len(), was), (new.len(), v.money.show(sum)), gone);
    let mark = stamp((old.0, old.1.iter().map(|r| (&r.name, r.balance, r.oldest)).collect::<Vec<_>>()));
    let work: Work = Box::new(move |c| {
        book::set_owed(c, &month, as_of, &new, false)?;
        book::touch(c, &v.money)?;
        done(format!("Receivables as of {}: {} customers, {}.", day::write(as_of), new.len(), v.money.show(sum)), json!({ "month": month, "as_of": day::write(as_of), "customers": new.len(), "sum": v.money.plain(sum) }))
    });
    Ok(Plan { title, rows, stamp: mark, work })
}

/// An amount apart from the price is kept only when it is not the same.
fn product(name: String, qty: i64, price: Option<i64>, given: Option<i64>) -> Stock {
    let given = given.filter(|g| price.is_none_or(|p| book::by_price(qty, p) != *g));
    Stock { id: 0, key: amount::key(&name), name, qty, price, given }
}

fn put_stock<'a>(v: &'a View, c: &Connection, args: &Value, replace: bool) -> Out<Plan<'a>> {
    let (month, as_of) = balance_day(v, args)?;
    let merge = args["merge"] == true && !replace;
    let mut items = v.items.clone();
    let mut set = vec![];
    let given = many(args, "products", book::STOCK_MAX)?
        .iter()
        .map(|r| {
            let name = name_of(r, "name", PRODUCT_MAX)?;
            let n = quantity(r, "quantity")?.ok_or_else(|| tell("Every product needs a `quantity`."))?;
            let safety = safety_of(r)?;
            set.push((name.clone(), safety, r["not_stock"].as_bool()));
            let item = items.entry(amount::key(&name)).or_default();
            item.not_stock = r["not_stock"].as_bool().unwrap_or(item.not_stock);
            Ok(product(name, n, money(v, r, "price")?, money(v, r, "amount")?))
        })
        .collect::<Out<Vec<Stock>>>()?;
    let now = book::month(c, &month)?;
    let was = v.money.show(now.stock_sum(&v.items).unwrap_or(0));
    let old = now.stock.map_or((as_of, vec![]), |l| (l.as_of, l.rows));
    if !old.1.is_empty() && !merge && !replace {
        return Err(there("stock", &month, old.1.iter().map(|r| format!("\"{}\" {}", r.name, qty(r.qty))).collect()));
    }
    let as_of = if merge { as_of.max(old.0) } else { as_of };
    let new = book::join_stock(&old.1, &given, merge);
    let keys: Vec<&String> = new.iter().map(|l| &l.key).collect();
    let gone = missing(old.1.iter().map(|l| (&l.key, &l.name)), &keys);
    let sum = book::Month { stock: Some(List { as_of, rows: new.clone() }), ..Default::default() }.stock_sum(&items).unwrap_or(0);
    let what = format!("{} {}", v.say.month(&month), v.say.t("metric.stock", &[]));
    let (title, rows) = replaced(&v.say, what, (old.1.len(), was), (new.len(), v.money.show(sum)), gone);
    let mark = stamp((old.0, old.1.iter().map(|r| (&r.name, r.qty, r.price, r.given)).collect::<Vec<_>>()));
    let work: Work = Box::new(move |c| {
        book::set_stock(c, &month, as_of, &new, false)?;
        for (name, safety, not_stock) in &set {
            book::set_item(c, name, *safety, *not_stock, false)?;
        }
        book::touch(c, &v.money)?;
        done(format!("Stock as of {}: {} products, {}.", day::write(as_of), new.len(), v.money.show(sum)), json!({ "month": month, "as_of": day::write(as_of), "products": new.len(), "sum": v.money.plain(sum) }))
    });
    Ok(Plan { title, rows, stamp: mark, work })
}

/// `None` when it is not given, `Some(None)` when it is taken away. Only `set_items` takes one away.
fn safety_of(r: &Value) -> Out<Option<Option<i64>>> {
    match r.get("safety_stock") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        _ => match quantity(r, "safety_stock")? {
            Some(n) if n >= 0 => Ok(Some(Some(n))),
            _ => Err(tell("`safety_stock` must be 0 or more.")),
        },
    }
}

fn edit_line<'a>(v: &'a View, c: &Connection, tool: &str, args: &Value) -> Out<Plan<'a>> {
    let month = month_of(v, args, "month")?.unwrap_or_else(|| v.month.clone());
    let m = book::month(c, &month)?;
    let name = s(args, "name");
    let new_name = |most: usize, old: &str| if args["new_name"].is_null() { Ok(old.to_string()) } else { name_of(args, "new_name", most) };
    let table = |k: &str| v.say.t(&format!("table.{k}"), &[]);
    let mut rows = vec![(v.say.t("card.month", &[]), v.say.month(&month))];
    let mut change = |label: String, a: String, b: String| {
        if a != b {
            rows.push((label, format!("{a} → {b}")));
        }
    };
    let nothing = || tell(format!("There is nothing on this list in {month}. Nothing was changed."));
    let taken = |yes: bool| if yes { Err(tell("There is another line with that name. Nothing was changed.")) } else { Ok(()) };
    let show = |n: Option<i64>| n.map_or("-".to_string(), |n| v.money.show(n));
    let (title, mark, work): (String, String, Work) = match tool {
        EDIT_AMOUNTS => {
            let g = book::group(&s(args, "group"));
            let all: Vec<(usize, Line)> = m.groups.iter().enumerate().filter(|(i, _)| g.is_none_or(|g| g == *i)).flat_map(|(i, l)| l.iter().map(move |l| (i, l.clone()))).collect();
            let same: Vec<usize> = all.iter().filter(|(_, l)| l.key == amount::key(&name)).map(|x| x.0).collect();
            if same.len() > 1 {
                return Err(tell(format!("\"{name}\" is in several groups: {}. Give `group`.", same.iter().map(|g| GROUPS[*g]).collect::<Vec<_>>().join(", "))));
            }
            let (g, old) = find(&all, &name, |x| &x.1.name)?.clone();
            let new = book::line(&new_name(NAME_MAX, &old.name)?, money(v, args, "amount")?.unwrap_or(old.amount));
            taken(m.groups[g].iter().any(|l| l.key == new.key && l.key != old.key))?;
            change(table("item"), old.name.clone(), new.name.clone());
            change(table("amount"), show(Some(old.amount)), show(Some(new.amount)));
            let lines: Vec<Line> = m.groups[g].iter().map(|l| if l.key == old.key { new.clone() } else { l.clone() }).collect();
            let mark = stamp((&old.name, old.amount));
            (old.name, mark, Box::new(move |c| book::set_lines(c, &month, g, &lines, false).map(|_| Value::Null)))
        }
        EDIT_OWED => {
            let list = m.owed.ok_or_else(nothing)?;
            let old = find(&list.rows, &name, |r| &r.name)?.clone();
            let mut new = old.clone();
            new.name = new_name(NAME_MAX, &old.name)?;
            new.key = amount::key(&new.name);
            new.balance = money(v, args, "balance")?.unwrap_or(old.balance);
            if args["oldest"].is_string() {
                new.oldest = day_of(args, "oldest")?;
            }
            if new.oldest.is_some_and(|d| d > list.as_of) {
                return Err(tell(format!("`oldest` is after {}.", day::write(list.as_of))));
            }
            taken(list.rows.iter().any(|l| l.key == new.key && l.id != old.id))?;
            let date = |d: Option<NaiveDate>| d.map_or("-".to_string(), day::write);
            change(table("customer"), old.name.clone(), new.name.clone());
            change(table("balance"), show(Some(old.balance)), show(Some(new.balance)));
            change(table("oldest"), date(old.oldest), date(new.oldest));
            let rows: Vec<Owed> = list.rows.iter().map(|l| if l.id == old.id { new.clone() } else { l.clone() }).collect();
            let mark = stamp((&old.name, old.balance, old.oldest));
            (old.name, mark, Box::new(move |c| book::set_owed(c, &month, list.as_of, &rows, false).map(|_| Value::Null)))
        }
        _ => {
            let list = m.stock.ok_or_else(nothing)?;
            let old = find(&list.rows, &name, |r| &r.name)?.clone();
            let given = money(v, args, "amount")?;
            let (n, price) = (quantity(args, "quantity")?.unwrap_or(old.qty), money(v, args, "price")?.or(old.price));
            // An amount written before does not hold for another quantity or price.
            let kept = old.given.filter(|_| (n, price) == (old.qty, old.price));
            let mut new = product(new_name(PRODUCT_MAX, &old.name)?, n, price, given.or(kept));
            new.id = old.id;
            taken(list.rows.iter().any(|l| l.key == new.key && l.id != old.id))?;
            let count = |q: i64| show_qty(q, &v.money.lang);
            change(table("product"), old.name.clone(), new.name.clone());
            change(table("qty"), count(old.qty), count(new.qty));
            change(table("price"), show(old.price), show(new.price));
            change(table("amount"), show(old.amount()), show(new.amount()));
            let rows: Vec<Stock> = list.rows.iter().map(|l| if l.id == old.id { new.clone() } else { l.clone() }).collect();
            let mark = stamp((&old.name, old.qty, old.price, old.given));
            (old.name, mark, Box::new(move |c| book::set_stock(c, &month, list.as_of, &rows, false).map(|_| Value::Null)))
        }
    };
    if rows.len() == 1 {
        return Err(tell("Nothing would change: it already is like that."));
    }
    let said = format!("\"{title}\" corrected.");
    let work: Work = Box::new(move |c| {
        work(c)?;
        book::touch(c, &v.money)?;
        done(said, json!({ "changed": 1 }))
    });
    Ok(Plan { title: v.say.t("card.edit", &[("name", title)]), rows, stamp: mark, work })
}

fn set_items<'a>(v: &'a View, c: &Connection, args: &Value) -> Out<Plan<'a>> {
    let mut known: Vec<String> = db::all(c, "SELECT name FROM stock GROUP BY key ORDER BY max(month) DESC", [], |r| r.get(0))?;
    known.extend(v.items.values().map(|i| i.name.clone()));
    let mut seen = std::collections::HashSet::new();
    known.retain(|n| seen.insert(amount::key(n)));
    let items = many(args, "items", 500)?.iter().map(|r| Ok((find(&known, &s(r, "name"), |n| n)?.clone(), safety_of(r)?, r["not_stock"].as_bool()))).collect::<Out<Vec<_>>>()?;
    quiet(Box::new(move |c| {
        for (name, safety, not_stock) in &items {
            book::set_item(c, name, *safety, *not_stock, false)?;
        }
        book::touch(c, &v.money)?;
        done(format!("{} products set.", items.len()), json!({ "products": items.iter().map(|i| &i.0).collect::<Vec<_>>() }))
    }))
}

/// Corrects the day of a list. The answer says which it was.
fn set_as_of<'a>(v: &'a View, c: &Connection, what: &'static str, args: &Value) -> Out<Plan<'a>> {
    let (month, as_of) = balance_day(v, args)?;
    let m = book::month(c, &month)?;
    let late = m.owed.iter().filter(|_| what == "receivables").flat_map(|l| &l.rows).find(|r| r.oldest.is_some_and(|d| d > as_of));
    if let Some(r) = late {
        return Err(tell(format!("`oldest` of \"{}\" is after {}. Nothing was changed.", r.name, day::write(as_of))));
    }
    let was = if what == "stock" { m.stock.map(|l| l.as_of) } else { m.owed.map(|l| l.as_of) };
    let was = was.ok_or_else(|| tell(format!("{month} has no {what}. Nothing was changed.")))?;
    quiet(Box::new(move |c| {
        book::set_as_of(c, what, &month, as_of, false)?;
        book::touch(c, &v.money)?;
        done(format!("The {what} of {month} are as of {} now, before as of {}.", day::write(as_of), day::write(was)), json!({ "month": month, "as_of": day::write(as_of), "before": day::write(was) }))
    }))
}

/// `what`: `amounts`, `receivables`, `stock`, or `all` for everything of the month.
fn delete<'a>(v: &'a View, c: &Connection, what: &str, args: &Value) -> Out<Plan<'a>> {
    let month = month_of(v, args, "month")?.ok_or_else(|| tell("`month` is needed."))?;
    let m = book::month(c, &month)?;
    let g = book::group(&s(args, "group"));
    let names: Vec<String> = args["names"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    let (amounts, owed, stock) = (what == "all" || what == "amounts", what == "all" || what == "receivables", what == "all" || what == "stock");
    // Group and name, or the list and name, of every line that goes.
    let mut going: Vec<(usize, String, String, i64)> = vec![];
    if amounts {
        going.extend(m.groups.iter().enumerate().filter(|(i, _)| g.is_none_or(|g| g == *i)).flat_map(|(i, l)| l.iter().map(move |l| (i, l.key.clone(), l.name.clone(), l.amount))));
    }
    if owed {
        going.extend(m.owed.iter().flat_map(|l| &l.rows).map(|r| (5, r.key.clone(), r.name.clone(), r.balance)));
    }
    if stock {
        going.extend(m.stock.iter().flat_map(|l| &l.rows).map(|r| (6, r.key.clone(), r.name.clone(), r.amount().unwrap_or(0))));
    }
    if !names.is_empty() {
        let mut some = vec![];
        for n in &names {
            let same: Vec<usize> = going.iter().filter(|x| x.1 == amount::key(n)).map(|x| x.0).collect();
            if same.len() > 1 {
                return Err(tell(format!("\"{n}\" is in several groups: {}. Give `group`.", same.iter().map(|g| GROUPS[*g]).collect::<Vec<_>>().join(", "))));
            }
            let x = find(&going, n, |x| &x.2)?.clone();
            if !some.contains(&x) {
                some.push(x);
            }
        }
        going = some;
    }
    let extra = names.is_empty() && g.is_none() && amounts && (m.people.is_some() || m.none.contains(&true));
    if going.is_empty() && !extra {
        return Err(tell("There is nothing like that in that month."));
    }
    let t = |k: &str| v.say.t(k, &[]);
    let what_name = |n: usize| if n < 5 { v.say.group(n) } else { t(if n == 5 { "metric.receivables" } else { "metric.stock" }) };
    let mut kinds: Vec<usize> = going.iter().map(|x| x.0).collect();
    kinds.dedup();
    let mut rows = vec![(t("card.month"), v.say.month(&month))];
    rows.extend(kinds.iter().map(|k| {
        let some: Vec<&(usize, String, String, i64)> = going.iter().filter(|x| x.0 == *k).collect();
        (what_name(*k), v.say.t("card.lines", &[("n", some.len().to_string()), ("amount", v.money.show(some.iter().map(|x| x.3).sum()))]))
    }));
    if extra {
        rows.extend(m.people.map(|n| (t("metric.people"), n.to_string())));
    }
    if !names.is_empty() {
        rows.push((t("card.which"), named(&v.say, &going.iter().map(|x| x.2.clone()).collect::<Vec<_>>())));
    }
    let title = if names.is_empty() { v.say.month(&month) } else { going[0].2.clone() };
    let mark = stamp((&going, m.people));
    let whole = names.is_empty() && g.is_none();
    let work: Work = Box::new(move |c| {
        if whole {
            let parts: Vec<String> = [("amounts", amounts), ("receivables", owed), ("stock", stock)].iter().filter(|p| p.1).map(|p| p.0.to_string()).collect();
            book::delete_month(c, &month, &parts)?;
        } else {
            let stays = |n: usize, key: &String| !going.iter().any(|x| x.0 == n && x.1 == *key);
            for k in &kinds {
                match (*k, &m.owed, &m.stock) {
                    (5, Some(l), _) => book::set_owed(c, &month, l.as_of, &l.rows.iter().filter(|r| stays(5, &r.key)).cloned().collect::<Vec<_>>(), false)?,
                    (6, _, Some(l)) => book::set_stock(c, &month, l.as_of, &l.rows.iter().filter(|r| stays(6, &r.key)).cloned().collect::<Vec<_>>(), false)?,
                    (g, ..) if g < 5 => book::set_lines(c, &month, g, &m.groups[g].iter().filter(|r| stays(g, &r.key)).cloned().collect::<Vec<_>>(), false)?,
                    _ => {}
                }
            }
        }
        book::touch(c, &v.money)?;
        done(format!("{} lines removed from {month}.", going.len()), json!({ "month": month, "removed": going.len() }))
    });
    Ok(Plan { title: v.say.t("card.delete", &[("what", title)]), rows, stamp: mark, work })
}

fn todos<'a>(v: &'a View, c: &Connection, args: &Value, add: bool) -> Out<Plan<'a>> {
    let list = many(args, "todos", TODOS_MOST)?.clone();
    for t in &list {
        month_of(v, t, "month")?;
        if add && s(t, "title").is_empty() || !add && t["title"].is_string() && s(t, "title").is_empty() {
            return Err(tell("Every to-do needs a `title`. Nothing was changed."));
        }
        if let Some(k) = ["id", "done"].iter().find(|k| add && !t[**k].is_null()) {
            return Err(tell(format!("A new to-do takes no `{k}`: use `update_todos` for one that is there. Nothing was added.")));
        }
        if add {
            continue;
        }
        let id = t["id"].as_i64().ok_or_else(|| tell("Every to-do to change needs its `id`. Nothing was changed."))?;
        if db::count(c, "SELECT count(*) FROM todos WHERE id = ?1", [id])? == 0 {
            return Err(tell(format!("There is no to-do {id}. Nothing was changed.")));
        }
        if ["title", "body", "month", "done"].iter().all(|k| t[*k].is_null()) {
            return Err(tell(format!("To-do {id} was given nothing to change. It may have `title`, `body`, `month` and `done`. Nothing was changed.")));
        }
    }
    quiet(Box::new(move |c| {
        let mut ids = vec![];
        for t in &list {
            if add {
                ids.push(edit::todo_add(v, c, t)?["id"].clone());
            } else {
                edit::todo_update(c, t)?;
                ids.push(t["id"].clone());
            }
        }
        done(format!("{} to-dos {}.", ids.len(), if add { "added" } else { "changed" }), json!({ "ids": ids }))
    }))
}

/// One thing to do of the look at a month becomes a to-do, as with the button beside it on the screen.
fn keep_look<'a>(v: &View, c: &Connection, args: &Value) -> Out<Plan<'a>> {
    let month = month_of(v, args, "month")?.ok_or_else(|| tell("`month` is needed."))?;
    let n = args["n"].as_u64().unwrap_or(0) as usize;
    let acts = look::acts(c, &month)?;
    let act = n.checked_sub(1).and_then(|n| acts.get(n)).ok_or_else(|| tell(format!("The look at {month} has {} things to do, so there is no {n}. Nothing was added.", acts.len())))?;
    let title = s(act, "title");
    if act["kept"] == true {
        return Err(tell(format!("\"{title}\" was kept already. Nothing was added.")));
    }
    quiet(Box::new(move |c| {
        look::keep_act(c, &month, n - 1)?;
        done(format!("\"{title}\" added to the to-dos."), json!({ "month": month, "title": title }))
    }))
}

fn delete_todos<'a>(v: &'a View, c: &Connection, args: &Value) -> Out<Plan<'a>> {
    let mut ids: Vec<i64> = many(args, "ids", 100)?.iter().filter_map(Value::as_i64).collect();
    ids.sort_unstable();
    ids.dedup();
    let title = |id: &i64| db::one(c, "SELECT title FROM todos WHERE id = ?1", [id], |r| r.get::<_, String>(0))?.ok_or_else(|| tell(format!("There is no to-do {id}. Nothing was removed.")));
    let titles = ids.iter().map(title).collect::<Out<Vec<String>>>()?;
    let rows = vec![(v.say.t("card.count", &[]), ids.len().to_string()), (v.say.t("card.which", &[]), named(&v.say, &titles))];
    let mark = stamp((&ids, &titles));
    let work: Work = Box::new(move |c| {
        edit::todo_delete(c, &ids)?;
        done(format!("{} to-dos removed.", ids.len()), json!({ "removed": ids }))
    });
    Ok(Plan { title: v.say.t("card.delete_todos", &[]), rows, stamp: mark, work })
}

fn change_settings<'a>(v: &'a View, c: &Connection, args: &Value) -> Out<Plan<'a>> {
    let mut rows = vec![];
    let cur = args["currency"].as_str().filter(|x| *x != v.money.cur).map(String::from);
    if let Some(x) = &cur {
        if book::has_amounts(c)? {
            return Err(tell(format!("The currency stays {} while there are amounts.", v.money.cur)));
        }
        rows.push((v.say.t("card.currency", &[]), format!("{} → {x}", v.money.cur)));
    }
    let mut old = None;
    if let Some(n) = args["old_days"].as_i64().filter(|n| *n != v.old_days) {
        old = Some(edit::days(n).ok_or_else(|| tell("`old_days` must be from 30 to 365."))?);
        let days = |n: i64| v.say.t("card.days", &[("n", n.to_string())]);
        rows.push((v.say.t("card.old_days", &[]), format!("{} → {}", days(v.old_days), days(n))));
    }
    if rows.is_empty() {
        return Err(tell("Nothing would change. Give `currency` or `old_days`."));
    }
    let work: Work = Box::new(move |c| {
        edit::settings(c, cur.as_deref(), old)?;
        done("Settings changed.", json!({ "currency": cur.unwrap_or_else(|| v.money.cur.clone()), "old_days": old.unwrap_or(v.old_days) }))
    });
    Ok(Plan { title: v.say.t("card.settings", &[]), rows, stamp: stamp((&v.money.cur, v.old_days)), work })
}

fn load_sample<'a>(v: &'a View) -> Out<Plan<'a>> {
    quiet(Box::new(move |c| {
        let left = if sample::load(c, &v.say, &v.money, v.today, false)? {
            "The reports of the sixth wait in the box on the screen, not put in yet."
        } else {
            "The box on the screen holds something of the user's own, so the reports of the sixth were left out."
        };
        done(format!("Sample put in: five months of a made-up company. {left}"), json!({ "months": book::known(c)? }))
    }))
}

fn clear_sample<'a>(v: &'a View, c: &Connection) -> Out<Plan<'a>> {
    let (on, own) = sample::count(c)?;
    if !on {
        return Err(tell("There is no sample to remove."));
    }
    let months = sample::months(c)?;
    let mut rows = vec![(v.say.t("card.month", &[]), named(&v.say, &months.iter().map(|m| v.say.month(m)).collect::<Vec<_>>()))];
    if own > 0 {
        rows.push((v.say.t("card.own", &[]), own.to_string()));
    }
    let work: Work = Box::new(move |c| {
        sample::clear(c, &v.money)?;
        done("Sample removed.", json!({ "removed": true }))
    });
    Ok(Plan { title: v.say.t("card.clear_sample", &[]), rows, stamp: stamp((&months, own)), work })
}

const COUNTED: [(&str, &str); 4] = [
    ("sales", "Without tax, returns taken off."),
    ("receivables", "With tax, still owed at the end of the day in `until`."),
    ("labor", "Gross pay before deductions, without costs the payroll does not have, such as the employer's share of social insurance."),
    ("stock", "Quantity by purchase price at the end of the day in `until`. Products marked in `left_out` are not in the amount. The inventory has no currency: the prices are read as the one here."),
];

fn from_plugins(app: &App, month: Option<&str>) -> Rpc {
    let c = app.db()?;
    let month = app.view(&c, month)?.month;
    others::refresh(app, &month)?;
    let v = app.view(&c, Some(&month))?;
    let found = others::of(&v, &c)?.json();
    let counted = |list: &Value| COUNTED.iter().find(|x| *list == x.0).map(|x| x.1);
    let plain = |x: &Value| x.as_i64().map_or(Value::Null, |n| v.money.plain(n));
    let lines = |rows: &Value| rows.as_array().into_iter().flatten().map(|r| json!({ "name": r["name"], "amount": plain(&r["amount"]) })).collect::<Vec<_>>();
    let goods = |rows: &Value| {
        let one = |r: &Value| json!({ "name": r["name"], "quantity": r["qty"].as_i64().map(|q| q as f64 / 1000.0), "amount": plain(&r["amount"]), "left_out": r["out"] });
        rows.as_array().into_iter().flatten().map(one).collect::<Vec<_>>()
    };
    let one = |o: &Value| {
        let stock = o["list"] == "stock";
        let yours = (o["asks"] == true).then(|| json!({ "sum": plain(&o["now"]), "lines": lines(&o["own"]), "said_none": o["none"] }));
        json!({ "value": o["list"], "plugin": o["plugin"], "amount": plain(&o["sum"]), "counted": counted(&o["list"]), "until": o["until"], "customers": (o["list"] == "receivables").then(|| lines(&o["rows"])),
            "products": stock.then(|| goods(&o["rows"])), "products_not_read": stock.then(|| &o["left"]),
            "yours": yours, "user_chose_own_value": o["declined"], "no_answer_now_read_on": o["read_on"] })
    };
    let values: Vec<Value> = found["offers"].as_array().into_iter().flatten().map(one).collect();
    done(format!("{} values to put in for {month}.", values.len()), json!({ "month": month, "currency": v.money.cur, "values": values, "not_given": found["notes"] }))
}

fn take_from_plugins<'a>(v: &View, app: &'a App, c: &Connection, args: &Value) -> Out<Plan<'a>> {
    let month = month_of(v, args, "month")?.ok_or_else(|| tell("`month` is needed."))?;
    let lang = v.say.lang.clone();
    let v = app.view_in(c, Some(&month), &lang)?;
    let found = others::of(&v, c)?;
    let (mut rows, mut values) = (vec![], vec![]);
    for x in many(args, "values", others::SOURCES.len())? {
        let list = s(x, "value");
        let offer = found.offers.iter().find(|o| o.source.list == list).ok_or_else(|| tell(format!("There is no `{list}` to put in for {month}. Call {FROM} first.")))?;
        if offer.asks() && !x["stays"].is_array() {
            let own: Vec<String> = offer.own.iter().map(|o| format!("\"{}\" {}", o.name, o.amount.map_or(Value::Null, |n| v.money.plain(n)))).collect();
            let own = if own.is_empty() { "the user said the month has none".into() } else { told(&own) };
            return Err(tell(format!("{month} has `{list}` of the user's own: {own}. Nothing was put in. Ask the user which to use, then name the lines that stay in `stays`.")));
        }
        let names: Vec<&str> = x["stays"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let stay = names.iter().map(|n| find(&offer.own, n, |o| &o.name).map(|o| o.key.clone())).collect::<Out<Vec<String>>>()?;
        let what = book::group(&list).map_or_else(|| v.say.t(&format!("metric.{list}"), &[]), |g| v.say.group(g));
        let after = v.money.show(offer.after(&stay));
        rows.push((format!("{what} ({})", v.say.t(&format!("from.plugin.{}", offer.source.plugin), &[])), offer.now.map_or(after.clone(), |n| format!("{} → {after}", v.money.show(n)))));
        let gone: Vec<String> = offer.own.iter().filter(|o| o.same_name || !stay.contains(&o.key)).map(|o| o.name.clone()).collect();
        if !gone.is_empty() {
            rows.push((v.say.t("card.gone", &[]), named(&v.say, &gone)));
        }
        values.push(json!({ "list": list, "stamp": offer.stamp(), "stay": stay }));
    }
    let title = v.say.t("card.take", &[("month", v.say.month(&month))]);
    let mark = stamp(json!(values).to_string());
    let work: Work = Box::new(move |c| {
        others::take(&v, c, &json!({ "values": values }))?;
        done(format!("{} values put into {month}.", values.len()), json!({ "month": month, "values": values.iter().map(|x| &x["list"]).collect::<Vec<_>>() }))
    });
    Ok(Plan { title, rows, stamp: mark, work })
}

/// The person keeps their own number of a value, so the screen does not put the other one first any more.
fn keep_own<'a>(v: &View, app: &App, c: &Connection, args: &Value) -> Out<Plan<'a>> {
    let month = month_of(v, args, "month")?.ok_or_else(|| tell("`month` is needed."))?;
    let (list, on) = (s(args, "value"), args["on"] == true);
    let found = others::of(&app.view(c, Some(&month))?, c)?;
    let offer = found.offers.iter().find(|o| o.source.list == list).ok_or_else(|| tell(format!("There is no `{list}` to put in for {month}. Call {FROM} first.")))?;
    if !offer.asks() {
        return Err(tell(format!("{month} has no `{list}` of the user's own to keep. Nothing was changed.")));
    }
    quiet(Box::new(move |c| {
        others::decline(c, &month, &list, on)?;
        db::bump(c)?;
        done(format!("{month} `{list}`: {}", if on { "the user keeps their own number." } else { "the other value is offered again." }), json!({ "month": month, "value": list, "user_chose_own_value": on }))
    }))
}

/// What an action would do now. The card is in the language of `v`, the one the person reads.
fn plan<'a>(app: &'a App, v: &'a View, c: &Connection, tool: &str, args: &Value, outside: bool) -> Out<(&'static Act, Plan<'a>)> {
    let kind = EDITS.iter().find(|e| e.name == tool).ok_or_else(|| tell(format!("unknown tool: {tool}")))?;
    let act = kind.act(args, outside)?;
    let plan = match (tool, act.name) {
        (EDIT_AMOUNTS, "put_amounts" | "replace_amounts") => put_amounts(v, c, args, act.asks)?,
        (EDIT_AMOUNTS, "delete") => delete(v, c, "amounts", args)?,
        (EDIT_AMOUNTS, "delete_month") => delete(v, c, "all", args)?,
        (EDIT_OWED, "put_receivables" | "replace_receivables") => put_owed(v, c, args, act.asks)?,
        (EDIT_OWED, "set_as_of") => set_as_of(v, c, "receivables", args)?,
        (EDIT_OWED, "delete") => delete(v, c, "receivables", args)?,
        (EDIT_STOCK, "put_stock" | "replace_stock") => put_stock(v, c, args, act.asks)?,
        (EDIT_STOCK, "set_as_of") => set_as_of(v, c, "stock", args)?,
        (EDIT_STOCK, "set_items") => set_items(v, c, args)?,
        (EDIT_STOCK, "delete") => delete(v, c, "stock", args)?,
        (EDIT_AMOUNTS | EDIT_OWED | EDIT_STOCK, "edit_line") => edit_line(v, c, tool, args)?,
        (EDIT_TODOS, "add_todos" | "update_todos") => todos(v, c, args, act.name == "add_todos")?,
        (EDIT_TODOS, "keep_look") => keep_look(v, c, args)?,
        (EDIT_TODOS, "delete_todos") => delete_todos(v, c, args)?,
        (EDIT_FROM, "take_from_plugins") => take_from_plugins(v, app, c, args)?,
        (EDIT_FROM, "keep_own") => keep_own(v, app, c, args)?,
        (SETTINGS, "change_settings") => change_settings(v, c, args)?,
        (SAMPLE, "load_sample") => load_sample(v)?,
        (SAMPLE, "clear_sample") => clear_sample(v, c)?,
        (_, name) => return Err(tell(format!("`{name}` of {tool} cannot be done"))),
    };
    Ok((act, plan))
}

/// Minor units, tenths and thousandths as the numbers an assistant expects.
struct Plain<'a>(&'a View);

impl Plain<'_> {
    fn money(&self, x: &Value) -> Value {
        x.as_i64().map_or(Value::Null, |n| self.0.money.plain(n))
    }

    fn tenths(&self, x: &Value) -> Value {
        x.as_i64().map_or(Value::Null, |n| json!(n as f64 / 10.0))
    }

    fn qty(&self, x: &Value) -> Value {
        x.as_i64().map_or(Value::Null, qty)
    }

    fn change(&self, x: &Value) -> Value {
        json!({ "last_month": self.money(&x["last"]), "change": self.money(&x["diff"]), "change_percent": self.tenths(&x["rate"]) })
    }
}

fn overview(app: &App, v: &View, c: &Connection) -> Rpc {
    let st = v.state(c, 3)?;
    let p = Plain(v);
    let mut metrics = json!({});
    for card in st["cards"].as_array().into_iter().flatten() {
        let mut x = p.change(card);
        x["amount"] = p.money(&card["amount"]);
        x["as_of"] = card["as_of"].clone();
        metrics[card["id"].as_str().unwrap_or_default()] = x;
    }
    let pr = &st["profit"];
    let mut profit = p.change(pr);
    profit["operating_profit"] = p.money(&pr["value"]);
    for k in ["sales", "cogs", "labor", "other"] {
        profit[k] = p.money(&pr[k]);
    }
    profit["gross_profit"] = p.money(&pr["gross"]);
    for (to, from) in [("operating_margin_percent", "margin"), ("gross_margin_percent", "gross_margin"), ("labor_to_sales_percent", "labor_rate")] {
        profit[to] = p.tenths(&pr[from]);
    }
    let look = look::kept(c, v)?;
    let look = if look.is_null() { look } else {
        let acts: Vec<Value> = look["acts"].as_array().into_iter().flatten().map(|a| json!({ "title": a["title"], "why": a["why"], "do": a["do"], "kept": a["kept"] })).collect();
        json!({ "summary": look["summary"], "acts": acts, "numbers_changed_since": look["old"] })
    };
    let from: Map<String, Value> = others::origins(v, c)?.as_object().into_iter().flatten().map(|(list, x)| (list.clone(), x["plugin"].clone())).collect();
    let result = json!({ "month": v.month, "in_progress": v.in_progress(), "months_with_data": v.known, "currency": v.money.cur, "metrics": metrics, "profit": profit, "missing": pr["missing"], "people": v.now().people,
        "signals": st["signals"].as_array().into_iter().flatten().map(|s| json!({ "kind": s["kind"], "text": s["text"], "more": s["more"] })).collect::<Vec<_>>(),
        "from_plugins": from, "last_look": look, "settings": { "currency": v.money.cur, "old_days": v.old_days }, "sample": sample::count(c)?.0 });
    done(if v.known.is_empty() { "There is no data yet.".into() } else { app.summary(c, v)? }, result)
}

fn amounts(v: &View, args: &Value) -> Rpc {
    let from = month_of(v, args, "from")?.unwrap_or_else(|| day::shift(&v.month, -5));
    let span = (1..=12).find(|n| day::shift(&v.month, 1 - n) == from).ok_or_else(|| tell("`from` must be at most 11 months before `to`."))?;
    let only = s(args, "group");
    let pl = v.pl(span);
    let p = Plain(v);
    let row = |r: &Value| json!({ "by_month": r["cells"].as_array().into_iter().flatten().map(|x| p.money(x)).collect::<Vec<_>>(), "sum": p.money(&r["sum"]), "months_missing": r["missing"] });
    let mut out = json!({ "months": pl["months"], "currency": v.money.cur });
    for id in GROUPS.iter().filter(|g| only.is_empty() || only == **g) {
        let g = &pl["groups"][id];
        out[id] = row(g);
        out[id]["items"] = json!(g["rows"].as_array().into_iter().flatten().map(|r| {
            let mut x = row(r);
            x["name"] = r["name"].clone();
            if r["margin"].is_array() {
                x["margin_percent"] = json!(r["margin"].as_array().into_iter().flatten().map(|m| p.tenths(m)).collect::<Vec<_>>());
            }
            x
        }).collect::<Vec<_>>());
    }
    if only.is_empty() {
        out["gross_profit"] = row(&pl["gross"]);
        out["operating_profit"] = row(&pl["profit"]);
        out["people"] = pl["people"]["cells"].clone();
    }
    done(format!("Monthly amounts from {from} to {}.", v.month), out)
}

fn matching(name: &Value, part: &str) -> bool {
    part.is_empty() || amount::key(name.as_str().unwrap_or_default()).contains(&amount::key(part))
}

/// How many fit, and of how many when that is not all.
fn counted(n: usize, all: &Value) -> String {
    match all.as_array().map_or(0, Vec::len) {
        most if most > n => format!("{n} of {most}"),
        _ => n.to_string(),
    }
}

fn customers(v: &View, c: &Connection, args: &Value) -> Rpc {
    let x = v.owed(c)?;
    let p = Plain(v);
    let part = s(args, "customer");
    let rows: Vec<Value> = x["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| matching(&r["name"], &part))
        .map(|r| json!({ "name": r["name"], "balance": p.money(&r["balance"]), "share_percent": p.tenths(&r["share"]), "change": p.money(&r["diff"]), "oldest": r["oldest"], "days": r["days"], "marks": r["marks"],
            "last_six_months": r["bars"].as_array().into_iter().flatten().map(|b| json!({ "month": b["month"], "balance": p.money(&b["amount"]) })).collect::<Vec<_>>() }))
        .collect();
    let mut out = p.change(&x);
    let more = json!({ "month": v.month, "currency": v.money.cur, "as_of": x["as_of"], "sum": p.money(&x["sum"]), "old_sum": p.money(&x["old_sum"]), "old_after_days": v.old_days, "paid_ahead": p.money(&x["advance"]), "customers": rows, "latest": x["latest"] });
    out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let said = if x["as_of"].is_null() { format!("{} has no receivables.", v.month) } else { format!("{} customers as of {}.", counted(rows.len(), &x["rows"]), s(&x, "as_of")) };
    done(said, out)
}

fn products(v: &View, c: &Connection, args: &Value) -> Rpc {
    let x = v.stock(c)?;
    let p = Plain(v);
    let (part, only) = (s(args, "product"), s(args, "only"));
    let has = |r: &Value, list: &[&str]| r["marks"].as_array().into_iter().flatten().any(|m| list.contains(&m.as_str().unwrap_or_default()));
    let fits = |r: &Value| match only.as_str() {
        "" => true,
        "low" => has(r, &["low"]),
        _ => has(r, &["negative", "no_price", "mismatch"]),
    };
    let rows: Vec<Value> = x["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| matching(&r["name"], &part) && fits(r))
        .map(|r| json!({ "name": r["name"], "quantity": p.qty(&r["qty"]), "price": p.money(&r["price"]), "amount": p.money(&r["amount"]), "safety_stock": p.qty(&r["safety"]), "short_by": p.qty(&r["short"]), "change": p.qty(&r["diff"]),
            "marks": r["marks"], "not_stock": r["not_stock"], "last_six_months": r["bars"].as_array().into_iter().flatten().map(|b| json!({ "month": b["month"], "quantity": p.qty(&b["qty"]) })).collect::<Vec<_>>() }))
        .collect();
    let mut out = p.change(&x);
    let more = json!({ "month": v.month, "currency": v.money.cur, "as_of": x["as_of"], "sum": p.money(&x["sum"]), "low": x["low_n"], "left_out_of_sum": x["out"], "products": rows, "latest": x["latest"] });
    out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let said = if x["as_of"].is_null() { format!("{} has no stock.", v.month) } else { format!("{} products as of {}.", counted(rows.len(), &x["rows"]), s(&x, "as_of")) };
    done(said, out)
}

fn look_at(app: &App, v: &View, c: &Connection) -> Rpc {
    let had = book::to_look_at(c, &v.month)?;
    match app.look(&v.month)? {
        None if had && !book::to_look_at(c, &v.month)? => Err(tell(format!("The data of {} was deleted meanwhile, so there is nothing to look at.", v.month))),
        None => done("Nothing stands out against the month before, so the model was not asked.", json!({ "month": v.month, "signals": 0 })),
        Some(_) => {
            let x = look::kept(c, v)?;
            let acts: Vec<Value> = x["acts"].as_array().into_iter().flatten().map(|a| json!({ "title": a["title"], "why": a["why"], "do": a["do"], "from": a["signals"].as_array().into_iter().flatten().map(|s| &s["text"]).collect::<Vec<_>>() })).collect();
            done(s(&x, "summary"), json!({ "month": v.month, "acts": acts }))
        }
    }
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let edits = EDITS.iter().any(|e| e.name == name);
    if !edits {
        contract::may_read(name, args, outside)?;
    }
    let mut c = app.db()?;
    let month = |key: &str| month_of(&app.view(&c, None)?, args, key);
    match name {
        OVERVIEW => return overview(app, &app.view(&c, month("month")?.as_deref())?, &c),
        PROFIT => return amounts(&app.view(&c, month("to")?.as_deref())?, args),
        OWED => return customers(&app.view(&c, month("month")?.as_deref())?, &c, args),
        STOCK => return products(&app.view(&c, month("month")?.as_deref())?, &c, args),
        TODOS => {
            let list = edit::todos(&c)?;
            let (all, open) = edit::todos_count(&c)?;
            let more = if all > list.len() as i64 { format!(" Only the first {} are listed.", list.len()) } else { String::new() };
            return done(format!("{all} to-dos, {open} open.{more}"), json!({ "todos": list, "all": all, "open": open }));
        }
        FROM => return from_plugins(app, month("month")?.as_deref()),
        LOOK => return look_at(app, &app.view(&c, month("month")?.as_deref())?, &c),
        _ => {}
    }
    let tx = c.transaction()?;
    let v = app.view(&tx, None)?;
    let (act, plan) = plan(app, &v, &tx, name, args, outside)?;
    if act.asks && given != Some(&json!(plan.stamp)) {
        return Err(tell(if given.is_some() {
            "What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    let out = (plan.work)(&tx)?;
    tx.commit()?;
    Ok(out)
}

/// An error the screen would show is a locale key.
fn worded(app: &App, e: Fault) -> Fault {
    let key = e.1.starts_with("error.") || e.1.starts_with("bad.");
    if key { tell(app.env().texts.t("en", &e.1, &[])) } else { e }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, &contract::meant_for(name, args), stamp, outside).map_err(|e| worded(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let c = app.db()?;
    let v = app.view_in(&c, None, lang)?;
    let (_, plan) = plan(app, &v, &c, name, &contract::meant_for(name, args), false).map_err(|e| worded(app, e))?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
