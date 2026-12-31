//! A document as a form sends it: read, tidied and worked out. Nothing is stored here.
use crate::dates;
use crate::money::{self, Line, Off, Rounding, Sheet, Tax, Totals, Whole};
use crate::store::{currency, id_of, ids_of, join, problem, said, settings, typed};
use plugin_kit::rpc::{Out, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{Env, db};
use std::hash::{DefaultHasher, Hash, Hasher};

pub const KINDS: [&str; 3] = ["quote", "delivery", "invoice"];
const MOST_LINES: usize = 200;
const WHO: [&str; 6] = ["name", "tax_no", "bill_to", "ship_to", "email", "phone"];

/// One line as it is stored.
#[derive(Clone)]
pub struct Row {
    pub part: bool,
    pub item: Option<i64>,
    pub name: String,
    pub detail: String,
    pub unit: String,
    pub price_own: bool,
    pub off_kind: String,
    /// Nothing was written in it: it is left out when the document is saved.
    pub empty: bool,
    pub line: Line,
}

pub struct Worked {
    /// The document for the form: numbers tidied, amounts and totals filled in.
    pub doc: Value,
    pub kind: String,
    pub rows: Vec<Row>,
    pub totals: Totals,
    pub customer: Option<i64>,
    pub rounding: String,
    pub discount: i64,
    pub shipping: i64,
    pub adjust: i64,
    pub round_to: i64,
    pub tax_own: Option<i64>,
    /// Values that are wrong.
    pub problems: Vec<Value>,
    /// Values that have to be there before it can be saved.
    pub missing: Vec<Value>,
    pub tax_reset: bool,
}

pub struct Customer {
    pub display: String,
    pub who: Value,
    pub terms: String,
    pub tax: Option<i64>,
    pub price_list: Option<i64>,
}

pub fn customer(c: &Connection, id: i64) -> Out<Option<Customer>> {
    let sql = "SELECT display, tax_no, bill_to, CASE WHEN ship_same THEN bill_to ELSE ship_to END, email, CASE WHEN phone = '' THEN mobile ELSE phone END, terms, tax_id, price_list_id FROM customers WHERE id = ?1";
    Ok(db::one(c, sql, [id], |r| {
        let mut who = json!({ "of": id });
        for (n, key) in WHO.iter().enumerate() {
            who[key] = json!(r.get::<_, String>(n)?);
        }
        Ok(Customer { display: r.get(0)?, who, terms: r.get(6)?, tax: r.get(7)?, price_list: r.get(8)? })
    })?)
}

pub fn tax(c: &Connection, id: i64) -> Out<Option<Tax>> {
    Ok(db::one(c, "SELECT name, rate FROM taxes WHERE id = ?1", [id], |r| Ok(Tax { id: Some(id), name: r.get(0)?, rate: r.get(1)? }))?)
}

/// The tax a line without an item starts with.
pub fn usual_tax(c: &Connection, customer: Option<&Customer>) -> Out<Option<i64>> {
    match customer.and_then(|c| c.tax) {
        Some(id) => Ok(Some(id)),
        None => Ok(db::one(c, "SELECT id FROM taxes WHERE hidden = 0 ORDER BY id LIMIT 1", [], |r| r.get(0))?),
    }
}

/// What an item costs in a price list, in ten-thousandths.
pub fn listed(c: &Connection, list: Option<i64>, item: i64, price: i64, digits: u32) -> Out<i64> {
    let Some(list) = list else { return Ok(price) };
    let sql = "SELECT l.mode, l.percent, i.price FROM price_lists l LEFT JOIN price_list_items i ON i.list_id = l.id AND i.item_id = ?2 WHERE l.id = ?1";
    let found: Option<(String, i64, Option<i64>)> = db::one(c, sql, (list, item), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    Ok(match found {
        Some((mode, percent, _)) if mode == "percent" => money::listed(price, percent, digits),
        Some((_, _, Some(own))) => own,
        _ => price,
    })
}

/// Sets the prices of the lines whose item the price list has a price for, unless the person typed them. Gives how many changed.
pub fn reprice(c: &Connection, doc: &mut Value, list: Option<i64>) -> Out<usize> {
    let digits = currency(c)?.1;
    let mut changed = 0;
    for line in doc["lines"].as_array_mut().into_iter().flatten() {
        let Some(item) = id_of(&line["item"]).filter(|_| line["price_own"] != json!(true)) else { continue };
        let Some(price) = db::one(c, "SELECT price FROM items WHERE id = ?1", [item], |r| r.get::<_, i64>(0))? else { continue };
        let price = json!(money::text(listed(c, list, item, price, digits)?, 4));
        if line["price"] != price {
            line["price"] = price;
            changed += 1;
        }
    }
    doc["price_list"] = json!(list);
    Ok(changed)
}

/// Reads typed numbers and keeps what is wrong with them.
struct Reader {
    problems: Vec<Value>,
    digits: u32,
}

impl Reader {
    /// The number, and its text for the form: tidied when it can be read, else as it was typed.
    fn number(&mut self, field: &str, line: Option<usize>, v: &Value, places: u32) -> (i64, String) {
        let text = typed(v);
        if text.is_empty() {
            return (0, text);
        }
        match money::parse(&text, places) {
            Ok(n) => (n, money::text(n, places)),
            Err(e) => {
                self.problems.push(problem(field, line, &e.1));
                (0, text)
            }
        }
    }

    /// The same, 0 when it is not between the two.
    fn between(&mut self, field: &str, line: Option<usize>, v: &Value, places: u32, (low, high): (i64, i64), key: &str) -> (i64, String) {
        let (n, text) = self.number(field, line, v, places);
        if (low..=high).contains(&n) {
            return (n, text);
        }
        self.problems.push(problem(field, line, key));
        (0, text)
    }

    fn off(&mut self, field: &str, line: Option<usize>, kind: &str, v: &Value) -> (i64, String) {
        if kind == "amount" { self.between(field, line, v, self.digits, (0, money::TOP), "bad.discount") } else { self.between(field, line, v, 3, (0, money::WHOLE), "bad.percent") }
    }

    fn text(&mut self, field: &str, line: Option<usize>, v: &Value, most: usize) -> String {
        let text = v.as_str().unwrap_or_default().trim_end().to_string();
        if text.chars().count() > most {
            self.problems.push(problem(field, line, "bad.long"));
        }
        text
    }
}

fn off(kind: &str, n: i64) -> Off {
    if kind == "amount" { Off::Amount(n) } else { Off::Percent(n) }
}

fn choice(v: &Value, allowed: &[&str], usual: &str) -> String {
    v.as_str().filter(|s| allowed.contains(s)).unwrap_or(usual).to_string()
}

/// The names and rates of the taxes a stored document was saved with: a later change of a tax leaves it as it was.
struct Stored {
    rounding: String,
    taxes: Vec<Tax>,
}

fn stored(c: &Connection, id: Option<i64>) -> Out<Option<Stored>> {
    let Some(id) = id else { return Ok(None) };
    let Some(rounding) = db::one(c, "SELECT tax_rounding FROM docs WHERE id = ?1", [id], |r| r.get(0))? else { return Ok(None) };
    let taxes = db::all(c, "SELECT DISTINCT tax_id, tax_name, tax_rate FROM doc_lines WHERE doc_id = ?1 AND tax_rate IS NOT NULL", [id], |r| Ok(Tax { id: r.get(0)?, name: r.get(1)?, rate: r.get(2)? }))?;
    Ok(Some(Stored { rounding, taxes }))
}

fn blank_line(l: &Value) -> bool {
    let one = typed(&l["qty"]);
    s(l, "name").is_empty() && s(l, "detail").is_empty() && id_of(&l["item"]).is_none() && matches!(typed(&l["price"]).as_str(), "" | "0") && (one.is_empty() || one == "1" || one == "0")
}

fn read_line(c: &Connection, r: &mut Reader, n: usize, l: &Value, place: &str, stored: Option<&Stored>, missing: &mut Vec<Value>) -> Out<(Row, Value)> {
    let at = Some(n);
    let name = r.text("name", at, &l["name"], 300);
    if l["part"].as_bool().unwrap_or(false) {
        let line = Line { part: true, qty: 0, price: 0, off: Off::Percent(0), tax: None };
        let row = Row { part: true, item: None, name: name.clone(), detail: String::new(), unit: String::new(), price_own: false, off_kind: "percent".into(), empty: name.trim().is_empty(), line };
        return Ok((row, json!({ "part": true, "item": null, "name": name, "detail": "", "qty": "0", "unit": "", "price": "0", "price_own": false, "discount_kind": "percent", "discount": "0", "tax": null, "tax_name": "", "tax_rate": "", "amount": 0 })));
    }
    let empty = blank_line(l);
    let detail = r.text("name", at, &l["detail"], 3000);
    let unit = r.text("qty", at, &l["unit"], 30);
    let given = if l["qty"].is_null() { json!("1") } else { l["qty"].clone() };
    const QTY_TOP: i64 = 1_000_000_000 * money::QTY;
    let (qty, qty_text) = r.between("qty", at, &given, 4, (-QTY_TOP, QTY_TOP), "bad.qty");
    let (price, price_text) = r.between("price", at, &l["price"], 4, (0, i64::MAX), "bad.price");
    if !empty {
        if name.trim().is_empty() && detail.trim().is_empty() {
            missing.push(problem("name", at, "bad.need"));
        }
        for (field, text) in [("qty", &qty_text), ("price", &price_text)] {
            if text.is_empty() {
                missing.push(problem(field, at, "bad.need"));
            }
        }
    }
    let off_kind = choice(&l["discount_kind"], &["percent", "amount"], "percent");
    let (mut by, off_text) = if place == "line" { r.off("discount", at, &off_kind, &l["discount"]) } else { (0, "0".into()) };
    let worth = money::gross(qty, price, r.digits);
    if worth.saturating_abs() > money::TOP {
        r.problems.push(problem("price", at, "bad.total_top"));
        by = 0;
    }
    if off_kind == "amount" && by > 0 && (qty < 0 || by > worth) {
        r.problems.push(problem("discount", at, if qty < 0 { "bad.discount_return" } else { "bad.discount" }));
        by = 0;
    }
    let tax = match id_of(&l["tax"]) {
        None => None,
        Some(id) => {
            let kept = stored.and_then(|s| s.taxes.iter().find(|t| t.id == Some(id)).cloned());
            let found = if kept.is_some() { kept } else { tax(c, id)? };
            if found.is_none() {
                r.problems.push(problem("tax", at, "bad.tax_gone"));
            }
            found
        }
    };
    let top = worth.saturating_abs() > money::TOP;
    let line = Line { part: false, qty: if top { 0 } else { qty }, price, off: off(&off_kind, by), tax };
    let item = id_of(&l["item"]);
    let price_own = l["price_own"].as_bool().unwrap_or(false);
    let shown = json!({ "part": false, "item": item, "name": name, "detail": detail, "qty": qty_text, "unit": unit, "price": price_text, "price_own": price_own,
        "discount_kind": off_kind, "discount": if off_text.is_empty() { "0".into() } else { off_text }, "tax": line.tax.as_ref().and_then(|t| t.id),
        "tax_name": line.tax.as_ref().map_or("", |t| &t.name), "tax_rate": line.tax.as_ref().map_or(String::new(), |t| money::text(t.rate, 3)), "amount": money::line(&line, r.digits) });
    Ok((Row { part: false, item, name, detail, unit, price_own, off_kind, empty, line }, shown))
}

/// Who the document is for: the customer's name and addresses, unless the form already has them for this customer.
/// Gives true when another customer was chosen.
fn who(doc: &mut Value, customer: Option<&Customer>) -> bool {
    let Some(customer) = customer else { return false };
    let given = &doc["who"];
    let of = id_of(&given["of"]);
    if of.is_some() && of == id_of(&customer.who["of"]) {
        return false;
    }
    let mut next = customer.who.clone();
    if of.is_none() {
        for key in WHO {
            if let Some(own) = given[key].as_str().filter(|s| !s.trim().is_empty()) {
                next[key] = json!(own);
            }
        }
    }
    doc["who"] = next;
    of.is_some()
}

fn basis(sheet: &Sheet) -> String {
    let mut h = DefaultHasher::new();
    for l in sheet.lines.iter().filter(|l| !l.part) {
        (l.qty, l.price, format!("{:?}", l.off), l.tax.as_ref().map(|t| (t.id, t.rate))).hash(&mut h);
    }
    (sheet.inclusive, format!("{:?}", sheet.off)).hash(&mut h);
    format!("{:x}", h.finish())
}

pub fn work(c: &Connection, env: &Env, given: &Value) -> Out<Worked> {
    let kind = s(given, "kind");
    if !KINDS.contains(&kind.as_str()) {
        return Err(user("bad.kind"));
    }
    let (code, digits) = currency(c)?;
    let id = id_of(&given["id"]);
    let stored = stored(c, id)?;
    let mut doc = given.clone();
    let mut r = Reader { problems: vec![], digits };
    let mut missing = vec![];

    let customer_id = id_of(&given["customer"]);
    let found = customer_id.map(|id| customer(c, id)).transpose()?.flatten();
    let customer_id = customer_id.filter(|_| found.is_some());
    if customer_id.is_none() {
        missing.push(problem("customer", None, "bad.need"));
    }
    if who(&mut doc, found.as_ref())
        && let Some(new) = &found
    {
        if kind == "invoice" && !new.terms.is_empty() {
            doc["terms"] = json!(new.terms);
        }
        if id_of(&doc["price_list"]) != new.price_list {
            reprice(c, &mut doc, new.price_list)?;
        }
    }
    let mut shown_who = Map::new();
    for key in WHO {
        shown_who.insert(key.into(), json!(r.text("customer", None, &doc["who"][key], 1000)));
    }
    shown_who.insert("of".into(), json!(id_of(&doc["who"]["of"])));

    let date = match dates::parse(&s(&doc, "date")) {
        Ok(d) => Some(d),
        Err(_) if s(&doc, "date").is_empty() => { missing.push(problem("date", None, "bad.need")); None }
        Err(e) => { r.problems.push(problem("date", None, &e.1)); None }
    };
    let terms = if kind == "invoice" { choice(&doc["terms"], &dates::TERMS, if s(&doc, "due").is_empty() { "now" } else { "own" }) } else { String::new() };
    let due = match date.and_then(|d| dates::due(d, &terms)) {
        Some(due) if kind == "invoice" => dates::text(due),
        _ if kind == "delivery" => String::new(),
        _ => s(&doc, "due"),
    };
    if !due.is_empty() {
        match dates::parse(&due) {
            Err(e) => r.problems.push(problem("due", None, &e.1)),
            Ok(d) if date.is_some_and(|from| d < from) => r.problems.push(problem("due", None, "bad.due_before")),
            Ok(_) => {}
        }
    }

    let place = choice(&doc["discount_place"], &["none", "line", "doc"], "line");
    let when = choice(&doc["discount_when"], &["before", "after"], "before");
    let off_kind = choice(&doc["discount_kind"], &["percent", "amount"], "percent");
    let (discount, discount_text) = if place == "doc" { r.off("discount", None, &off_kind, &doc["discount"]) } else { (0, "0".into()) };
    let (shipping, shipping_text) = r.between("shipping", None, &doc["shipping"], digits, (0, money::TOP), "bad.shipping");
    let (adjust, adjust_text) = r.between("adjust", None, &doc["adjust"], digits, (-money::TOP, money::TOP), "bad.number");
    let round_to = doc["round_to"].as_i64().or_else(|| typed(&doc["round_to"]).parse().ok()).unwrap_or(0);
    if !(0..=money::TOP).contains(&round_to) {
        r.problems.push(problem("round_to", None, "bad.number"));
    }
    let round_to = round_to.clamp(0, money::TOP);

    let given_lines = doc["lines"].as_array().cloned().unwrap_or_default();
    if given_lines.len() > MOST_LINES {
        r.problems.push(problem("lines", None, "bad.lines_many"));
    }
    let (mut rows, mut lines) = (vec![], vec![]);
    for (n, l) in given_lines.iter().take(MOST_LINES).enumerate() {
        let (row, line) = read_line(c, &mut r, n, l, &place, stored.as_ref(), &mut missing)?;
        rows.push(row);
        lines.push(line);
    }
    if !rows.iter().any(|l| !l.part && !l.empty) {
        missing.push(problem("lines", None, "bad.need_line"));
    }

    let rounding = match stored {
        Some(stored) => stored.rounding,
        None => settings(c)?["tax"]["rounding"].as_str().unwrap_or("half").to_string(),
    };
    let mode = choice(&doc["tax_mode"], &["exclusive", "inclusive"], "exclusive");
    let off = match (place.as_str(), when.as_str()) {
        ("doc", "after") => Whole::AfterTax(off(&off_kind, discount)),
        ("doc", _) => Whole::BeforeTax(off(&off_kind, discount)),
        _ => Whole::None,
    };
    let mut sheet = Sheet { lines: rows.iter().map(|l| l.line.clone()).collect(), inclusive: mode == "inclusive", rounding: Rounding::of(&rounding), off, shipping, adjust, round_to, tax_own: None, digits };
    let mut totals = money::totals(&sheet);
    let base = if when == "after" { totals.subtotal + if sheet.inclusive { 0 } else { totals.tax } } else { totals.subtotal };
    if place == "doc" && off_kind == "amount" && base > 0 && discount > base {
        r.problems.push(problem("discount", None, "bad.discount"));
    }

    let basis = basis(&sheet);
    let (own, mut own_text) = r.number("tax_own", None, &doc["tax_own"], digits);
    let before = s(&doc["totals"], "basis");
    let tax_reset = !own_text.is_empty() && !before.is_empty() && before != basis;
    let mut tax_own = None;
    if tax_reset {
        own_text = String::new();
        r.problems.retain(|p| p["field"] != "tax_own");
    } else if !own_text.is_empty() {
        if own < 0 || own > totals.subtotal.max(0) {
            r.problems.push(problem("tax_own", None, "bad.tax_own"));
        } else if !totals.taxes.is_empty() {
            tax_own = Some(own);
            sheet.tax_own = tax_own;
            totals = money::totals(&sheet);
        }
    }
    if totals.total < 0 {
        r.problems.push(problem("total", None, "bad.total_negative"));
    } else if totals.total > money::TOP {
        let mut p = problem("total", None, "bad.total_top");
        p["vars"] = json!({ "top": said(c, env, money::TOP)? });
        r.problems.push(p);
    }

    let notes = r.text("notes", None, &doc["notes"], 5000);
    let terms_text = r.text("terms_text", None, &doc["terms_text"], 5000);
    let defined = settings(c)?["fields"][&kind].as_array().cloned().unwrap_or_default();
    let mut fields = Map::new();
    for (name, v) in doc["fields"].as_object().into_iter().flatten().take(20) {
        let text = r.text(&format!("fields.{name}"), None, v, 1000);
        fields.insert(name.clone(), json!(text));
    }
    for f in defined.iter().filter(|f| f["need"] == json!(true)) {
        let name = s(f, "name");
        if fields.get(&name).and_then(Value::as_str).is_none_or(|v| v.trim().is_empty()) {
            missing.push(problem(&format!("fields.{name}"), None, "bad.need"));
        }
    }
    let (reference, order_no, adjust_name) = (r.text("ref", None, &doc["ref"], 100), r.text("order_no", None, &doc["order_no"], 100), r.text("adjust", None, &doc["adjust_name"], 60));
    let qty = rows.iter().filter(|l| !l.part).map(|l| l.line.qty).sum::<i64>();
    let zero = |text: String| if text.is_empty() { "0".to_string() } else { text };
    let taxes: Vec<Value> = totals.taxes.iter().map(|t| json!({ "id": t.id, "name": t.name, "rate": money::text(t.rate, 3), "tax": t.tax })).collect();
    let usual = usual_tax(c, found.as_ref())?;
    let mut out = json!({
        "id": id, "rev": doc["rev"].as_i64().unwrap_or(0), "kind": kind, "number": s(&doc, "number"), "number_auto": doc["number_auto"].as_bool().unwrap_or(false),
        "customer": customer_id, "customer_name": found.as_ref().map_or("", |c| &c.display), "who": shown_who, "date": s(&doc, "date"), "due": due, "terms": terms, "ref": reference, "order_no": order_no,
        "staff": id_of(&doc["staff"]), "price_list": id_of(&doc["price_list"]), "tax_mode": mode, "discount_place": place, "discount_when": when, "discount_kind": off_kind, "discount": zero(discount_text),
    });
    join(&mut out, json!({
        "shipping": zero(shipping_text), "adjust_name": adjust_name, "adjust": zero(adjust_text), "round_to": round_to, "tax_own": own_text, "lines": lines,
        "notes": notes, "terms_text": terms_text, "fields": fields, "from": ids_of(&doc["from"]), "files": doc["files"].as_array().cloned().unwrap_or_default(), "default_tax": usual, "currency": code,
        "totals": { "subtotal": totals.subtotal, "discount": totals.discount, "taxes": taxes, "tax": totals.tax, "shipping": shipping, "adjust": adjust, "rounding": totals.rounding, "total": totals.total, "qty": money::text(qty, 4), "basis": basis },
    }));
    Ok(Worked { doc: out, kind, rows, totals, customer: customer_id, rounding, discount, shipping, adjust, round_to, tax_own, problems: r.problems, missing, tax_reset })
}

/// The tax in each line of a document: every tax is shared out over its lines, and the parts add up to `tax_total`.
pub fn line_taxes(lines: &[(i64, Option<(String, i64)>)], inclusive: bool, rounding: Rounding, tax_total: i64) -> Vec<i64> {
    let mut out = vec![0; lines.len()];
    let mut kinds: Vec<(&(String, i64), Vec<usize>)> = vec![];
    for (n, (_, tax)) in lines.iter().enumerate() {
        let Some(tax) = tax else { continue };
        match kinds.iter_mut().find(|(k, _)| *k == tax) {
            Some((_, at)) => at.push(n),
            None => kinds.push((tax, vec![n])),
        }
    }
    let worked: Vec<i64> = kinds
        .iter()
        .map(|((_, rate), at)| {
            let base: i128 = at.iter().map(|n| i128::from(lines[*n].0)).sum();
            money::ratio(base * i128::from(*rate), i128::from(if inclusive { money::WHOLE + rate } else { money::WHOLE }), rounding)
        })
        .collect();
    let own = tax_total - worked.iter().sum::<i64>();
    for (k, (_, at)) in kinds.iter().enumerate() {
        let tax = worked[k] + if k == 0 { own } else { 0 };
        let bases: Vec<i64> = at.iter().map(|n| lines[*n].0).collect();
        for (n, part) in at.iter().zip(money::share(tax, &bases)) {
            out[*n] = part;
        }
    }
    out
}
