//! The list of invoices with its numbers, and the short lists of the widgets.
use crate::dates;
use crate::model;
use crate::num::{self, Dec, money_text};
use crate::world::{self, Fleet};
use chrono::NaiveDate;
use plugin_kit::db::{self, all, count};
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{self, Value, json};
use std::cmp::{Ordering, Reverse};
use std::collections::BTreeMap;

/// What the list needs of an invoice. Its result was stored by `recheck`.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: i64,
    pub number: String,
    pub received: String,
    pub issued: Option<String>,
    pub supplier: Option<(i64, String)>,
    pub ship: String,
    pub currency: String,
    pub total: Option<i64>,
    pub base: Option<i64>,
    pub state: String,
    pub result: String,
    pub due: Option<String>,
    pub days: Option<i64>,
    pub reading: String,
    pub error: String,
    pub file: Option<String>,
    pub sample: bool,
    reasons: String,
}

impl Row {
    fn open(&self) -> bool {
        self.state == "new" || self.state == "hold"
    }

    fn late(&self) -> bool {
        self.open() && self.days.is_some_and(|d| d < 0)
    }

    pub fn needs_look(&self) -> bool {
        self.open() && (self.result == "look" || self.result == "stop")
    }

    fn age(&self) -> &'static str {
        match self.days {
            None => "none",
            Some(d) if d < 0 => "late",
            Some(d) if d <= 7 => "week",
            Some(d) if d <= 30 => "month",
            _ => "later",
        }
    }

    pub fn why(&self) -> Vec<model::Reason> {
        model::reasons(&self.reasons)
    }

    pub fn json(&self, base: &str) -> Value {
        let reasons: Vec<Value> = serde_json::from_str(&self.reasons).unwrap_or_default();
        json!({ "id": self.id, "number": self.number, "received": self.received, "issued": self.issued, "supplier": self.supplier.as_ref().map(|(id, name)| json!({ "id": id, "name": name })),
            "ship": self.ship, "currency": self.currency, "total": self.total.map(|n| money_text(n.into(), &self.currency)), "base_total": self.base.map(|n| money_text(n.into(), base)),
            "state": self.state, "result": self.result, "due": self.due, "days": self.days, "late": self.late(), "reading": self.reading, "error": self.error, "file": self.file,
            "sample": self.sample, "refund": self.total.is_some_and(|n| n < 0), "first": reasons.first(), "reasons": reasons.len() })
    }
}

pub fn rows(c: &Connection, today: NaiveDate) -> Out<Vec<Row>> {
    let (limits, fleet) = (world::limits(c)?, Fleet::load(c)?);
    let sql = "SELECT i.id, i.number, i.received, i.issued, i.supplier_id, s.name, i.ship, i.currency, i.total, i.rate, i.state, i.result, i.due, i.reading, i.read_error, i.sample, i.reasons,
               (SELECT f.name FROM files f WHERE f.invoice_id = i.id AND f.what = 'invoice' ORDER BY f.id LIMIT 1) FROM invoices i LEFT JOIN suppliers s ON s.id = i.supplier_id";
    Ok(all(c, sql, [], |r| {
        let (currency, total): (String, Option<i64>) = (r.get(7)?, r.get(8)?);
        let rate = if currency == limits.base { Some(Dec::int(1)) } else { r.get::<_, Option<String>>(9)?.and_then(|t| Dec::of(&t)) };
        let base = total.zip(rate).filter(|_| !currency.is_empty()).and_then(|(n, rate)| num::convert(n.into(), &currency, rate, &limits.base)).and_then(|n| i64::try_from(n).ok());
        let due: Option<String> = r.get(12)?;
        Ok(Row {
            id: r.get(0)?, number: r.get(1)?, received: r.get(2)?, issued: r.get(3)?, supplier: r.get::<_, Option<i64>>(4)?.zip(r.get(5)?), ship: fleet.shown(&r.get::<_, String>(6)?), currency, total, base,
            state: r.get(10)?, result: r.get(11)?, days: due.as_deref().and_then(|d| dates::left(d, today)), due, reading: r.get(13)?, error: r.get(14)?, file: r.get(17)?, sample: r.get(15)?, reasons: r.get(16)?,
        })
    })?)
}

