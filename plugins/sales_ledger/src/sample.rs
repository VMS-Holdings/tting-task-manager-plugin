//! Three made-up months of five customers, counted back from today, so what is overdue is the same on any day.
use crate::cx::Cx;
use crate::prefs::{self, Term};
use crate::rpc::{Rpc, user};
use crate::sales::{self, Line, Sale, Sums};
use crate::{customers, day, db, items, money};
use chrono::Datelike;
use serde_json::json;

/// Text key and price in won. Every sale below uses them by position.
const ITEMS: [(&str, &str, i64); 4] = [("cup", "carton", 32_000), ("box", "bundle", 18_000), ("napkin", "carton", 24_000), ("bag", "bundle", 15_000)];
const CUP: usize = 0;
const BOX: usize = 1;
const NAPKIN: usize = 2;
const BAG: usize = 3;
const SNAIL: usize = 0;
const ROOF: usize = 1;
const PINE: usize = 2;
const WAVE: usize = 3;
const SUNSET: usize = 4;

/// Customer, days ago, then items with their quantities.
type Sold = (usize, i64, &'static [(usize, i64)]);
const SALES: [Sold; 13] = [
    (SNAIL, 95, &[(CUP, 10), (NAPKIN, 5)]),
    (ROOF, 80, &[(BOX, 20)]),
    (SUNSET, 75, &[(BOX, 10), (BAG, 5)]),
    (PINE, 70, &[(CUP, 5), (NAPKIN, 10)]),
    (SNAIL, 62, &[(CUP, 12)]),
    (ROOF, 48, &[(BOX, 30), (BAG, 10)]),
    (WAVE, 40, &[(BAG, 30)]),
    // Taken back from the sale right above.
    (WAVE, 38, &[(BAG, -2)]),
    (SNAIL, 33, &[(CUP, 10), (NAPKIN, 5)]),
    (PINE, 20, &[(CUP, 10), (NAPKIN, 10)]),
    (WAVE, 12, &[(BAG, 20)]),
    (SUNSET, 9, &[(BAG, 10)]),
    (SNAIL, 5, &[(CUP, 8)]),
];

const PAID: [(usize, i64, i64); 8] = [
    (SNAIL, 66, 484_000),
    (SUNSET, 60, 240_000),
    (ROOF, 52, 356_400),
    (SUNSET, 40, 280_500),
    (PINE, 35, 440_000),
    (SNAIL, 30, 422_400),
    (WAVE, 26, 462_000),
    (ROOF, 10, 300_000),
];
const US: [&str; 6] = ["name", "reg_no", "owner", "address", "phone", "account"];

/// Won as they are in won and yen, a thousandth of them where there are cents.
fn of_won(cx: &Cx, won: i64) -> i64 {
    if cx.places() == 0 { won } else { won / 10 }
}

/// Five different names, also while a language has none yet.
fn names(cx: &Cx) -> Vec<String> {
    let given = cx.t("demo.customers", &[]);
    let mut out: Vec<String> = given.split('|').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
    if out.len() != 5 {
        out = (1..=5).map(|n| format!("Sample {n}")).collect();
    }
    out
}

pub fn text(cx: &Cx) -> Rpc {
    let names = names(cx);
    let d = cx.today;
    let vars = [
        ("today", cx.t("demo.today", &[("y", d.year().to_string()), ("m", d.month().to_string()), ("d", d.day().to_string())])),
        ("day", day::short(d, &cx.lang)),
        ("c1", names[SNAIL].clone()),
        ("c3", names[PINE].clone()),
        ("c4", names[WAVE].clone()),
        ("payer", cx.t("demo.payer", &[])),
        ("a1", cx.show(of_won(cx, 484_000))),
        ("a2", cx.show(of_won(cx, 55_000))),
        ("a3", cx.show(of_won(cx, 165_000))),
    ];
    Ok(json!({ "text": cx.t("demo.text", &vars) }))
}

/// Deals that go with the sample: marked so, of a sample customer, or put in from the sample text.
pub const GOING: &str = "(sample = 1 OR customer_id IN (SELECT id FROM customers WHERE sample = 1) OR draft_id IN (SELECT id FROM drafts WHERE sample = 1))";
/// Those a person put in alone.
const OWN: &str = "sample = 0 AND customer_id IN (SELECT id FROM customers WHERE sample = 1) AND coalesce(draft_id NOT IN (SELECT id FROM drafts WHERE sample = 1), 1)";

pub fn now(cx: &Cx) -> Rpc {
    let on = "SELECT EXISTS (SELECT 1 FROM customers WHERE sample = 1) OR EXISTS (SELECT 1 FROM items WHERE sample = 1) OR EXISTS (SELECT 1 FROM sales WHERE sample = 1)
              OR EXISTS (SELECT 1 FROM payments WHERE sample = 1) OR EXISTS (SELECT 1 FROM drafts WHERE sample = 1)";
    let own = format!("SELECT (SELECT count(*) FROM sales WHERE {OWN}) + (SELECT count(*) FROM payments WHERE {OWN})");
    Ok(json!({ "on": db::count(cx.c, on, [])? > 0, "own": db::count(cx.c, &own, [])? }))
}

pub fn check(cx: &Cx) -> Rpc {
    Ok(json!({ "own": now(cx)?["own"] }))
}

pub fn load(cx: &Cx) -> Rpc {
    if db::count(cx.c, "SELECT (SELECT count(*) FROM customers) + (SELECT count(*) FROM sales)", [])? > 0 {
        return Err(user("error.not_empty"));
    }
    let mut added = SALES.len() + PAID.len();
    let mut goods = vec![];
    for (key, unit, won) in ITEMS {
        let (name, spec) = (cx.t(&format!("demo.{key}"), &[]), cx.t(&format!("demo.{key}_spec"), &[]));
        let (unit, price) = (cx.t(&format!("demo.{unit}"), &[]), of_won(cx, won) * money::PRICE);
        let id = match items::with_key(cx, &name, &spec, None)? {
            Some((id, _)) => id,
            None => {
                added += 1;
                let put = [("item_key", json!(items::key(&name, &spec))), ("name", json!(name)), ("spec", json!(spec)), ("unit", json!(unit)), ("price", json!(price)), ("sample", json!(true))];
                customers::write(cx, "items", None, &put)?
            }
        };
        goods.push((id, name, spec, unit, price));
    }
    let mut people = vec![];
    for (n, name) in names(cx).iter().enumerate() {
        let term = match n {
            PINE => Term { kind: "next_month_end".into(), days: 0 },
            WAVE => Term { kind: "days".into(), days: 15 },
            _ => Term { kind: "days".into(), days: 30 },
        };
        let limit = [(SNAIL, 1_500_000), (PINE, 1_000_000)].iter().find(|(who, _)| *who == n).map(|(_, won)| of_won(cx, *won));
        let mut put = vec![
            ("name", json!(name)),
            ("name_key", json!(customers::key(name))),
            ("term_kind", json!(term.kind)),
            ("term_days", json!(term.days)),
            ("credit_limit", json!(limit)),
            ("discount", json!((n == ROOF).then_some(1000))),
            ("sample", json!(true)),
        ];
        if n == SUNSET {
            put.push(("payers", json!(json!([cx.t("demo.payer", &[])]).to_string())));
            put.push(("opening", json!(of_won(cx, 240_000))));
            put.push(("opening_date", json!(day::write(day::ago(cx.today, 100)))));
        }
        people.push((customers::write(cx, "customers", None, &put)?, term));
        added += 1;
    }
    let mut above = None;
    for (who, ago, sold) in SALES {
        let mut sums = Sums::default();
        let mut lines = vec![];
        for (item, qty) in sold {
            let (id, name, spec, unit, price) = &goods[*item];
            let price = if who == ROOF { money::div(*price as i128 * 9, 10) } else { *price };
            let line = Line {
                item_id: Some(*id),
                name: name.clone(),
                spec: spec.clone(),
                unit: unit.clone(),
                qty: qty * money::QTY,
                price,
                no_tax: false,
                note: String::new(),
                sums: sales::sum(qty * money::QTY, price, "excluded", 1000, false),
            };
            sums.add(&line.sums);
            lines.push(line);
        }
        let (date, (customer_id, term)) = (day::ago(cx.today, ago), &people[who]);
        let sale = Sale {
            id: 0,
            date: day::write(date),
            seq: 0,
            customer_id: *customer_id,
            customer: String::new(),
            tax_mode: "excluded".into(),
            tax_rate: 1000,
            due: day::write(day::due(date, &term.kind, term.days)),
            memo: String::new(),
            origin_id: above.filter(|_| sums.total < 0),
            is_return: false,
            sums,
            sample: true,
        };
        above = Some(sales::put(cx, &sale, &lines)?.0);
    }
    for (who, ago, won) in PAID {
        let put = [("date", json!(day::write(day::ago(cx.today, ago)))), ("customer_id", json!(people[who].0)), ("amount", json!(of_won(cx, won))), ("method", json!("bank")), ("sample", json!(true))];
        customers::write(cx, "payments", None, &put)?;
    }
    let (mut us, mut filled) = (prefs::get(cx.c)?.us, json!({}));
    for field in US.iter().filter(|f| us[**f] == json!("")).collect::<Vec<_>>() {
        let value = json!(cx.t(&format!("demo.us.{field}"), &[]));
        (us[*field], filled[*field]) = (value.clone(), value);
    }
    db::put_setting(cx.c, "us", &us)?;
    db::put_setting(cx.c, "sample_us", &filled)?;
    db::bump(cx.c)?;
    Ok(json!({ "added": added }))
}

pub fn clear(cx: &Cx) -> Rpc {
    let made = "draft_id IN (SELECT id FROM drafts WHERE sample = 1)";
    let mut n = 0;
    for table in ["payments", "sales"] {
        n += cx.c.execute(&format!("DELETE FROM {table} WHERE {GOING}"), [])?;
    }
    // A customer or item that a person's own deal uses stays, as theirs.
    let (deals, sold) = ("SELECT customer_id FROM sales UNION SELECT customer_id FROM payments", "SELECT item_id FROM sale_lines WHERE item_id IS NOT NULL");
    for (table, used) in [("customers", deals), ("items", sold)] {
        n += cx.c.execute(&format!("DELETE FROM {table} WHERE (sample = 1 OR {made}) AND id NOT IN ({used})"), [])?;
        cx.c.execute(&format!("UPDATE {table} SET sample = 0, draft_id = NULL WHERE sample = 1 OR {made}"), [])?;
    }
    n += cx.c.execute("DELETE FROM drafts WHERE sample = 1", [])?;
    let (mut us, filled) = (prefs::get(cx.c)?.us, db::setting(cx.c, "sample_us")?);
    for field in US.iter().filter(|f| filled[**f].is_string() && us[**f] == filled[**f]).collect::<Vec<_>>() {
        us[*field] = json!("");
    }
    db::put_setting(cx.c, "us", &us)?;
    // The texts to late customers name the sample's.
    cx.c.execute("DELETE FROM settings WHERE key IN ('sample_us', 'chase')", [])?;
    db::bump(cx.c)?;
    Ok(json!({ "n": n }))
}
