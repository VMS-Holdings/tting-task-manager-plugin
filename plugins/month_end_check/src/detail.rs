//! What the screen shows of one item and of one table of data. `call` of the screen and the reading tools come here.
use crate::check::{Code, Month};
use crate::close::Seen;
use crate::figures::{self, PAGE};
use crate::link::{self, draft};
use crate::read::{self, num, tight};
use crate::rows::{self, Get, Row, dress, load, row};
use crate::words::Say;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::tell;
use std::collections::HashMap;

/// The tabs of the data.
pub const TABS: [&str; 8] = ["members", "share_entries", "bank_txs", "vouchers", "approvals", "card_payments", "projects", "services"];
/// Transactions one search gives.
const FOUND: usize = 50;

/// Rows of one month on their way to the screen.
pub struct Shelf<'a> {
    pub c: &'a Connection,
    pub m: &'a Month,
    issues: HashMap<(&'static str, i64), String>,
    spent: HashMap<i64, i64>,
}

impl<'a> Shelf<'a> {
    pub fn new(c: &'a Connection, m: &'a Month) -> Out<Self> {
        let issues = m.issue_of().into_iter().map(|(k, v)| (k, v.to_string())).collect();
        let spent = figures::spent(c, m.org, &m.month)?.into_iter().map(|(id, all)| (id, all.iter().map(|x| x.1).sum())).collect();
        Ok(Shelf { c, m, issues, spent })
    }

    pub fn row(&self, table: &'static str, r: &Row) -> Rpc {
        let mut out = dress(self.c, &self.m.names, table, r, self.issues.get(&(table, r.i("id"))).map(String::as_str))?;
        if table == "projects" {
            let (_, spent, left) = self.budget(r.i("id"));
            out["spent"] = json!(spent);
            out["left"] = json!(left);
        }
        Ok(out)
    }

    fn own(&self, table: &'static str, id: i64) -> Out<Row> {
        rows::own(self.c, table, self.m.org, id)
    }

    /// Plan, spent and left of a project until the end of the month.
    fn budget(&self, project: i64) -> (Option<i64>, i64, Option<i64>) {
        let plan = self.m.projects.iter().find(|p| p.i("id") == project).and_then(|p| p.oi("plan"));
        let spent = self.spent.get(&project).copied().unwrap_or(0);
        (plan, spent, plan.map(|p| p - spent))
    }

    fn approval(&self, no: &str) -> Option<&Row> {
        self.m.approvals.iter().find(|a| !no.is_empty() && a.s("no") == no)
    }

    fn share(&self, a: &Row) -> Rpc {
        let mut out = self.row("allocations", a)?;
        let (plan, spent, left) = self.budget(a.i("project"));
        let approval = self.approval(a.s("approval_no")).map(|x| json!({ "no": x["no"], "title": x["title"], "note": x["note"], "status": x["status"] }));
        for (k, v) in [("plan", json!(plan)), ("spent", json!(spent)), ("left", json!(left)), ("approval", json!(approval))] {
            out[k] = v;
        }
        Ok(out)
    }

    fn code(&self, x: &Code) -> Rpc {
        let first = x.payments.first();
        Ok(json!({ "code": x.code, "date": first.map_or("", |p| p.s("date")), "store": first.map_or("", |p| p.s("store")), "net": x.net(), "shared": x.shared(), "diff": x.diff(),
            "payments": x.payments.iter().map(|p| self.row("card_payments", p)).collect::<Out<Vec<_>>>()?, "shares": x.shares.iter().map(|a| self.share(a)).collect::<Out<Vec<_>>>()? }))
    }

    fn deposit(&self, entry: &Row, tx: &Row) -> Rpc {
        Ok(self.m.candidate(entry, tx, self.row("bank_txs", tx)?))
    }

    fn book_tx(&self, voucher: &Row, tx: &Row) -> Rpc {
        Ok(json!({ "tx": self.row("bank_txs", tx)?, "days": self.m.days(voucher, tx), "free": self.m.free("book", tx) }))
    }
    fn book_voucher(&self, tx: &Row, voucher: &Row) -> Rpc {
        Ok(json!({ "voucher": self.row("vouchers", voucher)?, "days": self.m.days(voucher, tx) }))
    }
}

