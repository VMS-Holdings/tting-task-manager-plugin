//! What an invoice is held against: the order, what came before it, expected costs, known accounts and the limits.
use crate::model::{self, Cost, Invoice, Limits, Order};
use crate::num::{self, Dec};
use crate::words;
use plugin_kit::db::{self, all, one};
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

/// Names that stand for one ship: `새벽호 (Saebyeok)` anywhere makes `새벽호` and `M/V Saebyeok` the same one.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Fleet {
    same: HashMap<String, (String, String)>,
}

impl Fleet {
    pub fn load(c: &Connection) -> Out<Self> {
        let sql = "SELECT DISTINCT ship FROM orders WHERE ship LIKE '%(%' UNION SELECT DISTINCT ship FROM costs WHERE ship LIKE '%(%'
                   UNION SELECT DISTINCT ship FROM invoices WHERE ship LIKE '%(%' UNION SELECT DISTINCT ship FROM invoice_lines WHERE ship LIKE '%(%' ORDER BY 1";
        let mut same: HashMap<String, (String, String)> = HashMap::new();
        for name in all(c, sql, [], |r| r.get::<_, String>(0))? {
            let keys = words::ship_keys(&name);
            let Some(first) = keys.first() else { continue };
            let shown = name.split('(').next().unwrap_or_default().trim().to_string();
            let main = keys.iter().find_map(|k| same.get(k)).cloned().unwrap_or((first.clone(), if shown.is_empty() { name.clone() } else { shown }));
            for k in keys {
                same.entry(k).or_insert_with(|| main.clone());
            }
        }
        Ok(Fleet { same })
    }

    pub fn key(&self, ship: &str) -> String {
        let keys = words::ship_keys(ship);
        keys.iter().find_map(|k| self.same.get(k)).map(|(k, _)| k.clone()).or_else(|| keys.into_iter().next()).unwrap_or_default()
    }

    pub fn shown(&self, ship: &str) -> String {
        words::ship_keys(ship).iter().find_map(|k| self.same.get(k)).map_or_else(|| words::ship_name(ship).to_string(), |(_, name)| name.clone())
    }

    pub fn same(&self, a: &str, b: &str) -> bool {
        self.key(a) == self.key(b) || words::same_ship(a, b)
    }

    /// Ship, voyage and kind as one.
    pub fn cost_key(&self, ship: &str, voyage: &str, kind: &str) -> CostKey {
        (self.key(ship), words::voyage_key(voyage), kind.to_string())
    }
}

pub type CostKey = (String, String, String);

pub fn limits(c: &Connection) -> Out<Limits> {
    let v = db::setting(c, "limits")?;
    let d = Limits::default();
    let dec = |k: &str| v[k].as_str().and_then(Dec::of);
    Ok(Limits {
        price: dec("price").unwrap_or(d.price),
        how: v["how"].as_str().map_or(d.how, String::from),
        percent: dec("percent").unwrap_or(d.percent),
        money: v["money"].as_i64().unwrap_or(0),
        base: v["base"].as_str().map_or(d.base, String::from),
        ai: v["ai"].as_bool(),
    })
}

pub fn put_limits(c: &Connection, l: &Limits) -> Out<()> {
    let v = json!({ "price": l.price.to_string(), "how": l.how, "percent": l.percent.to_string(), "money": l.money, "base": l.base, "ai": l.ai });
    Ok(db::put_setting(c, "limits", &v)?)
}

/// What earlier invoices billed for one line of the order.
#[derive(Clone, Copy, Debug, Default)]
pub struct Billed {
    pub qty: Dec,
    pub amount: i64,
    /// How far those amounts may be off because of rounded prices.
    pub slack: Dec,
}

#[derive(Clone, Debug, Default)]
pub struct Earlier {
    pub count: i64,
    /// In the currency of the order. Invoices in another one count only by quantity.
    pub subtotal: i64,
    pub total: i64,
    pub slack: Dec,
    pub lines: HashMap<i64, Billed>,
}

#[derive(Clone, Debug)]
pub struct Twin {
    pub id: i64,
    pub number: String,
    pub same_number: bool,
    pub rejected: bool,
}

#[derive(Clone, Debug)]
pub struct Account {
    pub id: i64,
    pub account: String,
    pub key: String,
    pub how: String,
    pub at: i64,
}

