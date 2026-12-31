//! What the screen reads about a month as a whole, and closing it: a closed month keeps the answer it was closed with.
use crate::change::Change;
use crate::check::{GROUPS, Month, frozen};
use crate::figures::{self, PAGE};
use crate::rows::{self, Get, Row, load, row};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};
use plugin_kit::now_ms;

/// The month as it is, or as it was closed.
pub struct Seen {
    pub m: Month,
    /// strip, issues, matched, counts and figures.
    pub view: Value,
    /// The closing before the one that holds, to show what has changed since.
    before: Option<Value>,
}

impl Seen {
    pub fn load(c: &Connection, org: i64, month: &str) -> Out<Seen> {
        let m = Month::load(c, org, month)?;
        let last = frozen(m.row.as_ref(), "frozen");
        if m.row.as_ref().is_some_and(|r| r.b("closed")) && let Some(view) = last {
            let before = frozen(m.row.as_ref(), "before");
            return Ok(Seen { m, view, before });
        }
        let mut view = m.view();
        view["figures"] = figures::freeze(&m.figures);
        Ok(Seen { m, view, before: last })
    }

    pub fn closed(&self) -> Value {
        match &self.m.row {
            Some(r) if r.b("closed") => json!({ "at": r["closed_at"], "reason": r["reason"] }),
            _ => Value::Null,
        }
    }

    pub fn figures(&self) -> Vec<Value> {
        figures::shown(&self.view["figures"], self.before.as_ref(), &self.m.reported)
    }

    pub fn left(&self) -> (i64, i64) {
        let n = |k: &str| self.view["counts"][k].as_i64().unwrap_or(0);
        (n("open"), n("waiting"))
    }
}

/// Everything about one month that `state` shows.
pub fn overview(c: &Connection, org: i64, month: &str) -> Out<(Value, Seen)> {
    let seen = Seen::load(c, org, month)?;
    let (m, v) = (&seen.m, &seen.view);
    let out = json!({ "closed": seen.closed(), "month_rev": m.row.as_ref().map_or(0, |r| r.i("rev")), "book_balance": m.book_balance(), "has_data": m.has_data(),
        "strip": v["strip"], "issues": v["issues"], "matched": v["matched"], "counts": v["counts"] });
    Ok((out, seen))
}

/// One line per organization, and the sums of all.
pub fn everyone(c: &Connection, orgs: &[Row], month: &str) -> Out<Value> {
    let mut table = vec![];
    let (mut matched, mut counts) = (json!({}), json!({}));
    let mut any = false;
    let add = |sum: &mut Value, more: &Value| {
        for (k, n) in more.as_object().into_iter().flatten() {
            sum[k] = json!(sum[k].as_i64().unwrap_or(0) + n.as_i64().unwrap_or(0));
        }
    };
    for o in orgs {
        let (v, _) = overview(c, o.i("id"), month)?;
        add(&mut matched, &v["matched"]);
        add(&mut counts, &v["counts"]);
        any |= v["has_data"] == true;
        table.push(json!({ "org": o["id"], "name": o["name"], "owner": o["owner"], "sample": o["sample"], "open": v["counts"]["open"], "waiting": v["counts"]["waiting"],
            "closed": !v["closed"].is_null(), "has_data": v["has_data"], "strip": v["strip"] }));
    }
    Ok(json!({ "closed": null, "month_rev": 0, "book_balance": null, "has_data": any, "strip": [], "issues": [], "matched": matched, "counts": counts, "table": table }))
}

pub fn figures_of(c: &Connection, org: i64, month: &str) -> Rpc {
    let seen = Seen::load(c, org, month)?;
    let (open, waiting) = seen.left();
    Ok(json!({ "figures": seen.figures(), "open": open, "waiting": waiting, "month_rev": seen.m.row.as_ref().map_or(0, |r| r.i("rev")),
        "book_balance": seen.m.book_balance(), "closed": seen.closed(), "no_data": !seen.m.has_data() }))
}