/// The rows a filter leaves, in the order of the list.
pub fn filtered(c: &Connection, f: &Value, all_rows: &[Row]) -> Out<Vec<Row>> {
    let s = |k: &str| f[k].as_str().unwrap_or_default().trim().to_string();
    let (q, state, result, ship, age) = (s("q").to_lowercase(), s("state"), s("result"), s("ship"), s("age"));
    let supplier = f["supplier"].as_i64().or_else(|| s("supplier").parse().ok());
    let late = f["late"] == true;
    let in_lines: Vec<i64> = if q.is_empty() {
        vec![]
    } else {
        all(c, "SELECT invoice_id, text, part_no FROM invoice_lines", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
            .into_iter().filter(|(_, text, part)| text.to_lowercase().contains(&q) || part.to_lowercase().contains(&q)).map(|(id, _, _)| id).collect()
    };
    let has = |t: &str| t.to_lowercase().contains(&q);
    let fits = |r: &&Row| {
        (q.is_empty() || has(&r.number) || r.supplier.as_ref().is_some_and(|(_, n)| has(n)) || has(&r.ship) || r.file.as_deref().is_some_and(has) || in_lines.contains(&r.id))
            && (state.is_empty() || (state == "open" && r.open()) || r.state == state)
            && (result.is_empty() || if result == "look" { r.needs_look() } else { r.result == result })
            && supplier.is_none_or(|id| r.supplier.as_ref().is_some_and(|(x, _)| *x == id))
            && (ship.is_empty() || r.ship == ship)
            && (!late || r.late())
            && (age.is_empty() || (r.open() && r.age() == age))
    };
    let mut rows: Vec<Row> = all_rows.iter().filter(fits).cloned().collect();
    let (by, down) = (s("sort"), f["dir"] == "desc");
    rows.sort_by(|a, b| {
        let unread = |r: &Row| r.reading.is_empty();
        unread(a).cmp(&unread(b)).then_with(|| {
            let o = if by.is_empty() { usual(a, b) } else { sorted(&by, a, b, down) };
            o.then_with(|| b.id.cmp(&a.id))
        })
    });
    Ok(rows)
}

/// Open ones first, the most pressing result first, then the newest.
fn usual(a: &Row, b: &Row) -> Ordering {
    let result = |r: &Row| ["stop", "look", "none", "ok"].iter().position(|x| *x == r.result);
    let key = |r: &Row| (!r.open(), if r.open() { result(r) } else { None }, Reverse(r.received.clone()));
    key(a).cmp(&key(b))
}

/// What is empty stays at the end in both directions.
fn sorted(by: &str, a: &Row, b: &Row, down: bool) -> Ordering {
    fn put<T: Ord>(a: Option<T>, b: Option<T>, down: bool) -> Ordering {
        match (a, b) {
            (Some(a), Some(b)) if down => b.cmp(&a),
            (Some(a), Some(b)) => a.cmp(&b),
            (a, b) => b.is_some().cmp(&a.is_some()),
        }
    }
    let text = |t: &str| Some(t.to_lowercase()).filter(|t| !t.is_empty());
    let state = |r: &Row| ["new", "hold", "rejected", "approved"].iter().position(|s| *s == r.state);
    match by {
        "number" => put(text(&a.number), text(&b.number), down),
        "received" => put(Some(&a.received), Some(&b.received), down),
        "issued" => put(a.issued.as_ref(), b.issued.as_ref(), down),
        "supplier" => put(a.supplier.as_ref().map(|s| s.1.to_lowercase()), b.supplier.as_ref().map(|s| s.1.to_lowercase()), down),
        "ship" => put(text(&a.ship), text(&b.ship), down),
        "total" => put(a.total.map(|n| num::money_dec(n.into(), &a.currency)), b.total.map(|n| num::money_dec(n.into(), &b.currency)), down),
        "base" => put(a.base, b.base, down),
        "state" => put(state(a), state(b), down),
        "due" => put(a.due.as_ref(), b.due.as_ref(), down),
        _ => Ordering::Equal,
    }
}

fn sum<'a>(rows: impl Iterator<Item = &'a Row>) -> i128 {
    rows.filter_map(|r| r.base).map(i128::from).sum()
}

