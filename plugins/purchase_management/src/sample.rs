//! A made-up coffee shop, so that every screen has something to show. It goes the way a person goes, step by step on days that are
//! over, so that its numbers fit each other. Clearing takes all of it and nothing else.
use crate::app::run;
use crate::cx::{Cx, meta, put_meta};
use crate::{calc, dates};
use chrono::NaiveDate;
use plugin_kit::db::{self, bump, count};
use plugin_kit::rpc::{Out, Rpc, not_found, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::now_ms;

const VENDORS: [&str; 4] = ["days:30", "days:30", "days:10", "next_month_end"];

struct Item {
    code: &'static str,
    vendor: usize,
    category: &'static str,
    unit: &'static str,
    /// In won. Other currencies get an amount of the same size.
    price: f64,
    lead: i64,
    /// Thousandths: what is left today, and what goes out every third day.
    left: i64,
    used: i64,
}

#[expect(clippy::too_many_arguments, reason = "a row of the table below")]
const fn item(code: &'static str, vendor: usize, category: &'static str, unit: &'static str, price: f64, lead: i64, left: i64, used: i64) -> Item {
    Item { code, vendor, category, unit, price, lead, left, used }
}

const ITEMS: [Item; 12] = [
    item("BEAN-01", 0, "beans", "kg", 24_000.0, 4, 12_000, 4_500),
    item("BEAN-02", 0, "beans", "kg", 28_000.0, 4, 5_000, 2_000),
    item("BEAN-03", 0, "beans", "kg", 31_000.0, 4, 5_000, 400),
    item("MILK-01", 1, "milk", "ea", 3_450.0, 2, 48_000, 8_000),
    item("MILK-02", 1, "milk", "ea", 4_200.0, 2, 20_000, 2_000),
    item("MILK-03", 1, "milk", "ea", 9_800.0, 2, 6_000, 1_000),
    item("CUP-12", 2, "pack", "ea", 110.0, 8, 400_000, 50_000),
    item("CUP-20", 2, "pack", "ea", 60.0, 8, 900_000, 45_000),
    item("CUP-31", 2, "pack", "bag", 2_200.0, 8, 9_000, 1_000),
    item("CUP-40", 2, "pack", "ea", 80.0, 8, 700_000, 30_000),
    item("SYR-01", 3, "syrup", "bottle", 11_000.0, 3, 6_000, 1_000),
    item("SYR-02", 3, "syrup", "bottle", 11_500.0, 3, 5_000, 1_000),
];
/// Item, vendor, from this quantity on, price in won, days until it comes.
const MORE_PRICES: [(usize, usize, i64, f64, i64); 6] =
    [(0, 0, 20_000, 22_000.0, 4), (1, 0, 10_000, 26_500.0, 4), (3, 1, 100_000, 3_300.0, 2), (6, 2, 1_000_000, 100.0, 8), (10, 3, 12_000, 10_200.0, 3), (10, 1, 0, 11_800.0, 2)];
/// Item, lowest, highest, pack, ordered by itself.
const RULES: [(usize, i64, i64, i64, bool); 8] = [
    (0, 20_000, 45_000, 0, false), (1, 8_000, 20_000, 0, false), (3, 40_000, 120_000, 0, true), (4, 12_000, 36_000, 0, false),
    (6, 1_000_000, 3_000_000, 500_000, false), (7, 800_000, 3_000_000, 0, false), (8, 5_000, 20_000, 0, false), (10, 4_000, 12_000, 0, false),
];
const DAYS_USED: i64 = 90;

pub fn call(cx: &Cx, name: &str, _a: &Value) -> Rpc {
    match name {
        "load" => load(cx),
        "clear" => clear(cx),
        _ => Err(not_found(&format!("sample.{name}"))),
    }
}

/// What a price in won is about worth, rounded as such a price is written.
fn price(currency: &str, won: f64) -> i64 {
    let by = match currency {
        "KRW" | "ARS" => 1.0,
        "JPY" => 0.1,
        "CNY" | "BRL" | "HKD" => 0.005,
        "MXN" | "TWD" => 0.02,
        "INR" => 0.06,
        "VND" => 18.0,
        "CLP" => 0.7,
        "COP" => 3.0,
        "PEN" => 0.0027,
        _ => 0.00075,
    };
    let least = if calc::digits(currency) == 0 { calc::PRICE } else { calc::PRICE / 100 };
    (((won * by * calc::PRICE as f64) / least as f64).round() as i64).max(1) * least
}

struct Shop<'a> {
    cx: Cx<'a>,
    /// Everything written from here on gets the time of the day it is said to be from.
    from: i64,
    steps: i64,
    currency: String,
    tax: i64,
    vendors: Vec<i64>,
    items: Vec<i64>,
}