/// The two sides of an item, by the kind of its key.
pub fn issue(c: &Connection, say: &Say, seen: &Seen, key: &str) -> Rpc {
    let all = seen.view["issues"].as_array();
    let issue = all.into_iter().flatten().find(|i| i["key"] == key).ok_or_else(|| user("error.gone"))?;
    let m = &seen.m;
    let shelf = Shelf::new(c, m)?;
    let id: i64 = key.rsplit('-').next().and_then(|n| n.parse().ok()).unwrap_or(0);
    let list = |r: Out<Vec<Value>>| r;
    let mut out = match issue["kind"].as_str().unwrap_or_default() {
        "share" => {
            let e = shelf.own("share_entries", id)?;
            let mut linked = vec![];
            for l in load(c, "links", "WHERE kind = 'share' AND row = ?1 AND undone = 0 ORDER BY id", [id])? {
                linked.push(json!({ "link": l["id"], "amount": l["amount"], "tx": shelf.row("bank_txs", &shelf.own("bank_txs", l.i("tx"))?)? }));
            }
            json!({ "entry": shelf.row("share_entries", &e)?, "member": shelf.row("members", &shelf.own("members", e.i("member"))?)?, "linked": linked, "before": m.want() - m.have(),
                "candidates": list(m.deposits(&e).into_iter().map(|t| shelf.deposit(&e, t)).collect())? })
        }
        "stray" => {
            let t = shelf.own("bank_txs", id)?;
            let member = match m.stray_of(&t) {
                Some(id) => shelf.row("members", &shelf.own("members", id)?)?,
                None => Value::Null,
            };
            json!({ "tx": shelf.row("bank_txs", &t)?, "member": member })
        }
        "spend" => {
            let x = m.codes.iter().find(|x| rows::spend_key(&x.code) == key).ok_or_else(|| user("error.gone"))?;
            let mut out = shelf.code(x)?;
            out["paid"] = json!(x.paid());
            out["cancelled"] = json!(x.cancelled());
            out
        }
        "sign" => {
            let r = shelf.own("services", id)?;
            json!({ "row": shelf.row("services", &r)?, "project": shelf.row("projects", &shelf.own("projects", r.i("project"))?)? })
        }
        "voucher" => {
            let v = shelf.own("vouchers", id)?;
            let approval = shelf.approval(v.s("approval_no")).map(|a| shelf.row("approvals", a)).transpose()?;
            json!({ "voucher": shelf.row("vouchers", &v)?, "candidates": list(m.txs_for(&v).into_iter().map(|t| shelf.book_tx(&v, t)).collect())?, "approval": approval })
        }
        "tx" => {
            let t = shelf.own("bank_txs", id)?;
            json!({ "tx": shelf.row("bank_txs", &t)?, "candidates": list(m.vouchers_for(&t).into_iter().map(|v| shelf.book_voucher(&t, v)).collect())?, "draft": draft(say, &t, m.free("book", &t)) })
        }
        "balance" => {
            let last = m.last_tx.as_ref().map(|t| shelf.row("bank_txs", t)).transpose()?;
            json!({ "book": m.book_balance(), "bank": m.bank_balance(), "diff": issue["vars"]["diff"], "last": last, "month_rev": m.row.as_ref().map_or(0, |r| r.i("rev")) })
        }
        "approval" => {
            let v = shelf.own("vouchers", id)?;
            let near = near(&m.approvals, &v);
            json!({ "voucher": shelf.row("vouchers", &v)?, "approval": shelf.approval(v.s("approval_no")).map(|a| shelf.row("approvals", a)).transpose()?,
                "near": list(near.into_iter().map(|a| shelf.row("approvals", a)).collect())? })
        }
        _ => {
            let r = shelf.own("reported", id)?;
            let figure = seen.figures().into_iter().find(|f| f["id"] == r["figure"]);
            json!({ "reported": shelf.row("reported", &r)?, "now": issue["vars"]["now"], "diff": issue["vars"]["diff"], "figure": figure })
        }
    };
    out["issue"] = issue.clone();
    out["closed"] = json!(!seen.closed().is_null());
    out["log"] = crate::close::history(c, m.org, &m.month, Some(key), None)?["rows"].take();
    Ok(out)
}

/// Decisions a voucher may have meant: the same amount, or a number that differs in one place.
fn near<'a>(approvals: &'a [Row], voucher: &Row) -> Vec<&'a Row> {
    let plain = |s: &str| tight(s).to_uppercase().chars().filter(|c| c.is_alphanumeric()).collect::<Vec<char>>();
    let no = plain(voucher.s("approval_no"));
    let like = |a: &Row| {
        let other = plain(a.s("no"));
        other == no || (other.len() == no.len() && other.iter().zip(&no).filter(|(a, b)| a != b).count() == 1)
    };
    let mut all: Vec<&Row> = approvals.iter().filter(|a| a.s("no") != voucher.s("approval_no") && (like(a) || a.oi("amount") == Some(voucher.i("amount")))).collect();
    all.sort_by_key(|a| !like(a));
    all.truncate(5);
    all
}

