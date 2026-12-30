//! What is left of a month's sales, and what was spent on ads.
use super::collect::today;
use crate::app::App;
use crate::db;
use crate::reg::Seller;
use crate::rpc::{Out, Rpc, n, s, user};
use crate::sheet::{self, Rows};
use crate::stores;
use chrono::{Datelike, Days, Months, NaiveDate};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Followed by the store: what its ads cost a day, and since when.
const DAILY: &str = "ads.daily.";
/// Followed by the store: the last day whose ads were counted for a store that had left when this one came.
const AFTER: &str = "ads.after.";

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

/// Naver ads are a fixed amount a day from the day the seller said so, by store.
fn dailies(c: &Connection) -> Out<BTreeMap<i64, (i64, NaiveDate)>> {
    let rows = db::all(c, "SELECT key, value FROM settings WHERE key LIKE ?1 || '%'", [DAILY], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let read = |(key, value): (String, String)| {
        let v: Value = serde_json::from_str(&value).ok()?;
        Some((key.strip_prefix(DAILY)?.parse().ok()?, (n(&v, "amount"), s(&v, "from").parse().ok()?)))
    };
    Ok(rows.into_iter().filter_map(read).collect())
}

/// Writes down what each day before `end` cost, and ends the daily amount.
fn settle(c: &Connection, store: i64, end: NaiveDate) -> Out<()> {
    let Some((amount, since)) = dailies(c)?.remove(&store) else { return Ok(()) };
    for d in since.iter_days().take_while(|d| *d < end) {
        c.execute("INSERT INTO store_ads (store_id, day, amount) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", params![store, d.to_string(), amount])?;
    }
    c.execute("DELETE FROM settings WHERE key = ?1", [format!("{DAILY}{store}")])?;
    Ok(())
}

fn store_of(c: &Connection, args: &Value, market: &str) -> Out<i64> {
    let store = stores::one(c, n(args, "store"))?;
    if store.market == market { Ok(store.id) } else { Err(user("error.gone")) }
}

/// The store is being disconnected: today was still its day.
pub fn leave(c: &Connection, store: i64) -> Out<()> {
    settle(c, store, today() + Days::new(1))
}

/// A Naver store being connected may be one that left, under a new key: its days are not counted twice.
pub fn come(c: &Connection, store: i64) -> Out<()> {
    let sql = "SELECT max(day) FROM store_ads WHERE store_id IN (SELECT id FROM left_stores WHERE market = 'naver')";
    if let Some(day) = db::one(c, sql, [], |r| r.get::<_, Option<String>>(0))?.flatten() {
        db::put_setting(c, &format!("{AFTER}{store}"), &day)?;
    }
    Ok(())
}

/// Connected stores, then the ones that left but sold or spent something, Naver before Coupang.
fn by_store(c: &Connection, by: &BTreeMap<i64, Sums>) -> Out<Vec<Value>> {
    let mut out = vec![];
    for (id, sums) in by {
        let sql = "SELECT market, name, 0 FROM stores WHERE id = ?1 UNION ALL SELECT market, name, 1 FROM left_stores WHERE id = ?1 UNION ALL SELECT market, '', 1 FROM orders WHERE store_id = ?1 LIMIT 1";
        let Some((market, name, left)) = db::one(c, sql, [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?)))? else { continue };
        let mut v = sums.json();
        (v["id"], v["market"], v["name"], v["gone"]) = (json!(id), json!(market), json!(name), json!(left));
        out.push(v);
    }
    out.sort_by_key(|v| (v["gone"] == true, v["market"] != "naver", n(v, "id")));
    Ok(out)
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let (from, to) = month(args)?;
    let c = app.db()?;
    let seller = Seller::load(&c)?;
    let connected = stores::all(&c)?;
    let mut by: BTreeMap<i64, Sums> = connected.iter().map(|s| (s.id, Sums::default())).collect();
    let mut items: BTreeMap<i64, (i64, Sums)> = BTreeMap::new();
    let (mut unknown, mut guessed) = (0, vec![]);
    let sql = "SELECT o.store_id, o.market, o.goods_id, o.qty, o.amount, o.ship_paid, o.fee, g.cost, g.ship_cost FROM orders o LEFT JOIN goods g ON g.id = o.goods_id WHERE o.state <> 'gone' AND o.day >= ?1 AND o.day < ?2";
    let rows = db::all(&c, sql, [from.to_string(), to.to_string()], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?, r.get::<_, Option<i64>>(6)?, r.get::<_, Option<i64>>(7)?, r.get::<_, Option<i64>>(8)?))
    })?;
    for (store, market, goods, qty, amount, ship_paid, fee, cost, ship_cost) in rows {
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
        for sums in [by.entry(store).or_default(), &mut entry.1] {
            sums.sales += line.sales;
            sums.fee += line.fee;
            sums.goods += line.goods;
            sums.ship += line.ship;
        }
    }
    let last = to.min(today() + Days::new(1));
    let spent = db::all(&c, "SELECT store_id, sum(amount) FROM store_ads WHERE day >= ?1 AND day < ?2 GROUP BY store_id HAVING sum(amount) > 0", [from.to_string(), to.to_string()], |r| Ok((r.get(0)?, r.get::<_, i64>(1)?)))?;
    let daily = dailies(&c)?;
    let going = daily.iter().filter(|(id, _)| connected.iter().any(|s| s.id == **id)).map(|(store, (amount, since))| (*store, amount * (last - from.max(*since)).num_days().max(0)));
    for (store, amount) in spent.into_iter().chain(going) {
        by.entry(store).or_default().ads += amount;
    }
    let mut gaps = vec![];
    for store in connected.iter().filter(|s| s.market == "coupang") {
        gaps.extend(gap(&c, store.id, from, to)?);
    }
    let mut names = json!({});
    for id in items.keys() {
        names[id.to_string()] = db::one(&c, "SELECT name || CASE option WHEN '' THEN '' ELSE ', ' || option END, store_id FROM goods WHERE id = ?1", [id], |r| Ok(json!([r.get::<_, String>(0)?, r.get::<_, i64>(1)?])))?.unwrap_or_default();
    }
    let mut list: Vec<Value> = items.iter().map(|(id, (qty, sums))| json!({ "goods": id, "name": names[id.to_string()][0], "store": names[id.to_string()][1], "qty": qty, "left": sums.left(), "each": if *qty > 0 { sums.left() / qty } else { 0 } })).collect();
    list.sort_by_key(|i| std::cmp::Reverse(n(i, "left")));
    Ok(json!({
        "month": from.format("%Y-%m").to_string(), "from": from.to_string(), "to": (last - Days::new(1)).max(from).to_string(), "stores": by_store(&c, &by)?,
        "items": list, "unknown": unknown, "guessed": guessed, "fees": { "naver": seller.fee("naver"), "coupang": seller.fee("coupang") },
        "ads_gaps": gaps, "daily": daily.iter().map(|(store, (amount, _))| (store.to_string(), json!(amount))).collect::<serde_json::Map<_, _>>(),
    }))
}

