//! What runs short, how much of it to order, and the lowest and highest stock that keep it from running short.
use crate::cx::{Cx, id_of, number_of};
use crate::orders::field::{self, yes_or_no};
use crate::orders::{self, MOST_LINES, cards_into, scopes};
use crate::vendors::{self, MAIN, given};
use crate::{calc, dates, items, stock, undo};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashSet;

pub fn call(cx: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        "list" => list(cx, a),
        "info" => info(cx, a),
        "suggest" => suggest(cx, a),
        "forecast" => forecast(cx, a),
        "order" => order(cx, a),
        "set" => set(cx, a),
        "snooze" => snooze(cx, a),
        _ => Err(not_found(name)),
    }
}

/// An item with a lowest stock.
pub struct Need {
    pub item_id: i64,
    pub qty: i64,
    pub vendor_id: Option<i64>,
    pub auto: bool,
    pub sample: bool,
    snoozed: bool,
    category: String,
    /// How much of the lowest stock is missing, 1 for all of it.
    lack: f64,
    pub json: Value,
}

impl Need {
    fn short(&self) -> bool {
        self.qty > 0 && !self.snoozed
    }
}

/// Every item with a rule, or one of them. What is short comes first, the emptiest at the top.
fn needs(cx: &Cx, item: Option<i64>, days: i64) -> Out<Vec<Need>> {
    let levels = stock::levels(cx, item.as_ref().map(std::slice::from_ref), days)?;
    let sql = format!(
        "SELECT i.id, i.name, i.code, i.category, i.unit, i.sample, i.other_stock, i.other_day, r.min_qty, r.max_qty, r.multiple, r.auto, r.snoozed_to, v.id, coalesce(v.name, '')
         FROM rules r JOIN items i ON i.id = r.item_id LEFT JOIN vendors v ON v.id = {MAIN} WHERE {} ORDER BY i.name, i.id",
        if item.is_some() { "i.id = ?1" } else { "?1 IS NULL AND i.hidden = 0" }
    );
    let today = cx.day();
    let mut out = db::all(cx.c, &sql, [item], |r| {
        let id: i64 = r.get(0)?;
        let level = levels.get(&id).copied().unwrap_or_default();
        let (min, max, multiple): (i64, i64, i64) = (r.get(8)?, r.get(9)?, r.get(10)?);
        let (auto, snoozed_to, vendor_id): (bool, String, Option<i64>) = (r.get(11)?, r.get(12)?, r.get(13)?);
        let (category, sample): (String, bool) = (r.get(3)?, r.get(5)?);
        let will = level.forecast() + level.drafted;
        let qty = calc::short(will, min, max, multiple);
        let json = json!({ "item_id": id, "name": r.get::<_, String>(1)?, "code": r.get::<_, String>(2)?, "category": category, "unit": r.get::<_, String>(4)?, "stock": level.stock, "forecast": level.forecast(),
            "drafted": level.drafted, "min": min, "max": max, "multiple": multiple, "auto": auto, "snoozed_to": snoozed_to, "qty": qty, "vendor_id": vendor_id, "vendor": r.get::<_, String>(14)?,
            "other": items::other(level.stock, r.get(6)?, &r.get::<_, String>(7)?), "sample": sample });
        Ok(Need { item_id: id, qty, vendor_id, auto, sample, snoozed: snoozed_to > today, category, lack: if qty > 0 { (min - will) as f64 / min.max(1) as f64 } else { -1.0 }, json })
    })?;
    out.sort_by(|a, b| b.lack.total_cmp(&a.lack));
    Ok(out)
}

/// What is short now, the emptiest first.
pub fn short(cx: &Cx, days: i64) -> Out<Vec<Need>> {
    Ok(needs(cx, None, days)?.into_iter().filter(Need::short).collect())
}

pub fn list(cx: &Cx, a: &Value) -> Rpc {
    let all = needs(cx, None, items::ahead(a)?)?;
    let count = |f: &dyn Fn(&Need) -> bool| all.iter().filter(|n| f(n)).count();
    let n = json!({ "short": count(&Need::short), "all": all.len(), "auto": count(&|n| n.auto), "manual": count(&|n| !n.auto), "snoozed": count(&|n| n.snoozed) });
    let category = s(a, "category");
    let show = s(a, "show");
    let mut categories: Vec<&str> = all.iter().map(|n| n.category.as_str()).filter(|c| !c.is_empty()).collect();
    categories.sort_unstable();
    categories.dedup();
    let rows: Vec<&Value> = all
        .iter()
        .filter(|n| match show.as_str() {
            "all" => true,
            "auto" => n.auto,
            "manual" => !n.auto,
            "snoozed" => n.snoozed,
            _ => n.short(),
        })
        .filter(|n| category.is_empty() || n.category == category)
        .map(|n| &n.json)
        .collect();
    Ok(json!({ "n": n, "no_vendor": count(&|n| n.short() && n.vendor_id.is_none()), "categories": categories, "more": rows.len() > 500, "rows": &rows[..rows.len().min(500)] }))
}