/// The numbers above and below the list. They count the person's own invoices, or the sample as long as there is nothing else.
pub fn figures(c: &Connection, all_rows: &[Row]) -> Rpc {
    let base = world::limits(c)?.base;
    let mine = all_rows.iter().any(|r| !r.sample);
    let own: Vec<&Row> = all_rows.iter().filter(|r| r.sample != mine && r.reading.is_empty()).collect();
    let money = |n: i128| money_text(n, &base);
    let of = |state: &'static str| own.iter().copied().filter(move |r| r.state == state);
    let tile = |state: &'static str| json!({ "n": of(state).count(), "amount": money(sum(of(state))) });
    let open = || own.iter().copied().filter(|r| r.open());
    let ages: Vec<Value> = ["late", "week", "month", "later", "none"].iter().map(|k| {
        let of = || open().filter(move |r| r.age() == *k);
        json!({ "key": k, "n": of().count(), "amount": money(sum(of())) })
    }).collect();
    let mut by: BTreeMap<(String, i64), Vec<&Row>> = BTreeMap::new();
    for r in &own {
        if let Some((id, name)) = &r.supplier {
            by.entry((name.to_lowercase(), *id)).or_default().push(r);
        }
    }
    let states = ["new", "hold", "rejected", "approved"];
    let line = |of: &[&Row]| {
        let mut out: serde_json::Map<String, Value> = states.iter().map(|s| ((*s).to_string(), json!(money(sum(of.iter().copied().filter(|r| r.state == *s)))))).collect();
        out.insert("total".into(), json!(money(sum(of.iter().copied()))));
        out
    };
    let suppliers: Vec<Value> = by.iter().map(|((_, id), of)| {
        let mut out = line(of);
        out.insert("id".into(), json!(id));
        out.insert("name".into(), json!(of[0].supplier.as_ref().map(|s| &s.1)));
        Value::Object(out)
    }).collect();
    Ok(json!({ "figures": if mine { "mine" } else { "sample" }, "base": base, "no_rate": own.iter().filter(|r| r.total.is_some() && r.base.is_none()).count(),
        "tiles": { "new": tile("new"), "hold": tile("hold"), "rejected": tile("rejected"), "approved": tile("approved"),
            "look": { "n": own.iter().filter(|r| r.needs_look()).count() }, "late": { "n": own.iter().filter(|r| r.late()).count() } },
        "ages": ages, "suppliers": suppliers, "sum": line(&own) }))
}

pub fn list(c: &Connection, f: &Value) -> Rpc {
    let every = rows(c, dates::today())?;
    let found = filtered(c, f, &every)?;
    let (offset, limit) = (f["offset"].as_u64().unwrap_or(0) as usize, f["limit"].as_u64().unwrap_or(100).clamp(1, 5000) as usize);
    let mut out = figures(c, &every)?;
    let base = out["base"].as_str().unwrap_or_default().to_string();
    out["rows"] = found.iter().skip(offset).take(limit).map(|r| r.json(&base)).collect();
    out["count"] = json!(found.len());
    out["more"] = json!(found.len() > offset.saturating_add(limit));
    Ok(out)
}

