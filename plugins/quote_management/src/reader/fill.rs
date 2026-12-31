//! From what was found in a text to the form of a document, with a mark on every value a person should look at.
use super::{Draft, Found, Known, MOST_LINES, Off, Piece, card, number, rules};
use crate::bank::names::{alike, letters, payer_key};
use crate::money::{self, QTY};
use crate::{dates, docs, store};
use plugin_kit::App;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};

pub struct Reading<'a> {
    pub by: &'static str,
    pub text: &'a str,
    pub kind: &'static str,
    pub draft: Draft,
    pub customers: &'a [Known],
    pub items: &'a [Known],
}

struct Marks {
    all: Map<String, Value>,
    model: bool,
}

impl Marks {
    fn put(&mut self, field: impl Into<String>, mark: &str) {
        if mark != "ai" || self.model {
            self.all.insert(field.into(), json!(mark));
        }
    }

    fn found(&mut self, field: impl Into<String>, guess: bool) {
        self.put(field, if guess { "guess" } else { "ai" });
    }
}

/// Who the text is from: one customer, whether the text says so, and those it could be when there are several.
fn customer<'a>(c: &Connection, r: &Reading<'a>) -> Out<(Option<&'a Known>, bool, Vec<&'a Known>)> {
    let text = letters(r.text);
    let key = payer_key(&r.draft.customer);
    let same: Vec<&Known> = r.customers.iter().filter(|k| !key.is_empty() && k.keys.contains(&key)).collect();
    if !same.is_empty() {
        return Ok(one(same, false));
    }
    let hits: Vec<(&Known, &str)> = r.customers.iter().filter_map(|k| Some((k, k.keys.iter().filter(|key| key.chars().count() >= 2 && text.contains(key.as_str())).max_by_key(|key| key.len())?.as_str()))).collect();
    // A short name inside a longer one that is also there says nothing by itself.
    let whole: Vec<&Known> = hits.iter().filter(|(_, a)| !hits.iter().any(|(_, b)| b.len() > a.len() && b.contains(a))).map(|(k, _)| *k).collect();
    let in_piece = |k: &&Known| key.is_empty() || k.keys.iter().any(|x| alike(x, &key));
    if whole.iter().any(in_piece) {
        return Ok(one(whole.into_iter().filter(in_piece).collect(), false));
    }
    for m in rules::patterns().email.find_iter(r.text) {
        let ids = db::all(c, "SELECT id FROM customers WHERE hidden = 0 AND email = ?1 COLLATE NOCASE UNION SELECT customer_id FROM contacts WHERE email = ?1 COLLATE NOCASE", [m.as_str()], |r| r.get::<_, i64>(0))?;
        let found: Vec<&Known> = r.customers.iter().filter(|k| ids.contains(&k.id)).collect();
        if !found.is_empty() {
            return Ok(one(found, false));
        }
    }
    let near: Vec<&Known> = r.customers.iter().filter(|k| k.keys.iter().any(|x| alike(x, &key))).collect();
    if near.is_empty() {
        return Ok((r.customers.iter().find(|k| Some(k.id) == r.draft.customer_id), true, vec![]));
    }
    Ok(one(near, true))
}

fn one(found: Vec<&Known>, guess: bool) -> (Option<&Known>, bool, Vec<&Known>) {
    if found.len() == 1 { (Some(found[0]), guess, vec![]) } else { (None, false, found.into_iter().take(5).collect()) }
}

/// The saved item a line speaks of, and whether that is only likely.
fn item<'a>(items: &'a [Known], p: &Piece) -> Option<(&'a Known, bool)> {
    let key = letters(&p.name);
    if let Some(found) = items.iter().find(|k| k.keys.contains(&key)) {
        return Some((found, false));
    }
    if let Some(found) = items.iter().find(|k| Some(k.id) == p.item) {
        let like = found.keys.iter().any(|k| alike(k, &key));
        return Some((found, !like));
    }
    // "오늘 말씀드린 사무용 의자" speaks of the longest name in it.
    let inside = items.iter().flat_map(|k| k.keys.iter().map(move |key| (k, key))).filter(|(_, k)| k.chars().count() >= 2 && key.contains(k.as_str())).max_by_key(|(_, k)| k.len());
    if let Some((found, _)) = inside {
        return Some((found, false));
    }
    let mut wider = items.iter().filter(|k| k.keys.iter().any(|x| alike(x, &key)));
    let found = wider.next()?;
    wider.next().is_none().then_some((found, true))
}