fn row(cx: &Cx, item: i64, days: i64) -> Rpc {
    needs(cx, Some(item), days)?.pop().map(|n| n.json).ok_or_else(|| user("error.no_rule"))
}

fn info(cx: &Cx, a: &Value) -> Rpc {
    let (id, days) = (id_of(a, "item_id")?, items::ahead(a)?);
    let item = row(cx, id, days)?;
    let today = cx.day();
    let qty = item["qty"].as_i64().unwrap_or(0);
    let lead = match item["vendor_id"].as_i64() {
        Some(vendor) => vendors::pick(cx.c, vendor, id, qty, &today, 0)?.lead_days,
        None => 0,
    };
    let sql = "SELECT v.id, v.name, (SELECT max(o.confirmed_day) FROM order_lines l JOIN orders o ON o.id = l.order_id WHERE l.item_id = ?1 AND o.vendor_id = v.id AND o.state = 'order')
               FROM vendors v WHERE v.id IN (SELECT vendor_id FROM prices WHERE item_id = ?1) OR v.id = (SELECT vendor_id FROM items WHERE id = ?1) ORDER BY v.name, v.id";
    let mut sellers = vec![];
    for (vendor, name, last) in db::all(cx.c, sql, [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))? {
        let entries = vendors::entries(cx.c, vendor, Some(id))?;
        let least = vendors::least(&entries);
        let pick = vendors::pick_from(cx.c, &entries, vendor, id, qty.max(least), &today, 0)?;
        sellers.push(json!({ "vendor_id": vendor, "vendor": name, "price": vendors::net(pick.price, pick.discount), "min_qty": least, "lead_days": pick.lead_days, "last_day": last.unwrap_or_default(),
            "main": item["vendor_id"].as_i64() == Some(vendor) }));
    }
    let after = |n: i64| dates::text(dates::plus(cx.today, n));
    Ok(json!({ "item": item, "path": { "today": today, "deadline": today, "lead_days": lead, "arrival": after(lead), "days": days, "until": after(days) }, "suggest": suggest(cx, a)?, "vendors": sellers }))
}

/// The lowest and highest stock that a need asks for. What is not given is taken from the rule of the item.
fn suggest(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "item_id")?;
    let sql = format!("SELECT r.basis, r.pct, r.daily, r.min_days, r.gap_days, r.min_qty, r.max_qty, {MAIN} FROM items i LEFT JOIN rules r ON r.item_id = i.id WHERE i.id = ?1");
    let kept = db::one(cx.c, &sql, [id], |r| {
        let number = |n: usize, none: i64| Ok::<i64, plugin_kit::rusqlite::Error>(r.get::<_, Option<i64>>(n)?.unwrap_or(none));
        Ok((r.get::<_, Option<String>>(0)?.unwrap_or_else(|| "d30".into()), [number(1, 100)?, number(2, 0)?, number(3, 7)?, number(4, 14)?, number(5, 0)?, number(6, 0)?], r.get::<_, Option<i64>>(7)?))
    })?;
    let (basis, [pct, daily, min_days, gap_days, min, max], vendor) = kept.ok_or_else(|| user("error.gone"))?;
    let number = |name: &str, kept: i64, most: i64| if a[name].is_null() { Ok(kept) } else { number_of(&a[name], 0, most) };
    let basis = if a["basis"].is_null() { basis } else { basis_of(&a["basis"])? };
    let (pct, min_days, gap_days) = (number("pct", pct, 999)?, number("min_days", min_days, 999)?, number("gap_days", gap_days, 999)?);
    let daily = number("daily", daily, 999_999_999_000)?;
    let lead = match vendor {
        Some(vendor) => vendors::pick(cx.c, vendor, id, 0, &cx.day(), 0)?.lead_days,
        None => 0,
    };
    let (used, months) = match dates::basis(&basis, cx.today) {
        Some((from, to, months)) => (stock::used(cx.c, Some(id), from, to)?.get(&id).copied().unwrap_or(0), months),
        // A need written for one day, as one month of it.
        None => (daily, (16, 487)),
    };
    let own = basis == "own";
    let pct_used = if own { 100 } else { pct };
    let none = calc::daily(used, months, pct_used) == 0;
    let (min, max) = if none { (min, max) } else { calc::min_max(used, months, pct_used, min_days, gap_days) };
    let covers = match min_days.cmp(&lead) {
        std::cmp::Ordering::Less => "shorter",
        std::cmp::Ordering::Equal => "same",
        std::cmp::Ordering::Greater => "longer",
    };
    Ok(json!({ "basis": basis, "pct": pct, "daily": if own { daily } else { calc::daily(used, months, pct) }, "min_days": min_days, "gap_days": gap_days, "min": min, "max": max, "covers": covers, "none": none }))
}

