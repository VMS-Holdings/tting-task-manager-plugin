//! A made-up company with its customers, documents and payments, so that everything can be tried before anything is typed.
use crate::money::{self, digits};
use crate::store::{self, begin, change, currency, exists, is_sample_on, join, pref, put_pref};
use crate::{dates, docs, pays, people, recurring};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env, db};

/// Where the made-up company is kept while the sample is on.
pub const COMPANY: &str = "sample_company";
const TEXTS: &str = "sample_texts";
/// The next numbers from before the sample, to go back to.
pub const NUMBERS: &str = "sample_numbers";

pub fn load(app: &App, a: &Value) -> Rpc {
    change(app, a, load_in)
}

pub fn clear(app: &App, a: &Value) -> Rpc {
    change(app, a, clear_in)
}

/// Prices are written in won and become about as much in another currency, as round numbers.
fn price(won: i64, code: &str) -> String {
    let (times, by) = match code {
        "KRW" => (1, 1),
        "JPY" => (1, 10),
        "CNY" | "BRL" | "PLN" | "MYR" | "PEN" | "AED" | "HKD" => (5, 1000),
        "MXN" | "THB" | "PHP" | "TWD" | "SEK" => (20, 1000),
        "INR" => (60, 1000),
        "CLP" | "ARS" => (1, 1),
        "COP" => (3, 1),
        "IDR" | "VND" => (15, 1),
        _ => (1, 1000),
    };
    money::text(money::ratio(i128::from(won) * times * 10i128.pow(digits(code)), by, money::Rounding::Half), digits(code))
}

/// Customers of the sample, by their place in the locale files.
#[derive(Clone, Copy)]
enum Who {
    Studio,
    Freight,
    Architect,
    Academy,
    Cafe,
}
use Who::{Academy, Architect, Cafe, Freight, Studio};
const CUSTOMERS: [(&str, &str); 5] = [("studio", "15"), ("freight", "15"), ("architect", "30"), ("academy", "30"), ("cafe", "30")];

#[derive(Clone, Copy)]
enum What {
    Desk,
    Chair,
    Drawer,
    Shelf,
    Table,
    Panel,
    Stand,
    Setup,
}
use What::{Chair, Desk, Drawer, Panel, Setup, Shelf, Stand, Table};
const ITEMS: [(&str, i64); 8] = [("desk", 450_000), ("chair", 180_000), ("drawer", 120_000), ("shelf", 200_000), ("table", 600_000), ("panel", 100_000), ("stand", 36_000), ("setup", 60_000)];

struct Maker<'a> {
    c: &'a Connection,
    env: &'a Env,
    today: chrono::NaiveDate,
    code: String,
    customers: Vec<i64>,
    items: Vec<i64>,
}

