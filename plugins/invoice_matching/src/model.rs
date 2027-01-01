//! What is kept, as Rust values, and how it is read and written. The rules are in `compare`.
use crate::num::{self, Dec};
use crate::words;
use plugin_kit::db::{all, one};
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::{Connection, Row, params};
use plugin_kit::serde_json::{self, Map, Value, json};
use std::collections::BTreeMap;

pub const LINES_MAX: usize = 300;
pub const KINDS: [&str; 14] = ["port", "agency", "cargo", "fuel", "commission", "ets", "fueleu", "parts", "stores", "repair", "lube", "insurance", "crew", "other"];

/// Why an invoice is not simply right. The text is `reason.<code>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Reason {
    pub code: String,
    pub vars: Value,
    pub line: Option<i64>,
    pub field: Option<String>,
}

impl Reason {
    pub fn new(code: &str, vars: Value) -> Self {
        Reason { code: code.into(), vars, line: None, field: None }
    }

    pub fn line(mut self, id: i64) -> Self {
        self.line = Some(id);
        self
    }

    pub fn field(mut self, name: &str) -> Self {
        self.field = Some(name.into());
        self
    }

    pub fn json(&self) -> Value {
        json!({ "code": self.code, "vars": self.vars, "line": self.line, "field": self.field })
    }

    pub fn of(v: &Value) -> Self {
        Reason { code: v["code"].as_str().unwrap_or_default().into(), vars: v["vars"].clone(), line: v["line"].as_i64(), field: v["field"].as_str().map(String::from) }
    }
}

pub fn reasons(text: &str) -> Vec<Reason> {
    serde_json::from_str::<Vec<Value>>(text).unwrap_or_default().iter().map(Reason::of).collect()
}

pub fn reasons_text(all: &[Reason]) -> String {
    Value::Array(all.iter().map(Reason::json).collect()).to_string()
}

pub type Marks = BTreeMap<String, String>;
/// The `rev` in which each field changed last.
pub type Revs = BTreeMap<String, i64>;

pub fn marks(text: &str) -> Marks {
    let m: Map<String, Value> = serde_json::from_str(text).unwrap_or_default();
    m.into_iter().filter_map(|(k, v)| Some((k, v.as_str()?.to_string()))).collect()
}

pub fn revs(text: &str) -> Revs {
    let m: Map<String, Value> = serde_json::from_str(text).unwrap_or_default();
    m.into_iter().filter_map(|(k, v)| Some((k, v.as_i64()?))).collect()
}

pub fn list(text: &str) -> Vec<String> {
    serde_json::from_str::<Vec<Value>>(text).unwrap_or_default().iter().filter_map(|v| v.as_str().map(String::from)).collect()
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub id: i64,
    pub text: String,
    pub part_no: String,
    pub qty: Option<Dec>,
    pub unit: String,
    pub price: Option<Dec>,
    pub discount: Option<i64>,
    pub amount: Option<i64>,
    pub order_line: Option<i64>,
    pub hand: bool,
    pub ship: String,
    pub voyage: String,
    pub kind: String,
    pub origin: String,
    pub unsure: Vec<String>,
    pub maybe_line: Option<i64>,
    pub maybe_why: String,
    pub maybe_kind: String,
}

/// price × quantity − discount, in the smallest unit.
pub fn product(price: Option<Dec>, qty: Option<Dec>, discount: Option<i64>, currency: &str) -> Option<i64> {
    let whole = price?.mul(qty?)?.minor(num::digits(currency))?;
    i64::try_from(whole.checked_sub(discount.unwrap_or(0).into())?).ok()
}

impl Line {
    /// The amount that is written, else what the price and the quantity give.
    pub fn net(&self, currency: &str) -> Option<i64> {
        self.amount.or_else(|| product(self.price, self.qty, self.discount, currency))
    }