fn basis_of(v: &Value) -> Out<String> {
    let basis = v.as_str().unwrap_or_default();
    if basis == "own" || dates::BASES.contains(&basis) { Ok(basis.into()) } else { Err(user("error.basis")) }
}

/// The stock of an item after each thing that comes or goes.
fn forecast(cx: &Cx, a: &Value) -> Rpc {
    let (id, days) = (id_of(a, "item_id")?, items::ahead(a)?);
    let unit: String = db::one(cx.c, "SELECT unit FROM items WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    let (today, until) = (cx.day(), dates::text(dates::plus(cx.today, days)));
    let mut qty = stock::levels(cx, Some(&[id]), days)?.get(&id).map_or(0, |l| l.stock);
    let mut points = vec![json!({ "day": today, "qty": qty, "change": 0, "why": "stock", "ref": "" })];
    let sql = "SELECT max(r.due, ?2) AS day, rl.due_qty, 'receipt' AS why, r.number FROM order_lines l JOIN receipt_lines rl ON rl.order_line_id = l.id JOIN receipts r ON r.id = rl.receipt_id
                 WHERE l.item_id = ?1 AND r.state = 'open' AND r.due <= ?3
               UNION ALL SELECT day, sum(qty), 'use', '' FROM moves WHERE item_id = ?1 AND kind = 'use' AND day > ?2 AND day <= ?3 GROUP BY day
               ORDER BY day, why LIMIT 1500";
    for (day, change, why, number) in db::all(cx.c, sql, params![id, today, until], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))? {
        qty += change;
        points.push(json!({ "day": day, "qty": qty, "change": change, "why": why, "ref": number }));
    }
    Ok(json!({ "unit": unit, "points": points }))
}

fn order(cx: &Cx, a: &Value) -> Rpc {
    let days = items::ahead(a)?;
    let Some(asked) = a["items"].as_array() else { return put(cx, short(cx, days)?.iter().map(|n| (n.item_id, n.vendor_id, n.qty))) };
    if asked.is_empty() || asked.len() > 1_000 {
        return Err(user("error.nothing_chosen"));
    }
    let known = needs(cx, None, days)?;
    let mut rows = vec![];
    let mut seen = HashSet::new();
    for ask in asked {
        let id = id_of(ask, "item_id")?;
        if !seen.insert(id) {
            continue;
        }
        let need = known.iter().find(|n| n.item_id == id);
        let vendor = db::one(cx.c, &format!("SELECT {MAIN} FROM items i WHERE i.id = ?1"), [id], |r| r.get::<_, Option<i64>>(0))?.ok_or_else(|| user("error.gone"))?;
        let qty = if ask["qty"].is_null() { need.map_or(0, |n| n.qty) } else { number_of(&ask["qty"], 1, 999_999_999_000)? };
        if asked.len() == 1 && vendor.is_none() {
            return Err(user("error.no_vendor"));
        }
        if qty > 0 {
            rows.push((id, vendor, qty));
        }
    }
    put(cx, rows.into_iter())
}

/// What a rule puts into drafts by itself. The example is left alone.
pub fn order_auto(cx: &Cx, days: i64) -> Out<Option<Value>> {
    let rows: Vec<_> = short(cx, days)?.iter().filter(|n| n.auto && !n.sample && n.vendor_id.is_some()).map(|n| (n.item_id, n.vendor_id, n.qty)).collect();
    if rows.is_empty() { Ok(None) } else { put(cx, rows.into_iter()).map(Some) }
}