/// An expected cost and what earlier invoices already took of it.
#[derive(Clone, Debug)]
pub struct Expected {
    pub cost: Cost,
    pub before: i64,
}

#[derive(Clone, Debug, Default)]
pub struct World {
    pub order: Option<Order>,
    pub order_missing: bool,
    pub earlier: Earlier,
    pub twins: Vec<Twin>,
    pub accounts: Vec<Account>,
    pub costs: HashMap<CostKey, Expected>,
}

pub fn accounts(c: &Connection, supplier: i64) -> Out<Vec<Account>> {
    Ok(all(c, "SELECT id, account, account_key, how, at FROM accounts WHERE supplier_id = ?1 ORDER BY at DESC, id DESC", [supplier], |r| {
        Ok(Account { id: r.get(0)?, account: r.get(1)?, key: r.get(2)?, how: r.get(3)?, at: r.get(4)? })
    })?)
}

/// Invoices on the same order that came in before this one and were not rejected.
pub fn earlier(c: &Connection, order: &Order, before: i64, sample: bool) -> Out<Earlier> {
    let mut out = Earlier::default();
    let ids = all(c, "SELECT id FROM invoices WHERE order_id = ?1 AND id < ?2 AND state <> 'rejected' AND sample = ?3 ORDER BY id", params![order.id, before, sample], |r| r.get::<_, i64>(0))?;
    for id in ids {
        let Some(v) = model::find(c, id)? else { continue };
        let same = v.currency == order.currency;
        out.count += 1;
        if same {
            out.subtotal = out.subtotal.saturating_add(v.sub_or_sum().or(v.total).unwrap_or(0));
            out.total = out.total.saturating_add(v.total.or_else(|| v.sub_or_sum()).unwrap_or(0));
        }
        for l in &v.lines {
            let slack = num::slack(l.price, l.qty);
            if same {
                out.slack = out.slack.add(slack).unwrap_or(out.slack);
            }
            let Some(on) = l.order_line else { continue };
            let b = out.lines.entry(on).or_default();
            let alike = order.line(on).is_some_and(|o| words::same_unit(&o.unit, &l.unit));
            if alike {
                b.qty = l.signed_qty(&v.currency).and_then(|q| b.qty.add(q)).unwrap_or(b.qty);
            }
            if same {
                b.amount = b.amount.saturating_add(l.net(&v.currency).unwrap_or(0));
                b.slack = b.slack.add(slack).unwrap_or(b.slack);
            }
        }
    }
    Ok(out)
}

fn twins(c: &Connection, v: &Invoice) -> Out<Vec<Twin>> {
    let Some(supplier) = v.supplier_id else { return Ok(vec![]) };
    let key = words::number_key(&v.number);
    let sql = "SELECT id, number, number_key = ?4 AND number_key <> '', state = 'rejected' FROM invoices WHERE supplier_id = ?1 AND sample = ?2 AND id < ?3
               AND ((number_key = ?4 AND number_key <> '') OR (currency = ?5 AND currency <> '' AND total = ?6 AND total <> 0 AND issued = ?7)) ORDER BY id";
    let before = if v.id > 0 { v.id } else { i64::MAX };
    Ok(all(c, sql, params![supplier, v.sample, before, key, v.currency, v.total, v.issued], |r| Ok(Twin { id: r.get(0)?, number: r.get(1)?, same_number: r.get(2)?, rejected: r.get(3)? }))?)
}

/// What each line comes to in the base currency. The lines add up to the whole: what rounding leaves goes to the largest.
pub fn base_lines(v: &Invoice, base: &str) -> Vec<Option<i64>> {
    let Some(rate) = v.rate_into(base) else { return vec![None; v.lines.len()] };
    let nets: Vec<Option<i64>> = v.lines.iter().map(|l| l.net(&v.currency)).collect();
    let into = |n: i128| num::convert(n, &v.currency, rate, base).and_then(|n| i64::try_from(n).ok());
    let mut out: Vec<Option<i64>> = nets.iter().map(|n| into((*n)?.into())).collect();
    let whole = into(nets.iter().flatten().map(|n| i128::from(*n)).sum());
    let sum: i128 = out.iter().flatten().map(|n| i128::from(*n)).sum();
    let largest = (0..out.len()).filter(|i| out[*i].is_some()).max_by_key(|i| (out[*i].map(i64::abs), std::cmp::Reverse(*i)));
    if let (Some(whole), Some(i)) = (whole, largest) {
        out[i] = out[i].and_then(|n| i64::try_from(i128::from(n) + i128::from(whole) - sum).ok());
    }
    out
}

