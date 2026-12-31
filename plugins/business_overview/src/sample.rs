//! A made-up furniture wholesaler: five months are put in, and the reports of the sixth are left in the box to read.
use crate::amount::{self, Money, show_qty};
use crate::book::{self, COGS, LABOR, OTHER, PURCHASE, SALES};
use crate::rpc::{Out, user};
use crate::view::Say;
use crate::{day, db, draft};
use chrono::{Duration, NaiveDate};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;

/// In thousands of won, from five months before the last whole month to that month.
const SOLD: [[i64; 6]; 3] = [[42_000, 43_500, 41_000, 45_000, 46_000, 47_500], [28_000, 29_000, 30_500, 31_000, 34_000, 42_000], [12_000, 11_500, 12_500, 13_000, 12_000, 11_500]];
const COST: [[i64; 6]; 3] = [[25_200, 26_100, 24_600, 27_000, 27_600, 28_500], [16_800, 17_400, 18_300, 18_600, 20_400, 29_400], [6_600, 6_300, 6_900, 7_200, 6_600, 6_300]];
const PAID: [[i64; 6]; 2] = [[17_000, 17_000, 17_000, 17_500, 17_500, 19_000], [1_200, 1_100, 1_300, 1_200, 1_200, 1_400]];
const REST: [[i64; 6]; 3] = [[3_500; 6], [2_000, 2_200, 2_100, 2_400, 2_500, 4_600], [2_100, 2_200, 2_200, 2_300, 2_400, 3_000]];
const BOUGHT: [[i64; 6]; 3] = [[25_200, 26_280, 24_240, 27_540, 27_600, 28_860], [16_800, 17_256, 18_516, 18_312, 20_328, 27_696], [6_600, 6_520, 7_120, 7_640, 7_040, 10_920]];
const PEOPLE: [i64; 5] = [6; 5];
/// Balance and days.
const OWED: [[(i64, i64); 6]; 5] = [
    [(9_000, 25), (9_500, 28), (9_000, 24), (10_000, 27), (11_000, 30), (19_500, 35)],
    [(4_000, 20), (4_000, 25), (5_000, 20), (5_000, 50), (6_000, 80), (6_000, 111)],
    [(5_000, 28), (5_500, 30), (6_000, 29), (6_000, 30), (6_000, 31), (8_500, 33)],
    [(3_000, 15), (2_500, 12), (3_500, 18), (3_000, 14), (3_500, 16), (4_000, 20)],
    [(2_000, 10), (2_500, 14), (1_500, 9), (2_000, 12), (1_500, 8), (2_000, 15)],
];
/// Safety stock, price in won, quantities.
const STOCK: [(i64, i64, [i64; 5]); 3] = [(20, 180_000, [26, 27, 25, 28, 28]), (25, 72_000, [44, 42, 45, 41, 40]), (80, 22_000, [150, 160, 170, 190, 210])];
/// Of the last month: quantity, price, amount.
const COUNTED: [(i64, i64, i64); 5] = [(30, 180_000, 5_400_000), (14, 84_000, 1_176_000), (420, 22_000, 9_240_000), (150, 0, 0), (-36, 30_000, -1_080_000)];
/// Day, supplier, amount without tax.
const BILLS: [(u32, usize, i64); 5] = [(4, 0, 16_200_000), (9, 1, 15_000_000), (16, 2, 10_920_000), (20, 1, 12_696_000), (24, 0, 12_660_000)];

fn unit(say: &Say, money: &Money) -> String {
    match (say.lang.as_str(), money.cur.as_str()) {
        ("ko", "KRW") => "원",
        ("ja", "JPY") => "円",
        ("zh-Hans", "CNY") => "元",
        (_, cur) => cur,
    }
    .to_string()
}

/// The reports of the last whole month, as someone would paste them.
pub fn text(say: &Say, money: &Money, today: NaiveDate) -> String {
    let m = day::shift(&day::month_of(today), -1);
    let end = day::end(&m, today).unwrap_or(today);
    let list = |k: &str| say.texts.list(&say.lang, &format!("sample.{k}"));
    let won = |n: i64| money.digits(money.of_won(n), true);
    let month = say.month(&m);
    let mut out: Vec<String> = vec![say.t("sample.pl_title", &[("month", month.clone()), ("unit", unit(say, money))])];
    let rows = list("pl_rows");
    let mut line = |name: &str, n: i64| out.push(format!("{name}\t{}", won(n * 1000)));
    let part = |x: &[[i64; 6]]| x.iter().map(|r| r[5]).sum::<i64>();
    let (sold, cost, spent) = (part(&SOLD), part(&COST), part(&PAID) + part(&REST));
    line(&rows[1], sold);
    list("sales").iter().zip(SOLD).for_each(|(n, r)| line(n, r[5]));
    line(&rows[2], cost);
    list("sales").iter().zip(COST).for_each(|(n, r)| line(n, r[5]));
    line(&rows[3], sold - cost);
    line(&rows[4], spent);
    list("labor").iter().zip(PAID).for_each(|(n, r)| line(n, r[5]));
    list("other").iter().zip(REST).for_each(|(n, r)| line(n, r[5]));
    line(&rows[5], sold - cost - spent);
    out.insert(1, format!("{}\t{month}", rows[0]));
    let date = |d: NaiveDate| [("date", day::write(d))];
    out.extend([String::new(), say.t("sample.buy_title", &[]), list("buy_cols").join("\t")]);
    let who = list("suppliers");
    out.extend(BILLS.iter().map(|(d, w, n)| format!("{m}-{d:02}\t{}\t{}\t{}\t{}", who[*w], won(*n), won(n / 10), won(n + n / 10))));
    out.extend([String::new(), say.t("sample.owed_title", &date(end)), list("owed_cols").join("\t")]);
    out.extend(list("customers").iter().zip(OWED).map(|(n, r)| format!("{n}\t{}\t{}", won(r[5].0 * 1000), day::write(end - Duration::days(r[5].1)))));
    out.extend([String::new(), say.t("sample.stock_title", &date(end)), list("stock_cols").join("\t")]);
    out.extend(list("products").iter().zip(COUNTED).map(|(n, (q, p, a))| format!("{n}\t{}\t{}\t{}", show_qty(q * 1000, &say.lang), won(p), won(a))));
    out.extend([String::new(), say.t("sample.note", &[("month", month)])]);
    out.join("\n")
}