fn id(v: &Value) -> Out<i64> {
    v.as_i64().ok_or_else(|| user("error.failed"))
}

impl Shop<'_> {
    fn t(&self, key: &str) -> String {
        self.cx.env.texts.t(&self.cx.env.lang, &format!("sample_data.{key}"), &[])
    }

    /// Calls a method as if it was `ago` days ago.
    fn on(&mut self, ago: i64, method: &str, args: Value) -> Rpc {
        let today = dates::plus(self.cx.today, -ago);
        let out = run(&Cx { today, ..self.cx }, method, &args)?;
        self.steps += 1;
        let at = moment(today, self.steps).min(self.from - 1);
        for sql in [
            "UPDATE history SET at = ?1 WHERE at >= ?2", "UPDATE orders SET created_at = ?1 WHERE created_at >= ?2", "UPDATE orders SET sent_at = ?1 WHERE sent_at >= ?2",
            "UPDATE orders SET confirmed_at = ?1 WHERE confirmed_at >= ?2", "UPDATE receipts SET created_at = ?1 WHERE created_at >= ?2", "UPDATE bills SET created_at = ?1 WHERE created_at >= ?2",
            "UPDATE payments SET at = ?1 WHERE at >= ?2", "UPDATE moves SET at = ?1 WHERE at >= ?2",
        ] {
            self.cx.c.execute(sql, params![at, self.from])?;
        }
        Ok(out)
    }

    fn day(&self, ago: i64) -> String {
        dates::text(dates::plus(self.cx.today, -ago))
    }

    fn order(&mut self, ago: i64, vendor: usize, deadline: i64, buyer: &str, lines: &[(usize, i64)]) -> Out<i64> {
        let lines: Vec<Value> = lines.iter().map(|(i, qty)| json!({ "item_id": self.items[*i], "qty": qty })).collect();
        let args = json!({ "vendor_id": self.vendors[vendor], "deadline": self.day(deadline), "buyer": self.t(buyer), "ship_to": self.t("ship_to"), "lines": lines });
        id(&self.on(ago, "orders.create", args)?["order"]["id"])
    }

    fn open_receipt(&self, order: i64) -> Out<i64> {
        db::one(self.cx.c, "SELECT id FROM receipts WHERE order_id = ?1 AND state = 'open'", [order], |r| r.get(0))?.ok_or_else(|| user("error.failed"))
    }

    fn rev(&self, table: &str, of: i64) -> Out<i64> {
        Ok(self.cx.c.query_row(&format!("SELECT rev FROM {table} WHERE id = ?1"), [of], |r| r.get(0))?)
    }

    /// Takes in what is expected, less than that of the first item when `first` says so.
    fn receive(&mut self, ago: i64, order: i64, first: Option<i64>) -> Out<i64> {
        let receipt = self.open_receipt(order)?;
        if let Some(qty) = first {
            let line: i64 = self.cx.c.query_row("SELECT min(id) FROM receipt_lines WHERE receipt_id = ?1", [receipt], |r| r.get(0))?;
            self.on(ago, "receipts.line", json!({ "id": line, "field": "qty", "value": qty }))?;
        }
        let rest = first.map(|_| "later");
        self.on(ago, "receipts.complete", json!({ "id": receipt, "rev": self.rev("receipts", receipt)?, "day": self.day(ago), "rest": rest }))?;
        Ok(receipt)
    }

    fn bill(&mut self, ago: i64, order: i64, reference: &str) -> Out<i64> {
        let bill = id(&self.on(ago, "bills.from_orders", json!({ "ids": [order] }))?["bills"][0]["id"])?;
        for (field, value) in [("day", self.day(ago)), ("vendor_ref", reference.to_string())] {
            self.on(ago, "bills.set", json!({ "id": bill, "field": field, "value": value }))?;
        }
        Ok(bill)
    }

    fn post(&mut self, ago: i64, bill: i64) -> Out<()> {
        self.on(ago, "bills.post", json!({ "id": bill, "rev": self.rev("bills", bill)?, "force": true })).map(drop)
    }

    /// Pays about a third.
    fn pay(&mut self, ago: i64, bill: i64, method: &str) -> Out<()> {
        let total: i64 = self.cx.c.query_row("SELECT total FROM bills WHERE id = ?1", [bill], |r| r.get(0))?;
        self.on(ago, "payments.add", json!({ "bill_id": bill, "rev": self.rev("bills", bill)?, "amount": total / 3, "day": self.day(ago), "method": method, "note": "" })).map(drop)
    }

    fn names(&mut self) -> Out<()> {
        for (n, terms) in VENDORS.iter().enumerate() {
            let vendor = json!({ "name": self.t(&format!("vendor_{}", n + 1)), "contact": self.t(&format!("contact_{}", n + 1)), "email": format!("order{}@example.com", n + 1),
                "phone": format!("000-0000-000{}", n + 1), "tax_id": format!("000-00-0000{}", n + 1), "terms": terms });
            let vendor = id(&self.on(DAYS_USED + 2, "vendors.save", vendor)?["vendor"]["id"])?;
            self.cx.c.execute("UPDATE vendors SET sample = 1 WHERE id = ?1", [vendor])?;
            self.vendors.push(vendor);
        }
        self.on(DAYS_USED + 2, "catalog.keep", json!({ "vendor_id": self.vendors[0], "basis": "d30", "days": 14, "pct": 100 }))?;
        for (n, i) in ITEMS.iter().enumerate() {
            let taken = count(self.cx.c, "SELECT count(*) FROM items WHERE code = ?1", [i.code])? > 0;
            let unit = if i.unit == "kg" { "kg".to_string() } else { self.t(&format!("unit_{}", i.unit)) };
            let item = json!({ "name": self.t(&format!("item_{}", n + 1)), "code": if taken { "" } else { i.code }, "category": self.t(&format!("category_{}", i.category)), "unit": unit,
                "cost": price(&self.currency, i.price), "tax": self.tax, "billing": "received" });
            let item = id(&self.on(DAYS_USED + 2, "items.save", item)?["item"]["id"])?;
            self.cx.c.execute("UPDATE items SET sample = 1, vendor_id = ?2 WHERE id = ?1", params![item, self.vendors[i.vendor]])?;
            self.items.push(item);
        }
        let usual = ITEMS.iter().enumerate().map(|(n, i)| (n, i.vendor, 0, i.price, i.lead));
        for (i, vendor, min, won, lead) in usual.chain(MORE_PRICES) {
            let args = json!({ "vendor_id": self.vendors[vendor], "item_id": self.items[i], "min_qty": min, "price": price(&self.currency, won), "discount": 0, "lead_days": lead });
            self.on(DAYS_USED + 2, "prices.save", args)?;
        }
        for (i, min, max, multiple, auto) in RULES {
            self.on(DAYS_USED, "rules.set", json!({ "item_id": self.items[i], "min": min, "max": max, "multiple": multiple, "auto": auto }))?;
        }
        Ok(())
    }

    fn papers(&mut self) -> Out<()> {
        let (one, two) = ("person_1", "person_2");
        let old = self.order(60, 2, 58, one, &[(6, 1_000_000), (7, 1_000_000)])?;
        self.on(59, "orders.confirm", json!({ "ids": [old] }))?;
        self.receive(50, old, None)?;
        let bill = self.bill(50, old, "H-1041")?;
        self.post(50, bill)?;

        let milk = self.order(41, 1, 40, two, &[(3, 60_000), (4, 24_000)])?;
        self.on(40, "orders.confirm", json!({ "ids": [milk] }))?;
        self.receive(38, milk, None)?;
        let bill = self.bill(37, milk, "A-1180")?;
        let line: i64 = self.cx.c.query_row("SELECT max(id) FROM bill_lines WHERE bill_id = ?1", [bill], |r| r.get(0))?;
        self.on(37, "bills.line_delete", json!({ "id": line }))?;
        self.post(37, bill)?;
        self.pay(5, bill, "transfer")?;

        let syrup = self.order(20, 3, 18, two, &[(10, 6_000), (11, 6_000)])?;
        self.on(18, "orders.confirm", json!({ "ids": [syrup] }))?;
        let came = self.receive(14, syrup, None)?;
        let bill = self.bill(14, syrup, "G-0312")?;
        self.post(14, bill)?;
        self.pay(12, bill, "card")?;
        let line: i64 = self.cx.c.query_row("SELECT min(id) FROM order_lines WHERE order_id = ?1", [syrup], |r| r.get(0))?;
        let back = json!({ "id": came, "rev": self.rev("receipts", came)?, "lines": [{ "order_line_id": line, "qty": 2_000 }], "reason": self.t("return_reason"), "again": false, "day": self.day(10) });
        self.on(10, "receipts.return", back)?;
        let bill = self.bill(9, syrup, "G-0318")?;
        self.post(9, bill)?;

        let late = self.order(14, 2, 12, one, &[(7, 1_000_000), (9, 1_000_000)])?;
        self.on(12, "orders.confirm", json!({ "ids": [late] }))?;

        let beans = self.order(8, 0, 7, one, &[(0, 20_000), (1, 6_000)])?;
        self.on(7, "orders.confirm", json!({ "ids": [beans] }))?;
        self.receive(3, beans, Some(15_000))?;
        let rest = self.open_receipt(beans)?;
        self.on(3, "receipts.set", json!({ "id": rest, "field": "due", "value": self.day(-2) }))?;
        let bill = self.bill(2, beans, "B-2207")?;
        self.post(2, bill)?;

        let straws = self.order(6, 2, 3, one, &[(8, 30_000)])?;
        self.on(6, "orders.sent", json!({ "ids": [straws] }))?;
        self.order(1, 3, 0, two, &[(11, 12_000)])?;
        let asked = self.order(1, 0, -2, one, &[(2, 5_000)])?;
        self.on(1, "orders.sent", json!({ "ids": [asked] }))?;
        self.order(0, 1, 0, one, &[(3, 60_000), (5, 6_000)])?;
        self.read_bill()
    }

    /// A bill as it was read from a text: its line waits for the order it belongs to, and its price is another one.
    fn read_bill(&mut self) -> Out<()> {
        let digits = calc::digits(&self.currency);
        let (qty, cost) = (24_000, price(&self.currency, 4_300.0));
        let net = calc::line(qty, cost, 0, digits)?;
        let total = calc::add([net, calc::tax(net, self.tax)?])?;
        let money = |n: i64| crate::edges::words::amount(n, digits);
        let source = format!("{}\n{}\tA-1207\n{}\t24\t{}\t{}\n{}\t{}", self.t("vendor_2"), self.t("paper_number"), self.t("item_5"), crate::edges::words::price(cost, digits), money(net), self.t("paper_total"), money(total));
        let line = json!({ "name": self.t("item_5"), "item_id": self.items[4], "qty": qty, "unit": self.t("unit_ea"), "price": cost, "tax": self.tax });
        let bill = json!({ "vendor_id": self.vendors[1], "vendor_ref": "A-1207", "day": self.day(1), "source": source, "read_total": total, "lines": [line] });
        self.on(1, "bills.create", bill).map(drop)
    }

    /// Three months of use, and a beginning that leaves today's stock.
    fn used(&self) -> Out<()> {
        let mut put = self.cx.c.prepare("INSERT INTO moves (item_id, day, qty, kind, note, at) VALUES (?1, ?2, ?3, ?4, '', ?5)")?;
        for (n, (i, item)) in ITEMS.iter().zip(&self.items).enumerate() {
            let whole = if i.unit == "kg" { 100 } else { calc::ONE };
            for (nth, ago) in (0..DAYS_USED).step_by(3).enumerate() {
                let share = 70 + (nth * 3 + n * 5) as i64 % 7 * 10;
                let qty = ((i.used * share / 100 + whole / 2) / whole).max(1) * whole;
                let day = dates::plus(self.cx.today, -ago);
                put.execute(params![item, dates::text(day), -qty, "use", moment(day, 0).min(self.from - 1)])?;
            }
            let moved: i64 = self.cx.c.query_row("SELECT coalesce(sum(qty), 0) FROM moves WHERE item_id = ?1", [item], |r| r.get(0))?;
            let day = dates::plus(self.cx.today, -DAYS_USED - 1);
            put.execute(params![item, dates::text(day), i.left - moved, "start", moment(day, 0)])?;
        }
        Ok(())
    }
}