/// The price of one when only the sum is known. None: it does not come out even.
fn each(total: i64, qty: i64, digits: u32) -> Option<i64> {
    let (whole, unit) = (i128::from(total) * i128::from(QTY), i128::from(QTY) / 10i128.pow(digits.min(4)));
    let price = whole.checked_div(i128::from(qty)).filter(|p| p * i128::from(qty) == whole && p % unit == 0 && *p >= 0)?;
    i64::try_from(price).ok()
}

/// Whether the price of a picked item came from the customer's price list.
fn from_list(c: &Connection, list: Option<i64>, item: i64) -> Out<bool> {
    let Some(list) = list else { return Ok(false) };
    let sql = "SELECT count(*) FROM price_lists WHERE id = ?1 AND (mode = 'percent' OR EXISTS (SELECT 1 FROM price_list_items WHERE list_id = ?1 AND item_id = ?2))";
    Ok(db::count(c, sql, (list, item))? > 0)
}

fn off(target: &mut Value, by: &Off) {
    match by {
        Off::Percent(p) => (target["discount_kind"], target["discount"]) = (json!("percent"), json!(money::text(*p, 3))),
        Off::Amount(n) => (target["discount_kind"], target["discount"]) = (json!("amount"), json!(number(*n))),
    }
}

struct Lines<'a> {
    app: &'a App,
    c: &'a Connection,
    customer: Option<i64>,
    price_list: Option<i64>,
    digits: u32,
    tax: Value,
}

impl Lines<'_> {
    fn line(&self, n: usize, p: &Piece, known: Option<(&Known, bool)>, marks: &mut Marks) -> Rpc {
        let at = |field: &str| format!("lines.{n}.{field}");
        let (mut qty, mut unit, mut detail) = (p.qty.unwrap_or(Found { value: QTY, guess: true }), p.unit.clone(), p.detail.clone());
        let mut price = p.price;
        if let (None, Some(total)) = (price, p.total) {
            price = each(total.value, qty.value, self.digits).map(|value| Found { value, ..total });
            if price.is_none() {
                let was = format!("{}{}", number(qty.value), unit);
                detail = if detail.is_empty() { was } else { format!("{detail} · {was}") };
                (price, qty, unit) = (Some(total), Found { value: QTY, guess: true }, String::new());
            }
        }
        let mut line = match known {
            Some((k, _)) => {
                let picked = docs::pick(self.app, &json!({ "customer": self.customer, "price_list": self.price_list, "items": [{ "id": k.id, "qty": number(qty.value) }] }))?;
                picked["lines"][0].clone()
            }
            None => json!({ "part": false, "item": null, "name": p.name, "detail": "", "unit": "", "price": "", "price_own": true, "discount_kind": "percent", "discount": "0", "tax": self.tax }),
        };
        line["qty"] = json!(number(qty.value));
        marks.found(at("qty"), qty.guess);
        if !unit.is_empty() {
            line["unit"] = json!(unit);
        }
        // The size in the name of a kept item is no remark of its own.
        if !detail.is_empty() && !line["name"].as_str().is_some_and(|n| n.contains(detail.as_str())) {
            line["detail"] = json!(detail);
        }
        marks.found(at("name"), known.map_or(p.name_guess, |(_, guess)| guess));
        match (price, known) {
            (Some(price), _) => {
                (line["price"], line["price_own"]) = (json!(number(price.value)), json!(true));
                marks.found(at("price"), price.guess);
            }
            (None, Some((k, _))) => marks.put(at("price"), if from_list(self.c, self.price_list, k.id)? { "list" } else { "item" }),
            (None, None) => marks.put(at("price"), "missing"),
        }
        if let Some(by) = &p.discount {
            off(&mut line, by);
            marks.put(at("discount"), "ai");
        }
        Ok(line)
    }
}

