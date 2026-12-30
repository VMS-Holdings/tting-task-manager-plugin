//! What is left of a month's sales, and what was spent on ads.
use super::collect::today;
use crate::app::App;
use crate::db;
use crate::reg::Seller;
use crate::rpc::{Out, Rpc, n, s, user};
use crate::sheet::{self, Rows};
use chrono::{Datelike, Days, Months, NaiveDate};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const DAILY: &str = "ads.naver_daily";

#[derive(Default, Clone, Copy)]
struct Sums {
    sales: i64,
    fee: i64,
    goods: i64,
    ship: i64,
    ads: i64,
}

impl Sums {
    fn left(&self) -> i64 {
        self.sales - self.fee - self.goods - self.ship - self.ads
    }

    fn json(&self) -> Value {
        json!({ "sales": self.sales, "fee": self.fee, "goods": self.goods, "ship": self.ship, "ads": self.ads, "left": self.left() })
    }
}

/// `2026-12` as its first day and the first day after it.
fn month(args: &Value) -> Out<(NaiveDate, NaiveDate)> {
    let from = match s(args, "month") {
        m if m.is_empty() => today().with_day(1),
        m => format!("{m}-01").parse().ok(),
    };
    let from = from.ok_or_else(|| user("error.failed"))?;
    Ok((from, from + Months::new(1)))
}

/// Naver ads are a fixed amount a day from the day the seller said so.
fn daily(c: &Connection) -> Out<(i64, Option<NaiveDate>)> {
    let v: Value = db::setting(c, DAILY)?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    Ok((n(&v, "amount"), s(&v, "from").parse().ok()))
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let (from, to) = month(args)?;
    let c = app.db()?;
    let seller = Seller::load(&c)?;
    let mut by: BTreeMap<String, Sums> = [("naver".to_string(), Sums::default()), ("coupang".to_string(), Sums::default())].into();
    let mut items: BTreeMap<i64, (i64, Sums)> = BTreeMap::new();
    let (mut unknown, mut guessed) = (0, vec![]);
    let sql = "SELECT o.market, o.goods_id, o.qty, o.amount, o.ship_paid, o.fee, g.cost, g.ship_cost FROM orders o LEFT JOIN goods g ON g.id = o.goods_id WHERE o.state <> 'gone' AND o.day >= ?1 AND o.day < ?2";
    let rows = db::all(&c, sql, [from.to_string(), to.to_string()], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?, r.get::<_, Option<i64>>(5)?, r.get::<_, Option<i64>>(6)?, r.get::<_, Option<i64>>(7)?))
    })?;
    for (market, goods, qty, amount, ship_paid, fee, cost, ship_cost) in rows {
        let line = Sums {
            sales: amount,
            fee: fee.unwrap_or_else(|| {
                if !guessed.contains(&market) {
                    guessed.push(market.clone());
                }
                (amount as f64 * seller.fee(&market) / 100.0).round() as i64
            }),
            goods: cost.unwrap_or(0) * qty,
            // What the buyer paid for delivery comes back off it.
            ship: ship_cost.unwrap_or(0) - ship_paid,
            ads: 0,
        };
        if cost.is_none() {
            unknown += 1;
        }
        let entry = items.entry(goods).or_default();
        entry.0 += qty;
        for sums in [by.entry(market).or_default(), &mut entry.1] {
            sums.sales += line.sales;
            sums.fee += line.fee;
            sums.goods += line.goods;
            sums.ship += line.ship;
        }
    }
    let last = to.min(today() + Days::new(1));
    for (market, amount) in db::all(&c, "SELECT market, sum(amount) FROM ads WHERE day >= ?1 AND day < ?2 GROUP BY market", [from.to_string(), to.to_string()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        by.entry(market).or_default().ads += amount;
    }
    let (amount, since) = daily(&c)?;
    if let Some(since) = since {
        by.entry("naver".into()).or_default().ads += amount * (last - since.max(from)).num_days().max(0);
    }
    let mut names = json!({});
    for id in items.keys() {
        names[id.to_string()] = json!(db::one(&c, "SELECT name || CASE option WHEN '' THEN '' ELSE ', ' || option END FROM goods WHERE id = ?1", [id], |r| r.get::<_, String>(0))?);
    }
    let mut list: Vec<Value> = items.iter().map(|(id, (qty, sums))| json!({ "goods": id, "name": names[id.to_string()], "qty": qty, "left": sums.left(), "each": if *qty > 0 { sums.left() / qty } else { 0 } })).collect();
    list.sort_by_key(|i| std::cmp::Reverse(n(i, "left")));
    Ok(json!({
        "month": from.format("%Y-%m").to_string(), "from": from.to_string(), "to": (last - Days::new(1)).max(from).to_string(), "markets": by.iter().map(|(k, v)| (k.clone(), v.json())).collect::<serde_json::Map<_, _>>(),
        "items": list, "unknown": unknown, "guessed": guessed, "fees": { "naver": seller.fee("naver"), "coupang": seller.fee("coupang") },
        "ads_gap": gap(&c, from, to)?, "naver_daily": if since.is_some() { json!(amount) } else { Value::Null },
    }))
}