/// Everything in a row a person may look for: names, numbers and amounts, not the words the storage keeps for a choice.
fn hay(m: &Month, table: &str, r: &Row) -> String {
    let mut out = String::new();
    for (k, v) in r {
        match v {
            Value::String(t) if !matches!(k.as_str(), "kind" | "status" | "dir" | "mark" | "allowed" | "month") => out.push_str(t),
            Value::Number(n) if matches!(k.as_str(), "amount" | "balance" | "opening" | "plan" | "cancelled" | "minutes") => out.push_str(&n.to_string()),
            _ => continue,
        }
        out.push('\n');
    }
    match table {
        "share_entries" => out.push_str(&m.names.member(r.i("member"))),
        "allocations" | "services" => out.push_str(m.names.project(r.i("project"))),
        _ => {}
    }
    read::half(&out).to_lowercase()
}

/// The text to look for, as it is and as an amount without its commas.
fn needles(find: &str) -> Vec<String> {
    let t = read::half(find).trim().to_lowercase();
    let mut out = vec![t.clone()];
    out.extend(read::won(&t).map(|n| n.to_string()).filter(|n| *n != t));
    out
}

/// Transactions for an item by a person's own search, with other amounts and days too.
pub fn find_tx(c: &Connection, m: &Month, key: &str, find: &str) -> Rpc {
    let shelf = Shelf::new(c, m)?;
    let (kind, id) = key.rsplit_once('-').and_then(|(k, id)| Some((k, id.parse().ok()?))).ok_or_else(|| user("error.gone"))?;
    let (end, table, links) = match kind {
        "share" => (shelf.own("share_entries", id)?, "share_entries", "share"),
        "voucher" => (shelf.own("vouchers", id)?, "vouchers", "book"),
        "tx" => return find_voucher(&shelf, id, find),
        _ => return Err(tell("tx.find works for the keys share-…, voucher-… and tx-…")),
    };
    let dir = if links == "share" { "in" } else { end.s("dir") };
    let needles = needles(find);
    let mut found: Vec<Row> = load(c, "bank_txs", "WHERE org = ?1 AND dir = ?2", (m.org, dir))?
        .into_iter()
        .filter(|t| needles.iter().any(|n| hay(m, "bank_txs", t).contains(n)))
        .collect();
    let near = |t: &Row| (num(t.s("date")).unwrap_or(0) - num(end.s("date")).or(num(&read::iso(read::ends(&m.month).0))).unwrap_or(0)).abs();
    found.sort_by_key(|t| (t.i("amount") != end.i("amount"), near(t), t.i("id")));
    let mut out = vec![];
    for t in found {
        if out.len() == FOUND {
            break;
        }
        // Nothing left of it: it cannot be paired again.
        if link::rest(c, links, "tx", &t)? > 0 {
            out.push(if table == "vouchers" { shelf.book_tx(&end, &t)? } else { shelf.deposit(&end, &t)? });
        }
    }
    Ok(json!({ "rows": out }))
}

fn find_voucher(shelf: &Shelf, tx: i64, find: &str) -> Rpc {
    let t = shelf.own("bank_txs", tx)?;
    let needles = needles(find);
    let mut found: Vec<Row> = load(shelf.c, "vouchers", "WHERE org = ?1 AND dir = ?2", (shelf.m.org, t.s("dir")))?;
    found.retain(|v| needles.iter().any(|n| hay(shelf.m, "vouchers", v).contains(n)));
    found.sort_by_key(|v| (v.i("amount") != t.i("amount"), shelf.m.days(v, &t), v.i("id")));
    let mut out = vec![];
    for v in &found {
        if out.len() == FOUND {
            break;
        }
        if link::rest(shelf.c, "book", "row", v)? > 0 {
            out.push(shelf.book_voucher(&t, v)?);
        }
    }
    Ok(json!({ "rows": out }))
}

// ---------- the tables ----------
/// Decisions count in the month they were made or paid in, in the one a voucher or a share uses them, and everywhere while they
/// have no day at all.
fn approvals_of(m: &Month) -> Vec<&Row> {
    let used = |no: &str| m.vouchers().any(|v| v.s("approval_no") == no) || m.codes.iter().flat_map(|x| &x.shares).any(|a| a.s("approval_no") == no);
    let here = |d: &str| d.starts_with(&m.month);
    m.approvals.iter().filter(|a| here(a.s("decided")) || here(a.s("paid")) || (a.s("decided").is_empty() && a.s("paid").is_empty()) || used(a.s("no"))).collect()
}