pub fn document(app: &App, c: &Connection, mut r: Reading) -> Rpc {
    let mut marks = Marks { all: Map::new(), model: r.by == "model" };
    let (chosen, guess, near) = customer(c, &r)?;
    match chosen {
        Some(_) => marks.found("customer", guess),
        None => marks.put("customer", "missing"),
    }
    let customer = chosen.map(|k| k.id);
    let mut doc = docs::blank(app, &json!({ "kind": r.kind, "customer": customer }))?;
    if let Some(o) = doc.as_object_mut() {
        o.remove("billed");
    }

    // A day the text does not have is the model's own: today, which is there already, is the better one.
    if let Some(date) = r.draft.date.as_ref().filter(|d| !d.guess) {
        match date.value {
            Some(day) => {
                doc["date"] = json!(dates::text(day));
                marks.found("date", false);
            }
            None => marks.put("date", "missing"),
        }
    }
    if let Some(due) = r.draft.due.as_ref().filter(|_| r.kind != "delivery") {
        doc["due"] = due.value.map_or(Value::Null, |d| json!(dates::text(d)));
        doc["terms"] = json!("own");
        match due.value {
            Some(_) => marks.found("due", due.guess),
            None => marks.put("due", "missing"),
        }
    }
    let (order_field, order) = if r.kind == "invoice" { ("order_no", &r.draft.order_no) } else { ("ref", if r.draft.reference.is_empty() { &r.draft.order_no } else { &r.draft.reference }) };
    for (field, value) in [("ref", &r.draft.reference), (order_field, order)] {
        if !value.is_empty() {
            doc[field] = json!(value);
            marks.put(field, "ai");
        }
    }
    if let Some(mode) = r.draft.tax {
        doc["tax_mode"] = json!(mode);
        marks.put("tax_mode", "ai");
    }
    if let Some(n) = r.draft.shipping {
        doc["shipping"] = json!(number(n.value));
        marks.found("shipping", n.guess);
    }
    // Words such as "the new office" are no address and must not take the place of the kept one.
    if r.draft.ship_to.chars().any(char::is_numeric) {
        doc["who"]["ship_to"] = json!(r.draft.ship_to);
        marks.put("who.ship_to", "ai");
    }

    // The sum of the only line is the price of that line.
    if let [only] = r.draft.lines.as_mut_slice()
        && only.price.is_none()
        && only.total.is_none()
    {
        only.total = r.draft.total;
    }
    let (_, digits) = store::currency(c)?;
    let work = Lines { app, c, customer, price_list: doc["price_list"].as_i64(), digits, tax: doc["default_tax"].clone() };
    let lines = r.draft.lines.iter().take(MOST_LINES).enumerate().map(|(n, p)| work.line(n, p, item(r.items, p), &mut marks)).collect::<Out<Vec<Value>>>()?;
    let by_line = r.draft.lines.iter().any(|l| l.discount.is_some());
    if !lines.is_empty() {
        doc["lines"] = json!(lines);
    }
    if by_line {
        doc["discount_place"] = json!("line");
    }
    if let Some(all) = &r.draft.discount {
        // A document has one place for discounts. The one on everything is left for the person when lines have their own.
        if by_line {
            marks.put("discount", "missing");
        } else {
            doc["discount_place"] = json!("doc");
            off(&mut doc, &all.value);
            marks.found("discount", all.guess);
        }
    }

    let doc = docs::calc(app, &json!({ "doc": doc }))?["doc"].clone();
    let new_customer = if chosen.is_none() { card::sender(&r.draft, r.text) } else { Value::Null };
    Ok(json!({ "by": r.by, "kind": r.kind, "doc": doc, "marks": marks.all, "quotes": r.draft.quotes, "customers": super::named(&near), "new_customer": new_customer, "requests": r.draft.requests }))
}
