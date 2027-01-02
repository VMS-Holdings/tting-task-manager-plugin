use crate::check::{Wrong, ids, int, over};
use crate::customers::{self, Customer};
use crate::cx::Cx;
use crate::money::{PRICE, QTY, TOP, WHOLE, div};
use crate::rpc::{Out, Rpc, opt, s, user};
use crate::{day, db, items, owed, prefs};
use rusqlite::{Row, params};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::collections::hash_map::Entry;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Sums {
    pub supply: i64,
    pub tax: i64,
    pub total: i64,
}

impl Sums {
    pub fn add(&mut self, o: &Sums) {
        (self.supply, self.tax, self.total) = (self.supply + o.supply, self.tax + o.tax, self.total + o.total);
    }
}

/// What one line comes to. Rounding is away from zero, so a return takes back exactly what was sold.
pub fn sum(qty: i64, price: i64, mode: &str, rate: i64, no_tax: bool) -> Sums {
    let raw = div(qty as i128 * price as i128, QTY as i128 * PRICE as i128);
    match mode {
        "excluded" if !no_tax => {
            let tax = div(raw as i128 * rate as i128, WHOLE as i128);
            Sums { supply: raw, tax, total: raw + tax }
        }
        "included" if !no_tax => {
            let supply = div(raw as i128 * WHOLE as i128, (WHOLE + rate) as i128);
            Sums { supply, tax: raw - supply, total: raw }
        }
        _ => Sums { supply: raw, tax: 0, total: raw },
    }
}

#[derive(Clone)]
pub struct Sale {
    pub id: i64,
    pub date: String,
    pub seq: i64,
    pub customer_id: i64,
    pub customer: String,
    pub tax_mode: String,
    pub tax_rate: i64,
    pub due: String,
    pub memo: String,
    pub origin_id: Option<i64>,
    pub is_return: bool,
    pub sums: Sums,
    pub sample: bool,
}

impl Sale {
    pub fn number(&self) -> String {
        format!("{}-{}", self.date, self.seq)
    }
}

const SALE: &str = "SELECT s.id, s.date, s.seq, s.customer_id, c.name, s.tax_mode, s.tax_rate, s.due, s.memo, s.origin_id, s.is_return, s.supply, s.tax, s.total, s.sample
                    FROM sales s JOIN customers c ON c.id = s.customer_id";

fn row(r: &Row) -> rusqlite::Result<Sale> {
    Ok(Sale {
        id: r.get(0)?,
        date: r.get(1)?,
        seq: r.get(2)?,
        customer_id: r.get(3)?,
        customer: r.get(4)?,
        tax_mode: r.get(5)?,
        tax_rate: r.get(6)?,
        due: r.get(7)?,
        memo: r.get(8)?,
        origin_id: r.get(9)?,
        is_return: r.get(10)?,
        sums: Sums { supply: r.get(11)?, tax: r.get(12)?, total: r.get(13)? },
        sample: r.get(14)?,
    })
}

pub fn load(cx: &Cx, id: i64) -> Out<Sale> {
    db::one(cx.c, &format!("{SALE} WHERE s.id = ?1"), [id], row)?.ok_or_else(|| user("error.gone"))
}

#[derive(Clone)]
pub struct Line {
    pub item_id: Option<i64>,
    pub name: String,
    pub spec: String,
    pub unit: String,
    pub qty: i64,
    pub price: i64,
    pub no_tax: bool,
    pub note: String,
    pub sums: Sums,
}

impl Line {
    fn json(&self) -> Value {
        json!({ "item_id": self.item_id, "name": self.name, "spec": self.spec, "unit": self.unit, "qty": self.qty, "price": self.price, "no_tax": self.no_tax,
            "note": self.note, "supply": self.sums.supply, "tax": self.sums.tax, "total": self.sums.total })
    }

    fn is_discount(&self) -> bool {
        self.item_id.is_none() && self.price < 0
    }
}