impl Maker<'_> {
    fn t(&self, key: &str) -> String {
        store::t(self.env, &format!("sample.{key}"), &[])
    }

    fn day(&self, plus: i64) -> String {
        dates::text(dates::plus(self.today, plus))
    }

    /// Saves with the same rules as the screen, and marks what was made.
    fn saved(&self, table: &str, out: &Value) -> Out<i64> {
        let id = out["id"].as_i64().filter(|_| out["ok"] == json!(true)).ok_or_else(|| {
            eprintln!("sample: {out}");
            user("error.failed")
        })?;
        self.c.execute(&format!("UPDATE {table} SET sample = 1 WHERE id = ?1"), [id])?;
        Ok(id)
    }

    /// The history says when things happened in the story, not when it was put in.
    fn date_history(&self) -> Out<()> {
        let at = |day: &str| format!("min(at, strftime('%s', {day}) * 1000)");
        let made = "SELECT date FROM docs d WHERE d.id = owner_id";
        self.c.execute(&format!("UPDATE comments SET at = {} WHERE owner = 'doc' AND json_extract(data, '$.payment') IS NULL", at(&format!("coalesce((SELECT lost_date FROM docs d WHERE d.id = owner_id AND json_extract(data, '$.what') = 'lost'), ({made}))"))), [])?;
        self.c.execute(&format!("UPDATE comments SET at = {} WHERE owner = 'doc' AND json_extract(data, '$.payment') IS NOT NULL", at("(SELECT date FROM payments p WHERE p.id = json_extract(data, '$.payment'))")), [])?;
        self.c.execute(&format!("UPDATE comments SET at = {} WHERE owner = 'payment'", at("(SELECT date FROM payments p WHERE p.id = owner_id)")), [])?;
        self.c.execute(&format!("UPDATE comments SET at = {} WHERE owner = 'customer'", at("(SELECT min(date) FROM docs)")), [])?;
        self.c.execute("UPDATE docs SET sent_at = min(sent_at, strftime('%s', date) * 1000) WHERE sent_at IS NOT NULL", [])?;
        Ok(())
    }

    fn lines(&self, lines: &[(What, i64)]) -> Rpc {
        let items: Vec<Value> = lines.iter().map(|(what, qty)| json!({ "id": self.items[*what as usize], "qty": qty.to_string() })).collect();
        Ok(docs::pick_in(self.c, self.env, &json!({ "items": items }))?["lines"].take())
    }

    fn doc(&self, kind: &str, who: Who, date: i64, due: Option<i64>, lines: &[(What, i64)], more: Value) -> Out<i64> {
        let mut doc = docs::blank_in(self.c, self.env, &json!({ "kind": kind, "customer": self.customers[who as usize] }))?;
        doc["date"] = json!(self.day(date));
        doc["due"] = json!(due.map_or(String::new(), |d| self.day(d)));
        if kind == "invoice" {
            doc["terms"] = json!("own");
        }
        doc["lines"] = self.lines(lines)?;
        join(&mut doc, more);
        self.saved("docs", &docs::save_in(self.c, self.env, &json!({ "doc": doc }))?)
    }

    fn set(&self, id: i64, to: &str, reason: &str) -> Out<()> {
        docs::status_in(self.c, self.env, &json!({ "ids": [id], "to": to, "reason": reason }))?;
        Ok(())
    }

    fn sent(&self, who: Who, date: i64, due: i64, lines: &[(What, i64)], more: Value) -> Out<i64> {
        let id = self.doc("invoice", who, date, Some(due), lines, more)?;
        self.set(id, "sent", "")?;
        Ok(id)
    }

    fn total(&self, id: i64) -> Out<i64> {
        Ok(db::count(self.c, "SELECT total - paid FROM docs WHERE id = ?1", [id])?)
    }

    /// `amount`: in the smallest unit. None is all that is still to come.
    fn pay(&self, who: Who, date: i64, invoice: Option<i64>, amount: Option<i64>) -> Out<i64> {
        let amount = match (amount, invoice) {
            (Some(n), _) => n,
            (None, Some(id)) => self.total(id)?,
            (None, None) => 0,
        };
        let text = money::text(amount, digits(&self.code));
        let allocs = invoice.map_or_else(|| json!({}), |id| json!({ id.to_string(): text }));
        let payment = json!({ "customer": self.customers[who as usize], "amount": text, "date": self.day(date), "payer": self.t(&format!("customer.{}.payer", CUSTOMERS[who as usize].0)), "number": "", "number_auto": true, "allocs": allocs });
        self.saved("payments", &pays::save_in(self.c, self.env, &json!({ "payment": payment }))?)
    }

    fn won(&self, n: i64) -> Out<i64> {
        money::parse(&price(n, &self.code), digits(&self.code))
    }

    fn people(&mut self) -> Out<()> {
        for (key, terms) in CUSTOMERS {
            let t = |part: &str| self.t(&format!("customer.{key}.{part}"));
            let (name, contact) = (t("name"), t("contact"));
            let customer = json!({ "kind": "company", "company": name, "display": name, "email": format!("{key}@example.com"), "phone": self.t("phone"), "bill_to": t("address"), "ship_same": true, "terms": terms,
                "contacts": [{ "name": contact, "email": format!("{key}@example.com"), "phone": "" }], "payers": [t("payer")] });
            let id = self.saved("customers", &people::customer_in(self.c, self.env, &json!({ "customer": customer }))?)?;
            self.customers.push(id);
        }
        let tax: Option<i64> = db::one(self.c, "SELECT id FROM taxes WHERE hidden = 0 ORDER BY id LIMIT 1", [], |r| r.get(0))?;
        for (n, (key, won)) in ITEMS.iter().enumerate() {
            let t = |part: &str| self.t(&format!("item.{key}.{part}"));
            let item = json!({ "kind": if *key == "setup" { "service" } else { "goods" }, "name": t("name"), "detail": t("detail"), "unit": self.t(if *key == "setup" { "unit_time" } else { "unit" }), "sku": format!("F-{:03}", n + 1), "price": price(*won, &self.code), "tax": tax });
            let id = self.saved("items", &people::item_in(self.c, self.env, &json!({ "item": item }))?)?;
            self.items.push(id);
        }
        Ok(())
    }

    fn quotes(&self) -> Out<i64> {
        self.set(self.doc("quote", Academy, -46, Some(-16), &[(Panel, 6), (Setup, 1)], json!({}))?, "sent", "")?;
        self.set(self.doc("quote", Cafe, -34, Some(-4), &[(Table, 2), (Chair, 8)], json!({}))?, "declined", "")?;
        let taken = self.doc("quote", Architect, -14, Some(1), &[(Desk, 8), (Chair, 8), (Setup, 6)], json!({}))?;
        self.set(taken, "accepted", "")?;
        self.set(self.doc("quote", Studio, -12, Some(18), &[(Table, 4)], json!({}))?, "accepted", "")?;
        self.set(self.doc("quote", Freight, -9, Some(5), &[(Shelf, 6), (Stand, 10)], json!({}))?, "sent", "")?;
        self.doc("quote", Architect, 0, Some(15), &[(Desk, 2), (Drawer, 2)], json!({}))?;
        Ok(taken)
    }

    fn deliveries(&self) -> Out<i64> {
        self.set(self.doc("delivery", Cafe, -36, None, &[(Desk, 1)], json!({}))?, "void", &self.t("void"))?;
        let billed = self.doc("delivery", Freight, -29, None, &[(Desk, 8), (Drawer, 5)], json!({}))?;
        self.set(billed, "issued", "")?;
        self.set(self.doc("delivery", Academy, -6, None, &[(Shelf, 5), (Panel, 5), (Setup, 1)], json!({}))?, "issued", "")?;
        self.doc("delivery", Studio, -1, None, &[(Stand, 12)], json!({}))?;
        Ok(billed)
    }

    /// Gives what the bank lines of the sample are about: the invoice that is late, the one paid in part, and the late one of the café.
    fn invoices(&self, quote: i64, delivery: i64) -> Out<(i64, i64, i64)> {
        let first = self.sent(Freight, -95, -80, &[(Chair, 10)], json!({}))?;
        self.pay(Freight, -75, Some(first), None)?;
        let second = self.sent(Freight, -70, -55, &[(Drawer, 10)], json!({}))?;
        self.pay(Freight, -50, Some(second), None)?;
        let void = self.doc("invoice", Cafe, -62, Some(-32), &[(Desk, 1)], json!({}))?;
        self.set(void, "void", &self.t("void"))?;
        let third = self.sent(Freight, -56, -41, &[(Shelf, 10), (Panel, 1)], json!({}))?;
        self.pay(Freight, -33, Some(third), None)?;
        let lost = self.sent(Academy, -52, -22, &[(Panel, 9)], json!({}))?;
        self.pay(Academy, -20, Some(lost), Some(self.won(700_000)?))?;
        docs::lose_in(self.c, self.env, &json!({ "id": lost, "date": self.day(-5), "reason": self.t("lost") }))?;
        let cafe = self.sent(Cafe, -37, -7, &[(Chair, 4), (Setup, 1)], json!({}))?;
        let late = self.sent(Freight, -29, -14, &[(Desk, 8), (Drawer, 5)], json!({ "order_no": "PO-0977", "from": [delivery] }))?;
        let part = self.sent(Architect, -9, 21, &[(Desk, 8), (Chair, 8), (Setup, 6)], json!({ "order_no": "PO-1182", "from": [quote] }))?;
        self.pay(Architect, -3, Some(part), Some(self.won(3_000_000)?))?;
        self.pay(Architect, -2, None, Some(self.won(417_403)?))?;
        self.sent(Freight, -3, 0, &[(Desk, 4), (Shelf, 5)], json!({}))?;
        self.doc("invoice", Studio, -2, Some(28), &[(Table, 2), (Setup, 2)], json!({}))?;
        Ok((late, part, cafe))
    }

    fn again(&self) -> Out<()> {
        let doc = json!({ "terms": "15", "lines": self.lines(&[(Setup, 1)])? });
        let given = json!({ "name": self.t("recurring"), "customer": self.customers[Academy as usize], "every": "1", "unit": "month", "start": self.day(5), "until": null, "then_do": "draft", "doc": doc });
        self.saved("recurring", &recurring::save_in(self.c, self.env, &json!({ "recurring": given }))?)?;
        Ok(())
    }

    /// The request and the bank lines a person can try to read. The amounts are those of the invoices above.
    fn texts(&self, (late, part, cafe): (i64, i64, i64)) -> Rpc {
        let said = |n: i64| money::amount(n, &self.code, &self.env.lang);
        let deadline = dates::plus(self.today, 15);
        use chrono::Datelike;
        let day = store::t(self.env, "sample.day", &[("m", deadline.month().to_string()), ("d", deadline.day().to_string())]);
        let vars: Vec<(&str, String)> = vec![
            ("today", self.day(0)), ("yesterday", self.day(-1)), ("before", self.day(-2)), ("recorded", self.day(-3)), ("late", said(self.total(late)?)), ("part", said(self.total(part)?)), ("cafe", said(self.won(800_000)?.min(self.total(cafe)?))),
            ("unknown", said(self.won(500_000)?)), ("paid", said(self.won(3_000_000)?)), ("rent", said(self.won(1_200_000)?)), ("phone", said(self.won(38_000)?)), ("day", day),
        ];
        Ok(json!({ "request": store::t(self.env, "sample.request", &vars), "bank": store::t(self.env, "sample.bank", &vars) }))
    }
}