/// Whether most lines come from the text that `load` left.
pub fn is_sample(c: &Connection, text: &str) -> Out<bool> {
    let kept = db::setting(c, "sample_text")?;
    let ours: HashSet<&str> = kept.as_str().unwrap_or_default().lines().map(str::trim).collect();
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    Ok(!lines.is_empty() && lines.iter().filter(|l| ours.contains(**l)).count() * 2 >= lines.len())
}

/// `over`: the person was asked, so the reports take the place of what is in the box. Says whether they are in it.
pub fn load(c: &Connection, say: &Say, money: &Money, today: NaiveDate, over: bool) -> Out<bool> {
    if !book::known(c)?.is_empty() {
        return Err(user("error.not_empty"));
    }
    let list = |k: &str| say.texts.list(&say.lang, &format!("sample.{k}"));
    let this = day::month_of(today);
    for at in 0..5 {
        let m = day::shift(&this, at as i32 - 6);
        let as_of = day::end(&m, today).unwrap_or(today);
        let groups: [(usize, &str, &[[i64; 6]]); 5] = [(SALES, "sales", &SOLD), (COGS, "sales", &COST), (LABOR, "labor", &PAID), (OTHER, "other", &REST), (PURCHASE, "suppliers", &BOUGHT)];
        for (g, names, rows) in groups {
            let lines: Vec<book::Line> = list(names).iter().zip(rows).map(|(n, r)| book::line(n, money.of_won(r[at] * 1000))).collect();
            book::set_lines(c, &m, g, &lines, true)?;
        }
        book::set_people(c, &m, Some(PEOPLE[at]), true)?;
        let owed: Vec<book::Owed> = list("customers")
            .iter()
            .zip(OWED)
            .map(|(n, r)| book::Owed { id: 0, name: n.clone(), key: amount::key(n), balance: money.of_won(r[at].0 * 1000), oldest: Some(as_of - Duration::days(r[at].1)) })
            .collect();
        book::set_owed(c, &m, as_of, &owed, true)?;
        let stock: Vec<book::Stock> = list("products")
            .iter()
            .zip(STOCK)
            .map(|(n, (_, p, q))| book::Stock { id: 0, name: n.clone(), key: amount::key(n), qty: q[at] * 1000, price: Some(money.of_won(p)), given: None })
            .collect();
        book::set_stock(c, &m, as_of, &stock, true)?;
    }
    for (n, (safety, ..)) in list("products").iter().zip(STOCK) {
        book::set_item(c, n, Some(Some(safety * 1000)), None, true)?;
    }
    let text = text(say, money, today);
    let (box_is, ours) = (draft::kept(c)?, db::setting(c, "sample_text")?);
    db::put_setting(c, "sample_text", &json!(text))?;
    let free = over || box_is.is_null() || box_is["status"] == "text" && box_is["text"] == ours;
    if free {
        draft::keep(c, &json!({ "text": text, "csv": false, "sample": true, "status": "text" }))?;
    }
    book::touch(c, money)?;
    Ok(free)
}

const MARKED: &str = "SELECT month FROM lines WHERE sample UNION SELECT month FROM nones WHERE sample UNION SELECT month FROM people WHERE sample
    UNION SELECT month FROM lists WHERE sample UNION SELECT month FROM receivables WHERE sample UNION SELECT month FROM stock WHERE sample";

pub fn months(c: &Connection) -> Out<Vec<String>> {
    Ok(db::all(c, MARKED, [], |r| r.get(0))?)
}

/// Whether there is a sample, and how much of a person's own is in its months.
pub fn count(c: &Connection) -> Out<(bool, i64)> {
    let on = !months(c)?.is_empty();
    let mut own = 0;
    for t in ["lines", "people", "receivables", "stock"] {
        own += db::count(c, &format!("SELECT count(*) FROM {t} WHERE NOT sample AND month IN ({MARKED})"), [])?;
    }
    Ok((on, own))
}

/// The months of the sample go whole. Other months and to-dos a person made stay.
pub fn clear(c: &Connection, money: &Money) -> Out<()> {
    let months = months(c)?;
    let products: HashSet<String> = db::all(c, &format!("SELECT DISTINCT key FROM stock WHERE month IN ({MARKED})"), [], |r| r.get(0))?.into_iter().collect();
    for m in &months {
        book::delete_month(c, m, &["amounts".into(), "receivables".into(), "stock".into()])?;
        c.execute("DELETE FROM looks WHERE month = ?1", [m])?;
    }
    for key in products {
        c.execute("DELETE FROM items WHERE key = ?1 AND NOT EXISTS (SELECT 1 FROM stock WHERE stock.key = items.key)", [&key])?;
    }
    c.execute("DELETE FROM items WHERE sample AND NOT EXISTS (SELECT 1 FROM stock WHERE stock.key = items.key)", [])?;
    c.execute("DELETE FROM todos WHERE sample", [])?;
    if db::setting(c, "draft")?["sample"] == true {
        draft::keep(c, &Value::Null)?;
    }
    db::put_setting(c, "sample_text", &Value::Null)?;
    book::touch(c, money)
}