fn list<'a>(m: &'a Month, table: &str) -> Vec<&'a Row> {
    match table {
        "members" => m.members.iter().collect(),
        "share_entries" => m.entries().collect(),
        "bank_txs" => m.txs().collect(),
        "vouchers" => m.vouchers().collect(),
        "approvals" => approvals_of(m),
        "projects" => m.projects.iter().collect(),
        _ => m.services.iter().collect(),
    }
}

fn filters(table: &str) -> &'static [&'static str] {
    match table {
        "members" => &["all", "normal", "pending", "check"],
        "approvals" => &["all", "waiting", "review", "approved"],
        "share_entries" | "bank_txs" | "vouchers" => &["all", "issue", "unlinked"],
        "card_payments" => &["all", "issue"],
        "services" => &["all", "unsigned", "cancelled"],
        _ => &["all"],
    }
}

fn passes(shelf: &Shelf, table: &'static str, filter: &str, r: &Row) -> bool {
    match filter {
        "all" => true,
        "issue" => shelf.issues.contains_key(&(table, r.i("id"))),
        "unlinked" => shelf.m.unlinked(table, r),
        "unsigned" => shelf.m.to_sign().any(|s| !s.b("signed") && s.i("id") == r.i("id")),
        "cancelled" => r.b("cancelled"),
        status => r.s("status") == status,
    }
}

fn counts(m: &Month) -> Value {
    TABS.iter().map(|t| (t.to_string(), json!(if *t == "card_payments" { m.codes.len() } else { list(m, t).len() }))).collect()
}

pub fn rows(c: &Connection, m: &Month, a: &Value) -> Rpc {
    let name = if a["table"].is_null() { "members".into() } else { s(a, "table") };
    let table = *TABS.iter().find(|t| **t == name).ok_or_else(|| tell(format!("`table` must be one of: {}", TABS.join(", "))))?;
    let filter = if a["filter"].is_null() { "all".into() } else { s(a, "filter") };
    if !filters(table).contains(&filter.as_str()) {
        return Err(tell(format!("`filter` of {table} must be one of: {}", filters(table).join(", "))));
    }
    let shelf = Shelf::new(c, m)?;
    let find = s(a, "find");
    let needles = needles(&find);
    let wanted = |table: &str, r: &Row| find.is_empty() || needles.iter().any(|n| hay(m, table, r).contains(n));
    let at = a["at"].as_i64();
    let page = |place: Option<usize>, total: usize| {
        let from = place.unwrap_or_else(|| a["offset"].as_u64().unwrap_or(0) as usize);
        from.min(total.saturating_sub(1)) / PAGE * PAGE
    };
    let mut out = json!({ "counts": counts(m), "steps": null, "sums": {} });

    if table == "card_payments" {
        let wrong = |x: &&Code| m.issues.iter().any(|i| i.state != "reason" && i.key == rows::spend_key(&x.code));
        let n = [("all", m.codes.len()), ("issue", m.codes.iter().filter(wrong).count())];
        let kept: Vec<&Code> = m
            .codes
            .iter()
            .filter(|x| (filter == "all" || wrong(x)) && (x.payments.iter().any(|p| wanted("card_payments", p)) || x.shares.iter().any(|a| wanted("allocations", a))))
            .collect();
        let share = a["at_table"] == "allocations";
        let place = at.and_then(|id| kept.iter().position(|x| (if share { &x.shares } else { &x.payments }).iter().any(|r| r.i("id") == id)));
        let offset = page(place, kept.len());
        let mut found = vec![];
        for x in kept.iter().skip(offset).take(PAGE) {
            let mut r = shelf.code(x)?;
            r["issue"] = if wrong(x) { json!(rows::spend_key(&x.code)) } else { Value::Null };
            found.push(r);
        }
        // Coming from a row of another month.
        if let (Some(id), None) = (at, place) {
            let r = shelf.own(if share { "allocations" } else { "card_payments" }, id)?;
            let month = rows::counts_in(c, if share { "allocations" } else { "card_payments" }, &r)?.unwrap_or_default();
            let there = Month::load(c, m.org, &month)?;
            if let Some(x) = there.codes.iter().find(|x| x.code == r.s("code")) {
                let mut r = Shelf::new(c, &there)?.code(x)?;
                r["issue"] = Value::Null;
                found.insert(0, r);
            }
        }
        out["rows"] = json!(found);
        out["total"] = json!(kept.len());
        out["offset"] = json!(offset);
        out["filters"] = n.iter().map(|(name, n)| json!({ "name": name, "n": n })).collect();
        out["sums"] = json!({ "amount": kept.iter().map(|x| x.net()).sum::<i64>() });
        return Ok(out);
    }

    let all = list(m, table);
    out["filters"] = filters(table).iter().map(|f| json!({ "name": f, "n": all.iter().filter(|r| passes(&shelf, table, f, r)).count() })).collect();
    if table == "approvals" {
        let n = |status: &str| all.iter().filter(|r| r.s("status") == status).count();
        let linked = all.iter().filter(|r| m.vouchers().any(|v| v.s("approval_no") == r.s("no"))).count();
        out["steps"] = json!({ "waiting": n("waiting"), "review": n("review"), "approved": n("approved"), "linked": linked });
    }
    let kept: Vec<&Row> = all.into_iter().filter(|r| passes(&shelf, table, &filter, r) && wanted(table, r)).collect();
    let sum = |f: &dyn Fn(&Row) -> i64| kept.iter().map(|r| f(r)).sum::<i64>();
    let only = |ok: bool, n: i64| if ok { n } else { 0 };
    out["sums"] = match table {
        "share_entries" => json!({ "amount": sum(&|r| only(r.s("kind") == "pay", r.i("amount"))) }),
        "bank_txs" => json!({ "in": sum(&|r| only(r.s("dir") == "in", r.i("amount"))), "out": sum(&|r| only(r.s("dir") == "out", r.i("amount"))), "balance": m.bank_balance(), "unlinked_in": m.other_deposits() }),
        "vouchers" | "approvals" => json!({ "amount": sum(&|r| r.i("amount")) }),
        "services" => json!({ "minutes": sum(&|r| only(!r.b("cancelled"), r.i("minutes"))) }),
        _ => json!({}),
    };
    let place = at.and_then(|id| kept.iter().position(|r| r.i("id") == id));
    let offset = page(place, kept.len());
    let mut found = kept.iter().skip(offset).take(PAGE).map(|r| shelf.row(table, r)).collect::<Out<Vec<_>>>()?;
    if let (Some(id), None) = (at, place) {
        found.insert(0, shelf.row(table, &shelf.own(table, id)?)?);
    }
    out["rows"] = json!(found);
    out["total"] = json!(kept.len());
    out["offset"] = json!(offset);
    Ok(out)
}