pub fn lines(cx: &Cx, sale_id: i64) -> Out<Vec<Line>> {
    let sql = "SELECT item_id, name, spec, unit, qty, price, no_tax, note, supply, tax, total FROM sale_lines WHERE sale_id = ?1 ORDER BY pos";
    Ok(db::all(cx.c, sql, [sale_id], |r| {
        Ok(Line {
            item_id: r.get(0)?,
            name: r.get(1)?,
            spec: r.get(2)?,
            unit: r.get(3)?,
            qty: r.get(4)?,
            price: r.get(5)?,
            no_tax: r.get(6)?,
            note: r.get(7)?,
            sums: Sums { supply: r.get(8)?, tax: r.get(9)?, total: r.get(10)? },
        })
    })?)
}

/// The first line's name and how many lines follow it.
pub fn title(cx: &Cx, sale_id: i64) -> Out<(String, i64)> {
    let sql = "SELECT name, (SELECT count(*) - 1 FROM sale_lines WHERE sale_id = ?1) FROM sale_lines WHERE sale_id = ?1 ORDER BY pos LIMIT 1";
    Ok(db::one(cx.c, sql, [sale_id], |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or_default())
}

/// `SaleRow`, with what the customer's book says is left of it.
fn row_json(cx: &Cx, sale: &Sale, due: Option<&owed::Due>) -> Rpc {
    let (title, more) = title(cx, sale.id)?;
    let (total, left) = (sale.sums.total, due.map_or(0, |d| d.left));
    let state = match total {
        t if t < 0 || sale.is_return => "return",
        _ if left == 0 => "paid",
        t if left == t => "open",
        _ => "part",
    };
    Ok(json!({ "id": sale.id, "number": sale.number(), "date": sale.date, "customer_id": sale.customer_id, "customer": sale.customer, "title": title, "more": more,
        "supply": sale.sums.supply, "tax": sale.sums.tax, "total": total, "due": sale.due, "is_return": sale.is_return, "sample": sale.sample,
        "paid": { "state": state, "got": if total > 0 { total - left } else { 0 }, "left": left }, "overdue_days": due.map_or(0, |d| d.days) }))
}

/// The ids of the sales a filter leaves, newest first.
pub fn wanted(cx: &Cx, args: &Value) -> Out<Vec<i64>> {
    let (customer, item) = (int(&args["customer_id"]), int(&args["item_id"]));
    let status = s(args, "status");
    let text = s(args, "text");
    let (mut people, mut names) = (None, None);
    if !text.is_empty() {
        // SQLite folds only ASCII letters, so names are matched here.
        let (plain, key) = (text.to_lowercase(), customers::key(&text));
        let hit = |name: &String| name.to_lowercase().contains(&plain) || customers::key(name).contains(&key);
        let who = db::all(cx.c, "SELECT id, name FROM customers", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        people = Some(json!(who.iter().filter(|(_, n)| hit(n)).map(|(id, _)| *id).collect::<Vec<_>>()).to_string());
        let what = db::all(cx.c, "SELECT DISTINCT name FROM sale_lines", [], |r| r.get::<_, String>(0))?;
        names = Some(json!(what.into_iter().filter(hit).collect::<Vec<_>>()).to_string());
    }
    let sql = "SELECT s.id FROM sales s
        WHERE (?1 IS NULL OR s.customer_id = ?1) AND (?2 IS NULL OR s.date >= ?2) AND (?3 IS NULL OR s.date <= ?3)
          AND (?4 IS NULL OR EXISTS (SELECT 1 FROM sale_lines l WHERE l.sale_id = s.id AND l.item_id = ?4))
          AND (?5 IS NULL OR EXISTS (SELECT 1 FROM sale_lines l WHERE l.sale_id = s.id AND l.item_id IS NULL AND l.name = ?5))
          AND (?6 = 0 OR s.is_return = 1 OR s.total < 0)
          AND (?7 IS NULL OR s.date || '-' || s.seq = ?7 OR s.customer_id IN (SELECT value FROM json_each(?8))
               OR EXISTS (SELECT 1 FROM sale_lines l WHERE l.sale_id = s.id AND l.name IN (SELECT value FROM json_each(?9))))
        ORDER BY s.date DESC, s.seq DESC";
    let text = Some(text).filter(|t| !t.is_empty());
    let given = params![customer, opt(args, "from"), opt(args, "to"), item, opt(args, "item_name"), status == "return", text, people, names];
    let mut out: Vec<i64> = db::all(cx.c, sql, given, |r| r.get(0))?;
    if ["unpaid", "overdue"].contains(&status.as_str()) {
        let books = owed::books(cx, customer, None)?;
        let late = status == "overdue";
        let left: std::collections::HashSet<i64> = books.values().flat_map(|b| b.open()).filter(|d| !late || d.days > 0).filter_map(|d| d.sale_id).collect();
        out.retain(|id| left.contains(id));
    }
    Ok(out)
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let found = wanted(cx, args)?;
    let sums = "SELECT coalesce(sum(supply), 0), coalesce(sum(tax), 0), coalesce(sum(total), 0) FROM sales WHERE id IN (SELECT value FROM json_each(?1))";
    let sums = db::one(cx.c, sums, [json!(found).to_string()], |r| Ok(Sums { supply: r.get(0)?, tax: r.get(1)?, total: r.get(2)? }))?.unwrap_or_default();
    let (limit, offset) = (int(&args["limit"]).unwrap_or(50).clamp(1, 1000), int(&args["offset"]).unwrap_or(0).max(0));
    let mut books: HashMap<i64, owed::Book> = HashMap::new();
    let mut rows = vec![];
    for id in found.iter().skip(offset as usize).take(limit as usize) {
        let sale = load(cx, *id)?;
        let book = match books.entry(sale.customer_id) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(owed::book(cx, sale.customer_id, None)?),
        };
        rows.push(row_json(cx, &sale, book.dues.iter().find(|d| d.sale_id == Some(*id)))?);
    }
    Ok(json!({ "rows": rows, "count": found.len(), "supply": sums.supply, "tax": sums.tax, "total": sums.total }))
}

/// The balance in the ledger right before this sale.
pub fn before(cx: &Cx, sale: &Sale) -> Out<i64> {
    let sql = "SELECT coalesce((SELECT opening FROM customers WHERE id = ?1), 0)
        + (SELECT coalesce(sum(total), 0) FROM sales WHERE customer_id = ?1 AND (date, seq) < (?2, ?3))
        - (SELECT coalesce(sum(amount), 0) FROM payments WHERE customer_id = ?1 AND date < ?2)";
    Ok(db::count(cx.c, sql, params![sale.customer_id, sale.date, sale.seq])?)
}

pub fn get(cx: &Cx, args: &Value) -> Rpc {
    let sale = load(cx, int(&args["id"]).unwrap_or(0))?;
    let book = owed::book(cx, sale.customer_id, None)?;
    let mut shown = row_json(cx, &sale, book.dues.iter().find(|d| d.sale_id == Some(sale.id)))?;
    let origin = match sale.origin_id {
        Some(id) => json!({ "id": id, "number": load(cx, id)?.number() }),
        None => Value::Null,
    };
    let lines: Vec<Value> = lines(cx, sale.id)?.iter().map(Line::json).collect();
    shown = over(shown, &json!({ "tax_mode": sale.tax_mode, "tax_rate": sale.tax_rate, "memo": sale.memo, "lines": lines, "origin": origin }));
    let (mut filled_by, mut other) = (vec![], 0);
    for fill in book.fills.iter().filter(|f| f.sale_id == Some(sale.id)) {
        let Some(id) = fill.payment_id else {
            other += fill.amount;
            continue;
        };
        let (date, method): (String, String) = cx.c.query_row("SELECT date, method FROM payments WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        filled_by.push(json!({ "payment_id": id, "date": date, "amount": fill.amount, "method": method }));
    }
    let returns = db::all(cx.c, "SELECT id, date, seq, total FROM sales WHERE origin_id = ?1 ORDER BY date, seq", [sale.id], |r| {
        let date: String = r.get(1)?;
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": format!("{date}-{}", r.get::<_, i64>(2)?), "date": date, "total": r.get::<_, i64>(3)? }))
    })?;
    let before = before(cx, &sale)?;
    let linked = db::count(cx.c, "SELECT count(*) FROM payments WHERE sale_id = ?1", [sale.id])?;
    Ok(json!({ "sale": shown, "before": before, "after": before + sale.sums.total, "filled_by": filled_by, "filled_other": other, "returns": returns, "linked_payments": linked }))
}

/// The customer's last sale that is no return.
fn last(cx: &Cx, customer_id: i64) -> Out<Option<i64>> {
    let sql = "SELECT id FROM sales WHERE customer_id = ?1 AND is_return = 0 ORDER BY date DESC, seq DESC LIMIT 1";
    Ok(db::one(cx.c, sql, [customer_id], |r| r.get(0))?)
}

pub fn form(cx: &Cx, args: &Value) -> Rpc {
    let kind = s(args, "as");
    let id = match kind.as_str() {
        "last" => last(cx, int(&args["customer_id"]).unwrap_or(0))?,
        _ => Some(int(&args["id"]).unwrap_or(0)),
    };
    let Some(id) = id else { return Ok(Value::Null) };
    let sale = load(cx, id)?;
    let (edit, back) = (kind == "edit", kind == "return");
    let mut out = vec![];
    for line in lines(cx, id)?.iter().filter(|l| kind != "last" || !l.is_discount()) {
        let mut v = line.json();
        for sum in ["supply", "tax", "total"] {
            v.as_object_mut().map(|o| o.remove(sum));
        }
        v["by"] = json!("hand");
        if back && line.price < 0 {
            // A discount taken back is money added: quantity and price may not both be below zero.
            v["price"] = json!(-line.price);
        } else if back {
            v["qty"] = json!(-line.qty);
        } else if line.is_discount() {
            v["discount"] = json!(true);
        }
        out.push(v);
    }
    let memo = if ["edit", "copy"].contains(&kind.as_str()) { sale.memo.as_str() } else { "" };
    let origin = if back { Some(id) } else { sale.origin_id.filter(|_| edit) };
    Ok(json!({ "id": edit.then_some(id), "customer_id": sale.customer_id, "date": if edit { sale.date.clone() } else { day::write(cx.today) }, "tax_mode": sale.tax_mode,
        "due": edit.then_some(sale.due), "memo": memo, "origin_id": origin, "lines": out }))
}

/// A line as typed.
struct Typed {
    new_item: bool,
    price: Option<i64>,
    from: Value,
    line: Line,
}

/// A form with its prices filled in and its sums made. What is wrong with it is noted, not refused.
struct Form {
    old: Option<Sale>,
    customer: Option<Customer>,
    new_customer: String,
    date: String,
    due: String,
    tax_mode: String,
    tax_rate: i64,
    memo: String,
    origin: Option<Sale>,
    lines: Vec<Typed>,
    sums: Sums,
    balance: i64,
    after: i64,
    over: i64,
    wrong: Wrong,
}

/// Whether a line comes to more than the ledger takes.
pub fn too_big(qty: i64, price: i64) -> bool {
    qty.unsigned_abs() > TOP as u64 || price.unsigned_abs() > (TOP * PRICE) as u64 || (qty as i128 * price as i128).abs() > TOP as i128 * QTY as i128 * PRICE as i128
}

/// The price this customer paid last for the item under the same tax mode, else the item's own less the customer's discount.
fn price(cx: &Cx, who: Option<&Customer>, item: &items::Item, no_tax: bool, mode: &str, rate: i64, except: Option<i64>) -> Out<(Option<i64>, Value)> {
    if let Some(who) = who {
        let sql = "SELECT l.price, s.date FROM sale_lines l JOIN sales s ON s.id = l.sale_id
                   WHERE l.item_id = ?1 AND s.customer_id = ?2 AND s.tax_mode = ?3 AND s.is_return = 0 AND l.qty > 0 AND l.price >= 0 AND s.id IS NOT ?4
                   ORDER BY s.date DESC, s.seq DESC, l.pos LIMIT 1";
        let had: Option<(i64, String)> = db::one(cx.c, sql, params![item.id, who.id, mode, except], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if let Some((price, date)) = had {
            return Ok((Some(price), json!({ "kind": "last", "date": date })));
        }
    }
    let Some(base) = item.price else { return Ok((None, json!({ "kind": "none" }))) };
    let discount = who.and_then(|w| w.discount).filter(|d| *d > 0);
    // A price in whole money stays whole; one with decimals keeps them.
    let step = if base % PRICE == 0 { PRICE as i128 } else { 1 };
    let round = |n: i128| div(n, WHOLE as i128 * step) * step as i64;
    let mut price = round(base as i128 * (WHOLE - discount.unwrap_or(0)) as i128);
    if mode == "included" && !no_tax {
        price = round(price as i128 * (WHOLE + rate) as i128);
    }
    Ok((Some(price), json!({ "kind": "base", "rate": discount })))
}

fn read_line(cx: &Cx, v: &Value, at: usize, f: &mut Form) -> Out<Typed> {
    let field = |name: &str| format!("line.{at}.{name}");
    let item = match int(&v["item_id"]) {
        Some(id) => Some(items::find(cx, id)?.ok_or_else(|| user("error.gone"))?),
        None => None,
    };
    let discount = v["discount"] == json!(true);
    let (mut name, mut spec, mut unit, note) = (s(v, "name"), s(v, "spec"), s(v, "unit"), s(v, "note"));
    if let (Some(item), true) = (&item, name.is_empty()) {
        (name, spec, unit) = (item.name.clone(), item.spec.clone(), item.unit.clone());
    } else if discount && name.is_empty() {
        name = cx.t("form.discount", &[]);
    }
    if name.is_empty() {
        f.wrong.say(field("name"), "bad.line_name");
    }
    for (part, text, most) in [("name", &name, 80), ("spec", &spec, 60), ("unit", &unit, 10), ("note", &note, 100)] {
        f.wrong.long(field(part), text, most);
    }
    let no_tax = v["no_tax"].as_bool().unwrap_or(item.as_ref().is_some_and(|i| i.no_tax));
    let qty = if discount && v["qty"].is_null() { Some(QTY) } else { int(&v["qty"]) }.filter(|q| *q != 0);
    let (mut price_at, mut from) = (int(&v["price"]), json!({ "kind": "hand" }));
    if discount {
        price_at = price_at.map(|p| -p.abs());
    }
    if v["by"] == json!("auto") || price_at.is_none() {
        (price_at, from) = match &item {
            Some(item) if v["by"] != json!("hand") => price(cx, f.customer.as_ref(), item, no_tax, &f.tax_mode, f.tax_rate, f.old.as_ref().map(|o| o.id))?,
            _ => (None, json!({ "kind": "none" })),
        };
    }
    match (qty, price_at) {
        (None, _) => f.wrong.say(field("qty"), "bad.qty"),
        (_, None) => f.wrong.say(field("price"), "bad.price"),
        (Some(q), Some(p)) if q < 0 && p < 0 => f.wrong.say(field("price"), "bad.both_minus"),
        (Some(q), Some(p)) if too_big(q, p) => f.wrong.say(field("price"), "bad.too_big"),
        _ => {}
    }
    let sums = qty.zip(price_at).map_or_else(Sums::default, |(q, p)| sum(q, p, &f.tax_mode, f.tax_rate, no_tax));
    let new_item = item.is_none() && v["new_item"] == json!(true);
    let line = Line { item_id: item.map(|i| i.id), name, spec, unit, qty: qty.unwrap_or(0), price: price_at.unwrap_or(0), no_tax, note, sums };
    if let (true, Some((_, same))) = (new_item, items::with_key(cx, &line.name, &line.spec, None)?) {
        f.wrong.add(field("name"), "bad.name_same", json!({ "name": same }));
    }
    Ok(Typed { new_item, price: price_at, from, line })
}

fn read(cx: &Cx, args: &Value) -> Out<Form> {
    let old = int(&args["id"]).map(|id| load(cx, id)).transpose()?;
    let args = match &old {
        Some(o) => over(form(cx, &json!({ "as": "edit", "id": o.id }))?, args),
        None => args.clone(),
    };
    let kept = prefs::get(cx.c)?;
    let mut wrong = Wrong::default();
    let customer = match int(&args["customer_id"]) {
        Some(id) => Some(customers::find(cx, id)?.ok_or_else(|| user("error.gone"))?),
        None => None,
    };
    let new_customer = if customer.is_none() { s(&args, "customer_name") } else { String::new() };
    if !new_customer.is_empty() {
        customers::check_name(cx, &new_customer, None, "customer", &mut wrong)?;
    } else if customer.is_none() {
        wrong.say("customer", "bad.customer");
    }
    // A return stays tied only to a sale of the same customer.
    let origin = int(&args["origin_id"]).filter(|id| old.as_ref().is_none_or(|o| o.id != *id)).map(|id| load(cx, id)).transpose()?;
    let origin = origin.filter(|o| customer.as_ref().is_some_and(|c| c.id == o.customer_id));
    let date = s(&args, "date");
    let sold = customers::check_date(cx, &date, customer.as_ref(), &mut wrong);
    let mut due = s(&args, "due");
    if due.is_empty() {
        let term = customer.as_ref().map_or(&kept.term, |c| &c.term);
        due = sold.map(|d| day::write(day::due(d, &term.kind, term.days))).unwrap_or_default();
    } else if day::read(&due).is_none() {
        wrong.say("due", "bad.date");
    } else if sold.is_some() && due < date {
        wrong.say("due", "bad.due");
    }
    let given = opt(&args, "tax_mode");
    let tax_mode = given.unwrap_or(kept.tax_mode);
    if !prefs::MODES.contains(&tax_mode.as_str()) {
        wrong.say("tax_mode", "bad.required");
    }
    let memo = s(&args, "memo");
    wrong.long("memo", &memo, 500);
    let tax_rate = old.as_ref().or(origin.as_ref()).map_or(kept.tax_rate, |o| o.tax_rate);
    let balance = customer.as_ref().map(|c| owed::balance(cx, c.id)).transpose()?.unwrap_or(0);
    let mut f = Form { old, customer, new_customer, date, due, tax_mode, tax_rate, memo, origin, lines: vec![], sums: Sums::default(), balance, after: 0, over: 0, wrong };
    let given = args["lines"].as_array().cloned().unwrap_or_default();
    match given.len() {
        0 => f.wrong.say("lines", "bad.lines"),
        n if n > 50 => f.wrong.say("lines", "bad.lines_many"),
        _ => {}
    }
    for (at, v) in given.iter().take(50).enumerate() {
        let line = read_line(cx, v, at, &mut f)?;
        f.sums.add(&line.line.sums);
        f.lines.push(line);
    }
    if f.sums.total.abs() > TOP {
        f.wrong.say("lines", "bad.too_big");
    }
    let had = f.old.as_ref().filter(|o| f.customer.as_ref().is_some_and(|c| c.id == o.customer_id)).map_or(0, |o| o.sums.total);
    f.after = f.balance - had + f.sums.total;
    let limit = f.customer.as_ref().and_then(|c| c.limit);
    f.over = limit.filter(|l| f.after > *l && f.after > f.balance).map_or(0, |l| f.after - l);
    Ok(f)
}

/// Names of what this return takes back more of than was sold, with earlier returns.
fn return_over(cx: &Cx, f: &Form) -> Out<Vec<String>> {
    let Some(origin) = &f.origin else { return Ok(vec![]) };
    let same = |a: &Line, b: &Line| match (a.item_id, b.item_id) {
        (None, None) => a.name == b.name && a.spec == b.spec,
        (a, b) => a == b,
    };
    let mut left = lines(cx, origin.id)?;
    let earlier = "SELECT id FROM sales WHERE origin_id = ?1 AND id IS NOT ?2";
    for id in db::all(cx.c, earlier, params![origin.id, f.old.as_ref().map(|o| o.id)], |r| r.get::<_, i64>(0))? {
        left.extend(lines(cx, id)?.into_iter().filter(|l| l.qty < 0));
    }
    left.extend(f.lines.iter().map(|l| l.line.clone()).filter(|l| l.qty < 0));
    let mut out: Vec<String> = vec![];
    for typed in f.lines.iter().filter(|l| l.line.qty < 0) {
        let rest: i64 = left.iter().filter(|l| same(l, &typed.line)).map(|l| l.qty).sum();
        if rest < 0 && !out.contains(&typed.line.name) {
            out.push(typed.line.name.clone());
        }
    }
    Ok(out)
}

pub fn check(cx: &Cx, args: &Value) -> Rpc {
    let f = read(cx, args)?;
    let lines: Vec<Value> = f.lines.iter()
        .map(|l| json!({ "price": l.price, "from": l.from, "supply": l.line.sums.supply, "tax": l.line.sums.tax, "total": l.line.sums.total }))
        .collect();
    let has_last = f.customer.as_ref().map(|c| last(cx, c.id)).transpose()?.flatten().is_some();
    Ok(json!({ "due": f.due, "lines": lines, "supply": f.sums.supply, "tax": f.sums.tax, "total": f.sums.total, "balance": f.balance,
        "limit": f.customer.as_ref().and_then(|c| c.limit), "after": f.after, "over": f.over, "return_over": return_over(cx, &f)?, "has_last": has_last }))
}

/// The next number of a day. A number once given is not given again.
fn next_seq(cx: &Cx, date: &str) -> Out<i64> {
    let sql = "INSERT INTO sale_numbers (date, last) VALUES (?1, 1) ON CONFLICT (date) DO UPDATE SET last = last + 1 RETURNING last";
    Ok(cx.c.query_row(sql, [date], |r| r.get(0))?)
}

pub fn put_lines(cx: &Cx, sale_id: i64, lines: &[Line]) -> Out<()> {
    cx.c.execute("DELETE FROM sale_lines WHERE sale_id = ?1", [sale_id])?;
    let mut st = cx.c.prepare_cached(
        "INSERT INTO sale_lines (sale_id, pos, item_id, name, spec, unit, qty, price, no_tax, note, supply, tax, total) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
    )?;
    for (pos, l) in lines.iter().enumerate() {
        st.execute(params![sale_id, pos as i64, l.item_id, l.name, l.spec, l.unit, l.qty, l.price, l.no_tax, l.note, l.sums.supply, l.sums.tax, l.sums.total])?;
    }
    Ok(())
}

/// Writes a sale that was checked, new when its id is 0. Gives its id and number.
pub fn put(cx: &Cx, sale: &Sale, lines: &[Line]) -> Out<(i64, String)> {
    let mut sale = sale.clone();
    sale.is_return = sale.sums.total <= 0 && lines.iter().any(|l| l.qty < 0);
    if sale.seq == 0 {
        sale.seq = next_seq(cx, &sale.date)?;
    }
    let sums = &sale.sums;
    let values = params![sale.date, sale.seq, sale.customer_id, sale.tax_mode, sale.tax_rate, sale.due, sale.memo, sale.origin_id, sale.is_return, sums.supply, sums.tax, sums.total, sale.sample, sale.id];
    if sale.id == 0 {
        let sql = "INSERT INTO sales (date, seq, customer_id, tax_mode, tax_rate, due, memo, origin_id, is_return, supply, tax, total, sample)
                   SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13 WHERE ?14 = 0";
        cx.c.execute(sql, values)?;
        sale.id = cx.c.last_insert_rowid();
    } else {
        let sql = "UPDATE sales SET date = ?1, seq = ?2, customer_id = ?3, tax_mode = ?4, tax_rate = ?5, due = ?6, memo = ?7, origin_id = ?8, is_return = ?9,
                   supply = ?10, tax = ?11, total = ?12, sample = ?13, edited = 1 WHERE id = ?14";
        cx.c.execute(sql, values)?;
    }
    put_lines(cx, sale.id, lines)?;
    Ok((sale.id, sale.number()))
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let f = read(cx, args)?;
    if !f.wrong.none() {
        return f.wrong.out();
    }
    if f.over > 0 && args["allow_over"] != json!(true) {
        return Ok(json!({ "over": f.over }));
    }
    let customer_id = match &f.customer {
        Some(c) => c.id,
        None => int(&customers::save(cx, &json!({ "name": f.new_customer }))?["id"]).ok_or_else(|| user("error.failed"))?,
    };
    let mut lines = vec![];
    for typed in f.lines {
        let mut line = typed.line;
        if typed.new_item {
            // Two lines of one form may name the same new item.
            line.item_id = match items::with_key(cx, &line.name, &line.spec, None)? {
                Some((id, _)) => Some(id),
                None => int(&items::save(cx, &json!({ "name": line.name, "spec": line.spec, "unit": line.unit, "no_tax": line.no_tax }))?["id"]),
            };
        }
        lines.push(line);
    }
    let old = f.old.as_ref();
    if let Some(moved) = old.filter(|o| o.customer_id != customer_id) {
        cx.c.execute("UPDATE payments SET sale_id = NULL WHERE sale_id = ?1", [moved.id])?;
        cx.c.execute("UPDATE sales SET origin_id = NULL WHERE origin_id = ?1", [moved.id])?;
    }
    let sale = Sale {
        id: old.map_or(0, |o| o.id),
        seq: old.filter(|o| o.date == f.date).map_or(0, |o| o.seq),
        date: f.date,
        customer_id,
        customer: String::new(),
        tax_mode: f.tax_mode,
        tax_rate: f.tax_rate,
        due: f.due,
        memo: f.memo,
        origin_id: f.origin.map(|o| o.id),
        is_return: false,
        sums: f.sums,
        sample: old.is_some_and(|o| o.sample),
    };
    let (id, number) = put(cx, &sale, &lines)?;
    db::bump(cx.c)?;
    Ok(json!({ "id": id, "number": number, "customer_id": customer_id }))
}

pub fn delete_check(cx: &Cx, args: &Value) -> Rpc {
    let ids = ids(args);
    let (mut changes, mut payments, mut returns): (Vec<(i64, i64)>, i64, i64) = (vec![], 0, 0);
    let going = json!(ids).to_string();
    for id in &ids {
        let sale = load(cx, *id)?;
        match changes.iter_mut().find(|(who, _)| *who == sale.customer_id) {
            Some((_, change)) => *change -= sale.sums.total,
            None => changes.push((sale.customer_id, -sale.sums.total)),
        }
        payments += db::count(cx.c, "SELECT count(*) FROM payments WHERE sale_id = ?1", [id])?;
        returns += db::count(cx.c, "SELECT count(*) FROM sales WHERE origin_id = ?1 AND id NOT IN (SELECT value FROM json_each(?2))", params![id, going])?;
    }
    Ok(json!({ "customers": owed::shift(cx, &changes)?, "payments": payments, "returns": returns }))
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    remove(cx, "sales", args)
}

/// Whoever pointed at a deleted sale stays and only loses the link.
pub fn remove(cx: &Cx, table: &str, args: &Value) -> Rpc {
    let mut n = 0;
    for id in ids(args) {
        n += cx.c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
    }
    if n == 0 {
        return Err(user("error.gone"));
    }
    db::bump(cx.c)?;
    Ok(json!({ "n": n }))
}

pub fn price_history(cx: &Cx, args: &Value) -> Rpc {
    let given = params![int(&args["item_id"]), int(&args["customer_id"]), int(&args["except"])];
    let sql = |test: &str| {
        format!(
            "SELECT s.date, s.seq, l.price, s.tax_mode, c.name FROM sale_lines l JOIN sales s ON s.id = l.sale_id JOIN customers c ON c.id = s.customer_id
             WHERE l.item_id = ?1 AND s.is_return = 0 AND l.qty > 0 AND l.price >= 0 AND s.id IS NOT ?3 AND {test} ORDER BY s.date DESC, s.seq DESC, l.pos LIMIT 5"
        )
    };
    let here = db::all(cx.c, &sql("s.customer_id = ?2"), given, |r| {
        let date: String = r.get(0)?;
        Ok(json!({ "number": format!("{date}-{}", r.get::<_, i64>(1)?), "date": date, "price": r.get::<_, i64>(2)?, "tax_mode": r.get::<_, String>(3)? }))
    })?;
    let others = db::all(cx.c, &sql("s.customer_id IS NOT ?2"), given, |r| {
        Ok(json!({ "date": r.get::<_, String>(0)?, "price": r.get::<_, i64>(2)?, "tax_mode": r.get::<_, String>(3)?, "customer": r.get::<_, String>(4)? }))
    })?;
    let count = |test: &str| {
        let sql = format!("SELECT count(*) FROM sale_lines l JOIN sales s ON s.id = l.sale_id WHERE l.item_id = ?1 AND s.is_return = 0 AND l.qty > 0 AND l.price >= 0 AND s.id IS NOT ?3 AND {test}");
        db::count(cx.c, &sql, given)
    };
    Ok(json!({ "here": here, "others": others, "count": { "here": count("s.customer_id = ?2")?, "others": count("s.customer_id IS NOT ?2")? } }))
}