/// The invoices before and after one in a list, and the next one nobody has decided.
pub fn near(c: &Connection, f: &Value, id: i64) -> Out<(Option<i64>, Option<i64>, Option<i64>)> {
    let every = rows(c, dates::today())?;
    let mut found = filtered(c, f, &every)?;
    let mut at = found.iter().position(|r| r.id == id);
    if at.is_none() {
        // Decided just now, or opened from somewhere else: its place in the whole list.
        found = filtered(c, &json!({}), &every)?;
        at = found.iter().position(|r| r.id == id);
    }
    let Some(at) = at else { return Ok((None, None, None)) };
    let next_new = found[at + 1..].iter().chain(&found[..at]).find(|r| r.state == "new" && r.reading.is_empty()).map(|r| r.id);
    Ok((at.checked_sub(1).map(|i| found[i].id), found.get(at + 1).map(|r| r.id), next_new))
}

pub fn widgets(c: &Connection) -> Rpc {
    let every = rows(c, dates::today())?;
    let mine = every.iter().any(|r| !r.sample);
    let own: Vec<Row> = filtered(c, &json!({}), &every)?.into_iter().filter(|r| r.sample != mine && r.open() && r.reading.is_empty()).collect();
    let base = world::limits(c)?.base;
    let part = |of: Vec<&Row>| json!({ "n": of.len(), "rows": of.iter().take(8).map(|r| r.json(&base)).collect::<Vec<_>>() });
    let mut due: Vec<&Row> = own.iter().filter(|r| r.days.is_some_and(|d| d <= 7)).collect();
    due.sort_by_key(|r| r.days);
    Ok(json!({ "review": part(own.iter().filter(|r| r.needs_look()).collect()), "due": part(due), "base": base }))
}

/// What every tab of the screen uses.
pub fn state(c: &Connection) -> Rpc {
    let (limits, fleet) = (world::limits(c)?, Fleet::load(c)?);
    let texts = |sql: &str| all(c, sql, [], |r| r.get::<_, String>(0));
    let mut ships: Vec<String> = texts("SELECT ship FROM orders UNION SELECT ship FROM costs UNION SELECT ship FROM invoices UNION SELECT ship FROM invoice_lines")?.iter().filter(|s| !s.is_empty()).map(|s| fleet.shown(s)).collect();
    ships.sort();
    ships.dedup_by_key(|s| fleet.key(s));
    let mut currencies: Vec<String> = ["USD", "EUR", "JPY", "KRW", "SGD", "GBP", "CNY", "NOK", "DKK", "AED"].map(String::from).to_vec();
    for cur in texts("SELECT currency FROM invoices UNION SELECT currency FROM orders")? {
        if !cur.is_empty() && !currencies.contains(&cur) {
            currencies.push(cur);
        }
    }
    let kinds = all(c, "SELECT key, name FROM kinds ORDER BY name", [], |r| Ok(json!({ "key": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)? })))?;
    let suppliers = all(c, "SELECT id, name, currency, terms FROM suppliers ORDER BY name COLLATE NOCASE", [], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "currency": r.get::<_, Option<String>>(2)?, "terms": r.get::<_, Option<String>>(3)? }))
    })?;
    let any = |sample: bool| {
        let sql = "SELECT EXISTS (SELECT 1 FROM invoices WHERE sample = ?1) OR EXISTS (SELECT 1 FROM orders WHERE sample = ?1) OR EXISTS (SELECT 1 FROM costs WHERE sample = ?1)";
        count(c, sql, params![sample]).map(|n| n > 0)
    };
    Ok(json!({ "rev": db::rev(c)?, "today": dates::iso(dates::today()), "base": limits.base, "has": { "mine": any(false)?, "sample": any(true)? }, "ai": limits.ai, "folded": world::folded(c)?,
        "kinds": kinds, "ships": ships, "voyages": texts("SELECT voyage FROM costs WHERE voyage <> '' UNION SELECT voyage FROM invoices WHERE voyage <> '' UNION SELECT voyage FROM invoice_lines WHERE voyage <> '' ORDER BY 1 DESC")?,
        "suppliers": suppliers, "currencies": currencies }))
}