/// The members a person sees, for a spreadsheet.
pub fn members_csv(c: &Connection, say: &Say, m: &Month, a: &Value) -> Rpc {
    let shelf = Shelf::new(c, m)?;
    let (find, filter) = (s(a, "find"), s(a, "filter"));
    let needles = needles(&find);
    let filter = if filter.is_empty() { "all" } else { &filter };
    let heads = [("no", "no"), ("name", "name"), ("kind", "kind"), ("role", "role"), ("joined", "joined"), ("status", "status"), ("payer", "payer_form"), ("payer_relation", "payer_relation"), ("opening", "opening")];
    let mut lines = vec![heads.iter().map(|(_, label)| cell(&say.t(&format!("field.{label}"), &[]))).collect::<Vec<_>>().join(",")];
    for r in m.members.iter().filter(|r| passes(&shelf, "members", filter, r) && (find.is_empty() || needles.iter().any(|n| hay(m, "members", r).contains(n)))) {
        let one = |(k, _): &(&str, &str)| match *k {
            "kind" | "status" => cell(&say.t(&format!("value.{}", r.s(k)), &[])),
            "opening" => r.oi(k).map_or(String::new(), |n| n.to_string()),
            _ => cell(r.s(k)),
        };
        lines.push(heads.iter().map(one).collect::<Vec<_>>().join(","));
    }
    let org = rows::get(c, "orgs", m.org)?.unwrap_or_else(|| row(json!({})));
    let name = format!("{} {}", org.s("name"), say.t("data.file_name", &[])).replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], " ");
    Ok(json!({ "name": name.trim(), "csv": format!("\u{feff}{}\r\n", lines.join("\r\n")) }))
}

/// A cell that starts like a formula would run in a spreadsheet, so it gets an apostrophe.
fn cell(text: &str) -> String {
    let t = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{text}") } else { text.to_string() };
    if t.contains([',', '"', '\n', '\r']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t }
}