/// Noon of a day, a little later with every step.
fn moment(day: NaiveDate, step: i64) -> i64 {
    day.and_hms_opt(12, 0, 0).and_then(|t| t.and_local_timezone(chrono::Local).earliest()).map_or(0, |t| t.timestamp_millis()) + step * 60_000
}

/// The numbers given so far, by kind.
fn numbers(cx: &Cx) -> Out<Value> {
    let rows = db::all(cx.c, "SELECT key, value FROM meta WHERE key LIKE 'last:%'", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    Ok(rows.into_iter().map(|(k, v)| (k, json!(v))).collect())
}

pub fn load(cx: &Cx) -> Rpc {
    if count(cx.c, "SELECT count(*) FROM vendors WHERE sample = 1", [])? > 0 {
        return Ok(json!({ "added": false }));
    }
    cx.fix_currency()?;
    let (own, before) = (cx.own()?, numbers(cx)?);
    // The person's own rules about approval and locks would stop the sample half way.
    cx.put_own("approve_from", &Value::Null)?;
    cx.put_own("lock", &json!(false))?;
    let mut shop = Shop { cx: Cx { who: "me", ..*cx }, from: now_ms(), steps: 0, currency: own.currency.clone(), tax: own.tax, vendors: vec![], items: vec![] };
    shop.names()?;
    shop.papers()?;
    shop.used()?;
    cx.put_own("approve_from", &json!(own.approve_from))?;
    cx.put_own("lock", &json!(own.lock))?;
    put_meta(cx.c, "sample:numbers", &json!({ "before": before, "after": numbers(cx)? }))?;
    bump(cx.c)?;
    Ok(json!({ "added": true }))
}

pub fn clear(cx: &Cx) -> Rpc {
    for (doc, table) in [("order", "orders"), ("receipt", "receipts"), ("bill", "bills")] {
        cx.c.execute(&format!("DELETE FROM history WHERE doc = ?1 AND doc_id IN (SELECT id FROM {table} WHERE sample = 1)"), [doc])?;
    }
    cx.c.execute_batch(
        "DELETE FROM drafts WHERE (kind = 'reply' AND target IN (SELECT id FROM orders WHERE sample = 1)) OR (kind = 'delivery' AND target IN (SELECT id FROM receipts WHERE sample = 1))
            OR (kind = 'prices' AND target IN (SELECT id FROM vendors WHERE sample = 1));
        DELETE FROM bills WHERE sample = 1 OR vendor_id IN (SELECT id FROM vendors WHERE sample = 1);
        DELETE FROM orders WHERE sample = 1 OR vendor_id IN (SELECT id FROM vendors WHERE sample = 1);
        DELETE FROM items WHERE sample = 1;
        DELETE FROM vendors WHERE sample = 1;",
    )?;
    // The person's first order gets the first number, as long as nothing of theirs took one after the sample.
    let kept = meta(cx.c, "sample:numbers")?;
    if kept.is_object() {
        for (key, last) in kept["after"].as_object().into_iter().flatten() {
            let now: Option<String> = db::one(cx.c, "SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))?;
            if now.as_deref() == last.as_str() {
                match kept["before"][key].as_str() {
                    Some(before) => cx.c.execute("UPDATE meta SET value = ?2 WHERE key = ?1", [key.as_str(), before])?,
                    None => cx.c.execute("DELETE FROM meta WHERE key = ?1", [key])?,
                };
            }
        }
        cx.c.execute("DELETE FROM meta WHERE key = 'sample:numbers'", [])?;
    }
    bump(cx.c)?;
    Ok(json!({}))
}