/// Pairs and records that fit. In a closed month they are those of now: nothing in it can have changed.
pub fn matched(c: &Connection, org: i64, month: &str, group: &str) -> Rpc {
    let m = Month::load(c, org, month)?;
    let all = m.fitting(group);
    let mut out = vec![];
    for (table, r) in all.iter().take(PAGE) {
        let links = rows::links_of(c, &m.names, table, r.i("id"))?;
        let link = links.first();
        let (label, sub) = match *table {
            "card_payments" => (r.s("code").to_string(), r.s("store").to_string()),
            "services" => (r.s("user_no").into(), r.s("date").into()),
            _ => (m.names.label(table, r), if r.s("date").is_empty() { r.s("month").into() } else { r.s("date").into() }),
        };
        let amount = match *table {
            "services" => None,
            "card_payments" => m.codes.iter().find(|x| x.code == r.s("code")).map(|x| x.net()),
            _ => Some(r.i("amount")),
        };
        out.push(json!({ "label": label, "sub": sub, "amount": amount, "by": link.map(|l| &l["by"]), "why": link.map(|l| &l["why"]), "link": link.map(|l| &l["id"]), "table": table, "id": r["id"] }));
    }
    Ok(json!({ "rows": out, "more": all.len() > PAGE }))
}

pub fn close(mut ch: Change, reason: &str) -> Rpc {
    if reason.chars().count() > 500 {
        return Err(user("error.too_long"));
    }
    let seen = Seen::load(ch.c, ch.org, &ch.month)?;
    if !seen.closed().is_null() {
        return Err(user("error.closed"));
    }
    if !seen.m.has_data() {
        return Err(user("error.no_data"));
    }
    let (open, waiting) = seen.left();
    let left = open + waiting;
    if left > 0 && reason.is_empty() {
        return Err(user("error.need_reason"));
    }
    let was = match &seen.m.row {
        Some(r) => r.clone(),
        None => {
            let id = ch.add("months", row(json!({ "month": ch.month })))?;
            rows::own(ch.c, "months", ch.org, id)?
        }
    };
    let patch = json!({ "closed": true, "closed_at": now_ms(), "reason": reason, "before": was["frozen"], "frozen": seen.view.to_string() });
    ch.set("months", &was, row(patch))?;
    ch.log(&ch.month, "", "close", json!({ "n": left, "reason": reason }))?;
    ch.done(false)?;
    Ok(json!({ "open": open, "waiting": waiting }))
}

pub fn reopen(mut ch: Change, reason: &str) -> Rpc {
    if reason.is_empty() {
        return Err(user("error.need_reason"));
    }
    if reason.chars().count() > 500 {
        return Err(user("error.too_long"));
    }
    let r = load(ch.c, "months", "WHERE org = ?1 AND month = ?2 AND closed = 1", (ch.org, &ch.month))?.pop().ok_or_else(|| user("error.gone"))?;
    ch.set("months", &r, row(json!({ "closed": false, "closed_at": null, "reason": "" })))?;
    ch.log(&ch.month, "", "reopen", json!({ "reason": reason }))?;
    ch.done(false)?;
    Ok(json!({ "ok": true }))
}

/// 50 lines of the history, the newest first. `key`: of one item only.
pub fn history(c: &Connection, org: i64, month: &str, key: Option<&str>, before: Option<i64>) -> Rpc {
    let mut all = db::all(
        c,
        "SELECT id, at, by, act, vars, key FROM log WHERE org = ?1 AND (month = ?2 OR month = '') AND (?3 IS NULL OR key = ?3) AND id < ?4 ORDER BY id DESC LIMIT 51",
        (org, month, key, before.unwrap_or(i64::MAX)),
        |r| {
            let vars: String = r.get(4)?;
            Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "by": r.get::<_, String>(2)?, "act": r.get::<_, String>(3)?,
                "vars": serde_json::from_str::<Value>(&vars).unwrap_or_default(), "key": r.get::<_, String>(5)? }))
        },
    )?;
    let more = all.len() > 50;
    all.truncate(50);
    Ok(json!({ "rows": all, "more": more }))
}