/// Days since the last Coupang report that no report covers. Sellers who never gave one are not asked.
fn gap(c: &Connection, from: NaiveDate, to: NaiveDate) -> Out<Value> {
    let newest: Option<String> = db::one(c, "SELECT max(day) FROM ads WHERE market = 'coupang'", [], |r| r.get(0))?.flatten();
    let Some(newest) = newest.and_then(|d| d.parse::<NaiveDate>().ok()) else { return Ok(Value::Null) };
    let (start, end) = ((newest + Days::new(1)).max(from), to.min(today()) - Days::new(1));
    Ok(if start > end { Value::Null } else { json!({ "from": start.to_string(), "to": end.to_string(), "days": (end - start).num_days() + 1 }) })
}

fn day_of(s: &str) -> Option<NaiveDate> {
    let d: String = s.chars().filter(char::is_ascii_digit).take(8).collect();
    NaiveDate::parse_from_str(&d, "%Y%m%d").ok().filter(|d| (2020..2100).contains(&d.year()))
}

/// Won spent on each day of a Coupang ads report.
fn spent(sheet: &Rows) -> Option<BTreeMap<String, i64>> {
    let at = sheet.iter().take(20).position(|r| r.iter().any(|c| c.contains("광고비")))?;
    let col = |words: &[&str]| words.iter().find_map(|w| sheet[at].iter().position(|c| c.replace(' ', "").contains(w)));
    let (day, money) = (col(&["날짜", "일자"])?, col(&["집행광고비", "광고비"])?);
    let mut out = BTreeMap::new();
    for r in &sheet[at + 1..] {
        let Some(d) = r.get(day).and_then(|d| day_of(d)) else { continue };
        let won: f64 = r.get(money).map(|m| m.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect::<String>()).and_then(|m| m.parse().ok()).unwrap_or(0.0);
        *out.entry(d.to_string()).or_insert(0.0) += won;
    }
    (!out.is_empty()).then(|| out.into_iter().map(|(d, w): (String, f64)| (d, w.round() as i64)).collect())
}

pub fn ads_read(app: &App, args: &Value) -> Rpc {
    let days = sheet::read(&app.dropped(&s(args, "path"))?)?.iter().find_map(spent).ok_or_else(|| user("error.no_ads"))?;
    let mut c = app.db()?;
    let tx = c.transaction()?;
    for (day, won) in &days {
        tx.execute("INSERT INTO ads (market, day, amount) VALUES ('coupang', ?1, ?2) ON CONFLICT (market, day) DO UPDATE SET amount = excluded.amount", params![day, won])?;
    }
    tx.commit()?;
    Ok(json!({ "days": days.len(), "from": days.keys().next(), "to": days.keys().next_back(), "amount": days.values().sum::<i64>() }))
}

pub fn ads_daily(app: &App, args: &Value) -> Rpc {
    let from = today().with_day(1).unwrap_or_else(today);
    let c = app.db()?;
    // Days before keep the amount they had: only a first answer reaches back to the start of the month.
    if let (old, Some(since)) = daily(&c)? {
        let mut d = since;
        while d < today() {
            c.execute("INSERT INTO ads (market, day, amount) VALUES ('naver', ?1, ?2) ON CONFLICT DO NOTHING", params![d.to_string(), old])?;
            d = d + Days::new(1);
        }
        db::put_setting(&c, DAILY, &json!({ "amount": n(args, "amount").max(0), "from": today().to_string() }).to_string())?;
    } else {
        db::put_setting(&c, DAILY, &json!({ "amount": n(args, "amount").max(0), "from": from.to_string() }).to_string())?;
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up_a_report_by_day() {
        let row = |s: &str| s.split('|').map(String::from).collect::<Vec<_>>();
        let sheet = vec![row("캠페인 보고서"), row("날짜|캠페인|노출수|집행 광고비"), row("20261226|A|10|1,200"), row("2026-12-26|B|3|300.4"), row("20261227|A|1|0"), row("합계|||1500")];
        assert_eq!(spent(&sheet).unwrap(), BTreeMap::from([("2026-12-26".into(), 1500), ("2026-12-27".into(), 0)]));
        assert_eq!(spent(&vec![row("캠페인|광고비"), row("A|100")]), None);
    }
}