fn last_day(c: &Connection, store: i64) -> Out<Option<NaiveDate>> {
    let day: Option<String> = db::one(c, "SELECT max(day) FROM store_ads WHERE store_id = ?1", [store], |r| r.get(0))?.flatten();
    Ok(day.and_then(|d| d.parse().ok()))
}

/// Days since a store's last Coupang report that no report covers. Sellers who never gave one are not asked.
fn gap(c: &Connection, store: i64, from: NaiveDate, to: NaiveDate) -> Out<Option<Value>> {
    let Some(newest) = last_day(c, store)? else { return Ok(None) };
    let (start, end) = ((newest + Days::new(1)).max(from), to.min(today()) - Days::new(1));
    Ok((start <= end).then(|| json!({ "store": store, "from": start.to_string(), "to": end.to_string(), "days": (end - start).num_days() + 1 })))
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
    let store = store_of(&tx, args, "coupang")?;
    for (day, won) in &days {
        tx.execute("INSERT INTO store_ads (store_id, day, amount) VALUES (?1, ?2, ?3) ON CONFLICT (store_id, day) DO UPDATE SET amount = excluded.amount", params![store, day, won])?;
    }
    tx.commit()?;
    Ok(json!({ "days": days.len(), "from": days.keys().next(), "to": days.keys().next_back(), "amount": days.values().sum::<i64>() }))
}

/// Days already counted keep their amount. The rest of this month gets the new one.
pub fn ads_daily(app: &App, args: &Value) -> Rpc {
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let store = store_of(&tx, args, "naver")?;
    settle(&tx, store, today())?;
    let start = today().with_day(1).unwrap_or_else(today);
    let after = db::setting(&tx, &format!("{AFTER}{store}"))?.and_then(|d| d.parse().ok());
    let from = last_day(&tx, store)?.max(after).map_or(start, |d| start.max(d + Days::new(1)));
    db::put_setting(&tx, &format!("{DAILY}{store}"), &json!({ "amount": n(args, "amount").max(0), "from": from.to_string() }).to_string())?;
    tx.commit()?;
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