pub fn base_total(v: &Invoice, base: &str) -> Option<i64> {
    num::convert(v.total?.into(), &v.currency, v.rate_into(base)?, base).and_then(|n| i64::try_from(n).ok())
}

/// Each invoice that has lines on the cost `key`, those before invoice `before` only, and what they come to.
pub fn billed_on(c: &Connection, fleet: &Fleet, key: &CostKey, sample: bool, base: &str, before: i64) -> Out<Vec<(Invoice, i64)>> {
    // SQLite lowers only ASCII letters, so another voyage is not told by SQL.
    let sql = "SELECT DISTINCT l.invoice_id FROM invoice_lines l JOIN invoices i ON i.id = l.invoice_id WHERE l.kind = ?1 AND l.kind <> '' AND i.sample = ?2 AND i.state <> 'rejected'
               AND i.id < ?3 AND (?5 OR lower(replace(coalesce(nullif(l.voyage, ''), i.voyage), ' ', '')) = ?4) ORDER BY 1";
    let mut out = vec![];
    for id in all(c, sql, params![key.2, sample, before, key.1, !key.1.is_ascii()], |r| r.get::<_, i64>(0))? {
        let Some(v) = model::find(c, id)? else { continue };
        let amounts = base_lines(&v, base);
        let on: Vec<Option<i64>> = v.lines.iter().zip(amounts).filter(|(l, _)| fleet.cost_key(&v.ship_of(l), &v.voyage_of(l), &l.kind) == *key).map(|(_, a)| a).collect();
        if !on.is_empty() {
            out.push((v, on.into_iter().flatten().fold(0i64, i64::saturating_add)));
        }
    }
    Ok(out)
}

/// The copy of the order with this number, best one of the same supplier.
pub fn order_by_number(c: &Connection, number: &str, supplier: Option<i64>, sample: bool) -> Out<Option<i64>> {
    let key = words::number_key(number);
    if key.is_empty() {
        return Ok(None);
    }
    Ok(one(c, "SELECT id FROM orders WHERE number_key = ?1 AND sample = ?2 ORDER BY supplier_id IS ?3 DESC, id LIMIT 1", params![key, sample, supplier], |r| r.get(0))?)
}

pub fn around(c: &Connection, v: &Invoice, fleet: &Fleet, base: &str) -> Out<World> {
    let before = if v.id > 0 { v.id } else { i64::MAX };
    let order = v.order_id.map(|id| model::order(c, id)).transpose()?.flatten();
    let earlier = order.as_ref().map(|o| earlier(c, o, before, v.sample)).transpose()?.unwrap_or_default();
    let mut costs = HashMap::new();
    if v.lines.iter().any(|l| !l.kind.is_empty()) {
        let known: HashMap<CostKey, Cost> = model::costs(c, Some(v.sample))?.into_iter().map(|x| (fleet.cost_key(&x.ship, &x.voyage, &x.kind), x)).collect();
        for l in v.lines.iter().filter(|l| !l.kind.is_empty()) {
            let key = fleet.cost_key(&v.ship_of(l), &v.voyage_of(l), &l.kind);
            if let Some(cost) = known.get(&key) && !costs.contains_key(&key) {
                let billed = billed_on(c, fleet, &key, v.sample, base, before)?.iter().fold(0i64, |n, (_, a)| n.saturating_add(*a));
                costs.insert(key, Expected { cost: cost.clone(), before: cost.before.saturating_add(billed) });
            }
        }
    }
    Ok(World {
        order_missing: order.is_none() && v.mode == "order" && !v.order_no.is_empty(),
        order,
        earlier,
        twins: twins(c, v)?,
        accounts: v.supplier_id.map(|s| accounts(c, s)).transpose()?.unwrap_or_default(),
        costs,
    })
}

/// A setting of the plugin's own that is no limit.
pub fn folded(c: &Connection) -> Out<bool> {
    Ok(db::setting(c, "folded")? == Value::Bool(true))
}