pub fn load_in(c: &Connection, env: &Env, _a: &Value) -> Rpc {
    begin(c, env, None)?;
    if exists(c, "docs", &[])? || exists(c, "payments", &[])? || exists(c, "recurring", &[])? || is_sample_on(c)? {
        return Err(user("error.sample_used"));
    }
    let next: Vec<(String, i64)> = db::all(c, "SELECT kind, next FROM numbers", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    put_pref(c, NUMBERS, &json!(next))?;
    // The sample is written with the usual rules, whatever the company set for its own documents.
    let own = ["discount", "round", "fields", "defaults"].map(|key| pref(c, key).map(|v| (key, v)));
    c.execute("DELETE FROM prefs WHERE key IN ('discount', 'round', 'fields', 'defaults')", [])?;
    let mut m = Maker { c, env, today: dates::today(), code: currency(c)?.0, customers: vec![], items: vec![] };
    m.people()?;
    let quote = m.quotes()?;
    let delivery = m.deliveries()?;
    let named = m.invoices(quote, delivery)?;
    m.again()?;
    m.date_history()?;
    put_pref(c, TEXTS, &m.texts(named)?)?;
    let mut company = json!({ "phone": m.t("phone"), "email": "hello@example.com" });
    for key in ["name", "tax_no", "owner", "address", "bank"] {
        company[key] = json!(m.t(&format!("company.{key}")));
    }
    put_pref(c, COMPANY, &company)?;
    for kept in own {
        if let (key, Some(value)) = kept? {
            put_pref(c, key, &value)?;
        }
    }
    c.execute("DELETE FROM undo", [])?;
    db::bump(c)?;
    Ok(json!({}))
}

/// The person set the next number of `kind` while the sample was on: it stays when the sample goes.
pub fn keep_number(c: &Connection, kind: &str) -> Out<()> {
    if let Some(Value::Array(mut before)) = pref(c, NUMBERS)? {
        before.retain(|one| one[0] != kind);
        put_pref(c, NUMBERS, &Value::Array(before))?;
    }
    Ok(())
}

/// Takes the sample away. What the person's own documents and payments use stays and becomes theirs.
pub fn clear_in(c: &Connection, env: &Env, _a: &Value) -> Rpc {
    let ids = |sql: &str| db::all(c, sql, [], |r| r.get::<_, i64>(0));
    c.execute("DELETE FROM used_numbers WHERE kind = 'payment' AND number IN (SELECT number FROM payments WHERE sample = 1)", [])?;
    pays::remove(c, env, &ids("SELECT id FROM payments WHERE sample = 1")?)?;
    let mut kept = c.execute("UPDATE docs SET sample = 0 WHERE sample = 1 AND EXISTS (SELECT 1 FROM allocations a WHERE a.invoice_id = docs.id)", [])?;
    for id in ids("SELECT id FROM recurring WHERE sample = 1")? {
        recurring::remove(c, id)?;
    }
    for id in ids("SELECT id FROM docs WHERE sample = 1")? {
        c.execute("DELETE FROM used_numbers WHERE (kind, number) IN (SELECT kind, number FROM docs WHERE id = ?1)", [id])?;
        c.execute("DELETE FROM mails WHERE doc_id = ?1", [id])?;
        docs::remove(c, env, id)?;
    }
    for id in ids("SELECT id FROM customers WHERE sample = 1")? {
        if people::customer_used(c, id)? {
            kept += c.execute("UPDATE customers SET sample = 0 WHERE id = ?1", [id])?;
        } else {
            people::customer_remove(c, env, id)?;
        }
    }
    for id in ids("SELECT id FROM items WHERE sample = 1")? {
        if people::item_used(c, id)? || exists(c, "price_list_items WHERE item_id = ?1", &[id.into()])? {
            kept += c.execute("UPDATE items SET sample = 0 WHERE id = ?1", [id])?;
        } else {
            c.execute("DELETE FROM items WHERE id = ?1", [id])?;
        }
    }
    let before = pref(c, NUMBERS)?.unwrap_or(Value::Null);
    for one in before.as_array().into_iter().flatten() {
        let kind = one[0].as_str().unwrap_or_default();
        let own = if kind == "payment" { exists(c, "payments", &[])? } else { exists(c, "docs WHERE kind = ?1", &[kind.to_string().into()])? };
        if !own {
            c.execute("DELETE FROM used_numbers WHERE kind = ?1", [kind])?;
            c.execute("UPDATE numbers SET next = ?2 WHERE kind = ?1", (kind, one[1].as_i64()))?;
        }
    }
    c.execute("DELETE FROM prefs WHERE key IN (?1, ?2, ?3)", (COMPANY, TEXTS, NUMBERS))?;
    c.execute("DELETE FROM undo", [])?;
    db::bump(c)?;
    Ok(json!({ "kept": kept }))
}