/// Item, vendor and quantity go into the newest draft of the vendor, or a new one.
fn put(cx: &Cx, rows: impl Iterator<Item = (i64, Option<i64>, i64)>) -> Rpc {
    let mut vendors: Vec<(i64, Vec<(i64, i64)>)> = vec![];
    let (mut n, mut no_vendor) = (0, 0);
    for (item, vendor, qty) in rows {
        let Some(vendor) = vendor else {
            no_vendor += 1;
            continue;
        };
        n += 1;
        match vendors.iter_mut().find(|v| v.0 == vendor) {
            Some(v) => v.1.push((item, qty)),
            None => vendors.push((vendor, vec![(item, qty)])),
        }
    }
    if n + no_vendor == 0 {
        return Err(user("error.nothing_short"));
    }
    let mut drafts = std::collections::HashMap::new();
    for (vendor, _) in &vendors {
        let sql = "SELECT o.id, (SELECT count(*) FROM order_lines l WHERE l.order_id = o.id) FROM orders o WHERE o.vendor_id = ?1 AND o.state = 'draft' ORDER BY o.id DESC LIMIT 1";
        if let Some(draft) = db::one(cx.c, sql, [vendor], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            drafts.insert(*vendor, draft);
        }
    }
    let there: Vec<i64> = drafts.values().map(|d| d.0).collect();
    let before = undo::before(cx.c, &scopes(cx, &there)?)?;
    let mut out = vec![];
    for (vendor, items) in &vendors {
        let name: Option<String> = db::one(cx.c, "SELECT name FROM vendors WHERE id = ?1", [vendor], |r| r.get(0))?;
        let mut rest = &items[..];
        while !rest.is_empty() {
            let (id, lines) = match drafts.remove(vendor) {
                Some(draft) if draft.1 < MOST_LINES => draft,
                _ => (orders::create(cx, *vendor, cx.who == "auto")?, 0),
            };
            let (now, later) = rest.split_at(rest.len().min((MOST_LINES - lines) as usize));
            cards_into(cx, id, now)?;
            out.push(json!({ "id": id, "number": orders::load(cx.c, id)?.number, "vendor": name, "n": now.len() }));
            rest = later;
        }
    }
    db::bump(cx.c)?;
    let ids: Vec<i64> = out.iter().filter_map(|o| o["id"].as_i64()).collect();
    Ok(json!({ "orders": out, "n": n, "no_vendor": no_vendor, "undo": undo::keep(cx.c, before, &scopes(cx, &ids)?)? }))
}

const RULE: [(&str, &str); 9] = [
    ("min", "min_qty"),
    ("max", "max_qty"),
    ("multiple", "multiple"),
    ("auto", "auto"),
    ("basis", "basis"),
    ("pct", "pct"),
    ("daily", "daily"),
    ("min_days", "min_days"),
    ("gap_days", "gap_days"),
];

fn set(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "item_id")?;
    vendors::sample_of(cx.c, "items", id)?;
    let fields = given(a, &RULE.map(|r| r.0), |name, v| {
        Ok(match name {
            "auto" => yes_or_no(v)?,
            "basis" => json!(basis_of(v)?),
            "pct" | "min_days" | "gap_days" => json!(number_of(v, 0, 999)?),
            _ => json!(number_of(v, 0, 999_999_999_000)?),
        })
    })?;
    let new = cx.c.execute("INSERT INTO rules (item_id) VALUES (?1) ON CONFLICT DO NOTHING", [id])? > 0;
    let column = |name: &str| RULE.iter().find(|r| r.0 == name).map_or("", |r| r.1);
    let fields: Vec<(&str, Value)> = fields.into_iter().map(|(name, v)| (column(name), v)).collect();
    let mut as_stored = json!({ "force": a["force"] == true || new, "was": {} });
    for (name, stored) in RULE {
        if let Some(was) = a["was"].get(name) {
            as_stored["was"][stored] = was.clone();
        }
    }
    if let Some(mut clash) = field::save(cx.c, "rules", "item_id", id, &fields, &as_stored)? {
        let name = RULE.iter().find(|r| clash["clash"]["field"] == r.1).map_or("", |r| r.0);
        clash["clash"]["field"] = json!(name);
        return Ok(clash);
    }
    db::bump(cx.c)?;
    Ok(json!({ "row": row(cx, id, items::ahead(&json!({ "days": a["days"] }))?)? }))
}

fn snooze(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "item_id")?;
    let until = dates::or_none(a["until"].as_str().unwrap_or_default())?;
    if cx.c.execute("UPDATE rules SET snoozed_to = ?2 WHERE item_id = ?1", params![id, until])? == 0 {
        return Err(user("error.no_rule"));
    }
    db::bump(cx.c)?;
    Ok(json!({ "row": row(cx, id, items::ahead(a)?)? }))
}