/// For the card on the desktop: all organizations, and no names of people.
pub fn widget(c: &Connection, orgs: &[Row], month: &str) -> Rpc {
    let mut groups = vec![0; GROUPS.len()];
    let (mut first, mut top) = (vec![], (0, Value::Null));
    let (mut open, mut any) = (0, false);
    for o in orgs {
        let (v, _) = overview(c, o.i("id"), month)?;
        any |= v["has_data"] == true;
        let mut mine = 0;
        for i in v["issues"].as_array().into_iter().flatten().filter(|i| i["state"] == "open") {
            mine += 1;
            if let Some(n) = GROUPS.iter().position(|g| i["group"] == *g) {
                groups[n] += 1;
            }
            let mut vars = i["vars"].clone();
            if let Some(vars) = vars.as_object_mut() {
                for private in ["name", "no", "payer", "memo", "user_no", "summary", "candidates", "parts"] {
                    if private != "no" || i["kind"] != "approval" {
                        vars.remove(private);
                    }
                }
            }
            first.push(json!({ "kind": i["kind"], "group": i["group"], "amount": i["amount"], "vars": vars }));
        }
        open += mine;
        if mine > top.0 {
            top = (mine, o["name"].clone());
        }
    }
    first.sort_by_key(|i| GROUPS.iter().position(|g| i["group"] == *g));
    first.truncate(5);
    let groups: Vec<Value> = GROUPS.iter().zip(groups).filter(|(_, n)| *n > 0).map(|(g, n)| json!({ "group": g, "open": n })).collect();
    Ok(json!({ "rev": db::rev(c)?, "month": month, "has_data": any, "open": open, "groups": groups, "first": first, "orgs": orgs.len(), "top_org": if orgs.len() > 1 { top.1 } else { Value::Null } }))
}

/// How many rows a file brought in, whether they were touched since, and the closed month that keeps them.
pub fn batches(c: &Connection, org: i64) -> Rpc {
    let mut out = vec![];
    for b in load(c, "batches", "WHERE org = ?1 ORDER BY id DESC LIMIT 100", [org])? {
        let (touched, blocked) = if b.b("undone") { (0, None) } else { of_batch(c, &b)? };
        out.push(json!({ "id": b["id"], "file": b["file"], "kind": b["kind"], "rows": b["rows"], "at": b["at"], "undone": b["undone"], "touched": touched, "blocked": blocked }));
    }
    Ok(json!({ "rows": out }))
}

pub fn of_batch(c: &Connection, b: &Row) -> Out<(i64, Option<String>)> {
    let (id, kind, org) = (b.i("id"), b.s("kind"), b.i("org"));
    rows::table(kind)?;
    let paired = match kind {
        "share_entries" => "OR EXISTS (SELECT 1 FROM links l WHERE l.kind = 'share' AND l.row = r.id AND (l.by <> 'auto' OR l.undone = 1))",
        "vouchers" => "OR EXISTS (SELECT 1 FROM links l WHERE l.kind = 'book' AND l.row = r.id AND (l.by <> 'auto' OR l.undone = 1))",
        "bank_txs" => "OR EXISTS (SELECT 1 FROM links l WHERE l.tx = r.id AND (l.by <> 'auto' OR l.undone = 1))",
        _ => "",
    };
    let sql = format!("SELECT count(*) FROM {kind} r WHERE r.batch = ?1 AND (EXISTS (SELECT 1 FROM corrections x WHERE x.tbl = ?2 AND x.row = r.id) {paired})");
    let touched = db::count(c, &sql, (id, kind))?;
    let closed: Vec<String> = db::all(c, "SELECT month FROM months WHERE org = ?1 AND closed = 1 ORDER BY month", [org], |r| r.get(0))?;
    let mut blocked = None;
    if !closed.is_empty() {
        for r in load(c, kind, "WHERE batch = ?1", [id])? {
            if let Some(m) = rows::counts_in(c, kind, &r)?.filter(|m| closed.contains(m)) {
                blocked = Some(m);
                break;
            }
        }
    }
    Ok((touched, blocked))
}