    /// Taken off what was billed when the line gives money back.
    pub fn signed_qty(&self, currency: &str) -> Option<Dec> {
        self.qty.map(|q| if self.net(currency).is_some_and(|n| n < 0) { q.abs().neg() } else { q })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Invoice {
    pub id: i64,
    pub number: String,
    pub supplier_id: Option<i64>,
    pub supplier: String,
    pub order_no: String,
    pub order_id: Option<i64>,
    pub order_hand: bool,
    pub mode: String,
    pub bill_to: String,
    pub issued: Option<String>,
    pub received: String,
    pub due: Option<String>,
    pub terms: String,
    pub currency: String,
    pub rate: Option<Dec>,
    pub rate_date: Option<String>,
    pub subtotal: Option<i64>,
    pub tax: Option<i64>,
    pub total: Option<i64>,
    pub ship: String,
    pub voyage: String,
    pub account: String,
    pub deliver_to: String,
    pub note: String,
    pub state: String,
    pub opinion: String,
    pub decided_at: Option<i64>,
    pub decided_result: Option<String>,
    pub account_ok: String,
    pub account_how: String,
    pub account_at: Option<i64>,
    pub reading: String,
    pub read_error: String,
    pub read_by: String,
    pub read_lines: String,
    pub read_n: i64,
    pub read_ai: bool,
    pub origin: Marks,
    pub touched: Vec<String>,
    pub unsure: Vec<String>,
    pub notes: Vec<Reason>,
    pub result: String,
    pub reasons: Vec<Reason>,
    pub sample: bool,
    pub at: i64,
    pub revs: Revs,
    pub rev: i64,
    pub lines: Vec<Line>,
}

impl Invoice {
    pub fn new(sample: bool, today: &str) -> Self {
        Invoice { mode: "order".into(), state: "new".into(), result: "none".into(), read_lines: "replace".into(), received: today.into(), sample, at: plugin_kit::now_ms(), ..Self::default() }
    }

    pub fn decided(&self) -> bool {
        matches!(self.state.as_str(), "approved" | "rejected")
    }

    pub fn is_reading(&self) -> bool {
        matches!(self.reading.as_str(), "waiting" | "reading")
    }

    /// What one unit of its currency is in the base currency.
    pub fn rate_into(&self, base: &str) -> Option<Dec> {
        if self.currency.is_empty() { None } else if self.currency == base { Some(Dec::int(1)) } else { self.rate }
    }

    pub fn line_sum(&self) -> Option<i64> {
        if self.lines.is_empty() {
            return None;
        }
        self.lines.iter().try_fold(0i64, |sum, l| sum.checked_add(l.net(&self.currency)?))
    }

    pub fn sub_or_sum(&self) -> Option<i64> {
        self.subtotal.or_else(|| self.line_sum())
    }

    pub fn ship_of(&self, l: &Line) -> String {
        if l.ship.is_empty() { self.ship.clone() } else { l.ship.clone() }
    }

    pub fn voyage_of(&self, l: &Line) -> String {
        if l.voyage.is_empty() { self.voyage.clone() } else { l.voyage.clone() }
    }
}

fn dec(r: &Row, at: &str) -> plugin_kit::rusqlite::Result<Option<Dec>> {
    Ok(r.get::<_, Option<String>>(at)?.and_then(|t| Dec::of(&t)))
}

fn text(d: Option<Dec>) -> Option<String> {
    d.map(|d| d.to_string())
}

fn json_text<T: IntoIterator<Item = (String, V)>, V: Into<Value>>(m: T) -> String {
    Value::Object(m.into_iter().map(|(k, v)| (k, v.into())).collect()).to_string()
}

fn invoice_row(r: &Row) -> plugin_kit::rusqlite::Result<Invoice> {
    let s = |k: &str| r.get::<_, String>(k);
    Ok(Invoice {
        id: r.get("id")?, number: s("number")?, supplier_id: r.get("supplier_id")?, supplier: r.get::<_, Option<String>>("supplier")?.unwrap_or_default(),
        order_no: s("order_no")?, order_id: r.get("order_id")?, order_hand: r.get("order_hand")?, mode: s("mode")?, bill_to: s("bill_to")?,
        issued: r.get("issued")?, received: s("received")?, due: r.get("due")?, terms: s("terms")?, currency: s("currency")?, rate: dec(r, "rate")?,
        rate_date: r.get("rate_date")?, subtotal: r.get("subtotal")?, tax: r.get("tax")?, total: r.get("total")?, ship: s("ship")?, voyage: s("voyage")?,
        account: s("account")?, deliver_to: s("deliver_to")?, note: s("note")?, state: s("state")?, opinion: s("opinion")?, decided_at: r.get("decided_at")?,
        decided_result: r.get("decided_result")?, account_ok: s("account_ok")?, account_how: s("account_how")?, account_at: r.get("account_at")?,
        reading: s("reading")?, read_error: s("read_error")?, read_by: s("read_by")?, read_lines: s("read_lines")?, read_n: r.get("read_n")?, read_ai: r.get("read_ai")?,
        origin: marks(&s("origin")?), touched: list(&s("touched")?), unsure: list(&s("unsure")?), notes: reasons(&s("notes")?), result: s("result")?,
        reasons: reasons(&s("reasons")?), sample: r.get("sample")?, at: r.get("at")?, revs: revs(&s("revs")?), rev: r.get("rev")?, lines: vec![],
    })
}

fn line_row(r: &Row) -> plugin_kit::rusqlite::Result<Line> {
    let s = |k: &str| r.get::<_, String>(k);
    Ok(Line {
        id: r.get("id")?, text: s("text")?, part_no: s("part_no")?, qty: dec(r, "qty")?, unit: s("unit")?, price: dec(r, "price")?, discount: r.get("discount")?,
        amount: r.get("amount")?, order_line: r.get("order_line_id")?, hand: r.get("hand")?, ship: s("ship")?, voyage: s("voyage")?, kind: s("kind")?,
        origin: s("origin")?, unsure: list(&s("unsure")?), maybe_line: r.get("maybe_line")?, maybe_why: s("maybe_why")?, maybe_kind: s("maybe_kind")?,
    })
}

pub fn lines(c: &Connection, invoice: i64) -> Out<Vec<Line>> {
    Ok(all(c, "SELECT * FROM invoice_lines WHERE invoice_id = ?1 ORDER BY n, id", [invoice], line_row)?)
}

pub fn find(c: &Connection, id: i64) -> Out<Option<Invoice>> {
    let sql = "SELECT i.*, s.name AS supplier FROM invoices i LEFT JOIN suppliers s ON s.id = i.supplier_id WHERE i.id = ?1";
    let Some(mut v) = one(c, sql, [id], invoice_row)? else { return Ok(None) };
    v.lines = lines(c, id)?;
    Ok(Some(v))
}

pub fn get(c: &Connection, id: i64) -> Out<Invoice> {
    find(c, id)?.ok_or_else(|| user("error.not_there"))
}

/// Writes every field and every line. New ones get their id.
pub fn put(c: &Connection, v: &mut Invoice) -> Out<()> {
    if v.id == 0 {
        c.execute("INSERT INTO invoices (received, at) VALUES (?1, ?2)", params![v.received, v.at])?;
        v.id = c.last_insert_rowid();
    }
    c.prepare_cached(
        "UPDATE invoices SET number = ?2, number_key = ?3, supplier_id = ?4, order_no = ?5, order_id = ?6, order_hand = ?7, mode = ?8, bill_to = ?9, issued = ?10,
         received = ?11, due = ?12, terms = ?13, currency = ?14, rate = ?15, rate_date = ?16, subtotal = ?17, tax = ?18, total = ?19, ship = ?20, voyage = ?21,
         account = ?22, deliver_to = ?23, note = ?24, state = ?25, opinion = ?26, decided_at = ?27, decided_result = ?28, account_ok = ?29, account_how = ?30,
         account_at = ?31, reading = ?32, read_error = ?33, read_by = ?34, read_lines = ?35, read_n = ?36, read_ai = ?37, origin = ?38, touched = ?39, unsure = ?40,
         notes = ?41, sample = ?42, at = ?43, revs = ?44, rev = ?45 WHERE id = ?1",
    )?
    .execute(params![
        v.id, v.number, words::number_key(&v.number), v.supplier_id, v.order_no, v.order_id, v.order_hand, v.mode, v.bill_to, v.issued,
        v.received, v.due, v.terms, v.currency, text(v.rate), v.rate_date, v.subtotal, v.tax, v.total, v.ship, v.voyage,
        v.account, v.deliver_to, v.note, v.state, v.opinion, v.decided_at, v.decided_result, v.account_ok, v.account_how,
        v.account_at, v.reading, v.read_error, v.read_by, v.read_lines, v.read_n, v.read_ai, json_text(v.origin.clone()), json!(v.touched).to_string(), json!(v.unsure).to_string(),
        reasons_text(&v.notes), v.sample, v.at, json_text(v.revs.clone()), v.rev
    ])?;
    let keep: Vec<i64> = v.lines.iter().map(|l| l.id).filter(|id| *id > 0).collect();
    c.prepare_cached("DELETE FROM invoice_lines WHERE invoice_id = ?1 AND id NOT IN (SELECT value FROM json_each(?2))")?.execute(params![v.id, json!(keep).to_string()])?;
    for (n, l) in v.lines.iter_mut().enumerate() {
        if l.id <= 0 {
            c.prepare_cached("INSERT INTO invoice_lines (invoice_id, n) VALUES (?1, ?2)")?.execute(params![v.id, n as i64 + 1])?;
            l.id = c.last_insert_rowid();
        }
        c.prepare_cached(
            "UPDATE invoice_lines SET n = ?2, text = ?3, part_no = ?4, qty = ?5, unit = ?6, price = ?7, discount = ?8, amount = ?9, order_line_id = ?10, hand = ?11,
             ship = ?12, voyage = ?13, kind = ?14, origin = ?15, unsure = ?16, maybe_line = ?17, maybe_why = ?18, maybe_kind = ?19 WHERE id = ?1",
        )?
        .execute(params![
            l.id, n as i64 + 1, l.text, l.part_no, text(l.qty), l.unit, text(l.price), l.discount, l.amount, l.order_line, l.hand,
            l.ship, l.voyage, l.kind, l.origin, json!(l.unsure).to_string(), l.maybe_line, l.maybe_why, l.maybe_kind
        ])?;
    }
    Ok(())
}

#[derive(Clone, Debug, Default)]
pub struct OrderLine {
    pub id: i64,
    pub text: String,
    pub part_no: String,
    pub qty: Option<Dec>,
    pub unit: String,
    pub price: Option<Dec>,
    pub amount: Option<i64>,
    pub received: Option<Dec>,
}

impl OrderLine {
    pub fn net(&self, currency: &str) -> Option<i64> {
        self.amount.or_else(|| product(self.price, self.qty, None, currency))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub supplier_id: Option<i64>,
    pub supplier: String,
    pub ship: String,
    pub currency: String,
    pub subtotal: Option<i64>,
    pub tax: Option<i64>,
    pub total: Option<i64>,
    pub note: String,
    pub sample: bool,
    pub at: i64,
    pub revs: Revs,
    pub rev: i64,
    pub lines: Vec<OrderLine>,
}

impl Order {
    pub fn line_sum(&self) -> Option<i64> {
        if self.lines.is_empty() {
            return None;
        }
        self.lines.iter().try_fold(0i64, |sum, l| sum.checked_add(l.net(&self.currency)?))
    }

    pub fn sub_or_sum(&self) -> Option<i64> {
        self.subtotal.or_else(|| self.line_sum())
    }

    pub fn total_or_sum(&self) -> Option<i64> {
        self.total.or_else(|| self.sub_or_sum()?.checked_add(self.tax.unwrap_or(0)))
    }

    pub fn line(&self, id: i64) -> Option<&OrderLine> {
        self.lines.iter().find(|l| l.id == id)
    }
}

pub fn order(c: &Connection, id: i64) -> Out<Option<Order>> {
    let sql = "SELECT o.*, s.name AS supplier FROM orders o LEFT JOIN suppliers s ON s.id = o.supplier_id WHERE o.id = ?1";
    let row = |r: &Row| {
        Ok(Order {
            id: r.get("id")?, number: r.get("number")?, supplier_id: r.get("supplier_id")?, supplier: r.get::<_, Option<String>>("supplier")?.unwrap_or_default(), ship: r.get("ship")?,
            currency: r.get("currency")?, subtotal: r.get("subtotal")?, tax: r.get("tax")?, total: r.get("total")?, note: r.get("note")?, sample: r.get("sample")?, at: r.get("at")?,
            revs: revs(&r.get::<_, String>("revs")?), rev: r.get("rev")?, lines: vec![],
        })
    };
    let Some(mut o) = one(c, sql, [id], row)? else { return Ok(None) };
    o.lines = all(c, "SELECT * FROM order_lines WHERE order_id = ?1 ORDER BY n, id", [id], |r| {
        Ok(OrderLine { id: r.get("id")?, text: r.get("text")?, part_no: r.get("part_no")?, qty: dec(r, "qty")?, unit: r.get("unit")?, price: dec(r, "price")?, amount: r.get("amount")?, received: dec(r, "received")? })
    })?;
    Ok(Some(o))
}

pub fn put_order(c: &Connection, o: &mut Order) -> Out<()> {
    if o.id == 0 {
        c.execute("INSERT INTO orders (number, number_key, at) VALUES ('', '', ?1)", [o.at])?;
        o.id = c.last_insert_rowid();
    }
    c.execute(
        "UPDATE orders SET number = ?2, number_key = ?3, supplier_id = ?4, ship = ?5, currency = ?6, subtotal = ?7, tax = ?8, total = ?9, note = ?10, sample = ?11, revs = ?12, rev = ?13 WHERE id = ?1",
        params![o.id, o.number, words::number_key(&o.number), o.supplier_id, o.ship, o.currency, o.subtotal, o.tax, o.total, o.note, o.sample, json_text(o.revs.clone()), o.rev],
    )?;
    let keep: Vec<i64> = o.lines.iter().map(|l| l.id).filter(|id| *id > 0).collect();
    c.execute("DELETE FROM order_lines WHERE order_id = ?1 AND id NOT IN (SELECT value FROM json_each(?2))", params![o.id, json!(keep).to_string()])?;
    for (n, l) in o.lines.iter_mut().enumerate() {
        if l.id <= 0 {
            c.execute("INSERT INTO order_lines (order_id, n) VALUES (?1, ?2)", params![o.id, n as i64 + 1])?;
            l.id = c.last_insert_rowid();
        }
        c.execute(
            "UPDATE order_lines SET n = ?2, text = ?3, part_no = ?4, qty = ?5, unit = ?6, price = ?7, amount = ?8, received = ?9 WHERE id = ?1",
            params![l.id, n as i64 + 1, l.text, l.part_no, text(l.qty), l.unit, text(l.price), l.amount, text(l.received)],
        )?;
    }
    Ok(())
}

#[derive(Clone, Debug, Default)]
pub struct Cost {
    pub id: i64,
    pub ship: String,
    pub voyage: String,
    pub kind: String,
    pub first: i64,
    pub revised: Option<i64>,
    pub before: i64,
    pub note: String,
    pub sample: bool,
    pub revs: Revs,
    pub rev: i64,
}

impl Cost {
    /// What it is expected to come to.
    pub fn now(&self) -> i64 {
        self.revised.unwrap_or(self.first)
    }
}

pub fn costs(c: &Connection, sample: Option<bool>) -> Out<Vec<Cost>> {
    Ok(all(c, "SELECT * FROM costs WHERE ?1 IS NULL OR sample = ?1 ORDER BY id", [sample], |r| {
        Ok(Cost {
            id: r.get("id")?, ship: r.get("ship")?, voyage: r.get("voyage")?, kind: r.get("kind")?, first: r.get("first")?, revised: r.get("revised")?, before: r.get("before")?,
            note: r.get("note")?, sample: r.get("sample")?, revs: revs(&r.get::<_, String>("revs")?), rev: r.get("rev")?,
        })
    })?)
}

pub fn revs_text(r: &Revs) -> String {
    json_text(r.clone())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub price: Dec,
    /// percent | money | both
    pub how: String,
    pub percent: Dec,
    /// In the base currency.
    pub money: i64,
    pub base: String,
    /// Whether AI reads. `None`: nobody was asked yet.
    pub ai: Option<bool>,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { price: Dec::ZERO, how: "percent".into(), percent: Dec::ZERO, money: 0, base: "USD".into(), ai: None }
    }
}

/// Tables whose rows a person may change in two places at once. `rev` of a save is held against the last change of each field.
pub fn crossed(revs: &Revs, field: &str, opened: i64) -> bool {
    revs.get(field).is_some_and(|r| *r > opened)
}
