//! Two made-up organizations in the month a person would close now, so that every part of the screen has something to show.
use crate::change::log;
use crate::read;
use crate::rows::{Row, insert, load, row};
use crate::words::Say;
use crate::{link, save};
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, db};

struct Maker<'a> {
    c: &'a Connection,
    org: i64,
}
impl Maker<'_> {
    fn add(&self, table: &str, v: Value) -> Out<i64> {
        let mut r: Row = row(v);
        // The numbers a deleted sample had are not used again.
        let last = db::setting(self.c, "last_ids")?[table].as_i64().unwrap_or(0);
        let id = last.max(db::count(self.c, &format!("SELECT coalesce(max(id), 0) FROM {table}"), [])?) + 1;
        r.insert("id".into(), json!(id));
        if table != "orgs" {
            r.insert("org".into(), json!(self.org));
        }
        insert(self.c, table, &r)?;
        Ok(id)
    }
}

pub fn exists(c: &Connection) -> Out<Option<i64>> {
    Ok(db::one(c, "SELECT id FROM orgs WHERE sample = 1 ORDER BY id LIMIT 1", [], |r| r.get(0))?)
}

pub fn add(c: &Connection, env: &Env, by: &str) -> Rpc {
    let month = read::first_month(read::today());
    if let Some(org) = exists(c)? {
        return Ok(json!({ "added": false, "org": org, "month": month }));
    }
    let say = Say::of(env);
    let org = first(c, &say, &month)?;
    let other = second(c, &say, &month)?;
    for o in [org, other] {
        log(c, o, &month, "", by, "sample", json!({}))?;
        link::pair_up(c, o)?;
    }
    db::bump(c)?;
    Ok(json!({ "added": true, "org": org, "month": month }))
}

pub fn clear(c: &Connection) -> Rpc {
    let all = load(c, "orgs", "WHERE sample = 1", [])?;
    for o in &all {
        save::delete_org(c, o["id"].as_i64().unwrap_or(0))?;
    }
    Ok(json!({ "n": all.len() }))
}

fn first(c: &Connection, say: &Say, month: &str) -> Out<i64> {
    let t = |k: &str| say.t(&format!("sample.{k}"), &[]);
    let day = |d: i64| format!("{month}-{d:02}");
    let mut to = Maker { c, org: 0 };
    to.org = to.add("orgs", json!({ "name": t("org_a"), "owner": t("owner_a"), "sample": true }))?;
    to.add("months", json!({ "month": month, "book_balance": 12_650_000 }))?;
    for (no, title, note, amount, decided, paid) in [
        ("A-011", "approval_rent", "approval_rent_note", 600_000, 4, 15),
        ("A-012", "approval_class", "approval_note", 80_000, 9, 11),
        ("A-013", "approval_care", "approval_note", 70_000, 9, 11),
    ] {
        to.add("approvals", json!({ "no": no, "title": t(title), "note": t(note), "amount": amount, "status": "approved", "decided": day(decided), "paid": day(paid) }))?;
    }

    let names = t("names");
    let pays = [(3, 500_000), (5, 300_000), (10, 200_000), (12, 150_000), (18, 100_000)];
    let mut balance = 12_000_000;
    for (n, (name, (d, amount))) in names.split('|').zip(pays).enumerate() {
        let (no, last) = (format!("M-0{}", n + 1), n == 4);
        let member = to.add(
            "members",
            json!({ "no": no, "name": name, "role": t(if n == 0 { "role_a" } else { "role_b" }), "joined": "2025-03-02", "status": if last { "pending" } else { "normal" },
                "payer": if last { t("payer") } else { String::new() }, "payer_relation": if last { t("relation") } else { String::new() }, "opening": 3_750_000 }),
        )?;
        to.add("share_entries", json!({ "member": member, "month": month, "date": day(d), "amount": amount }))?;
        if last {
            balance = rent(&to, say, &day(15), balance)?;
        }
        balance += amount;
        let (payer, memo) = if last { (t("payer"), t("memo_plain")) } else { (name.to_string(), say.t("sample.memo", &[("no", no)])) };
        to.add("bank_txs", json!({ "date": day(d), "time": "14:02", "payer": payer, "memo": memo, "dir": "in", "amount": amount, "balance": balance }))?;
        let summary = say.t("sample.voucher_share", &[("name", name.to_string())]);
        to.add("vouchers", json!({ "date": day(d), "summary": summary, "debit": t("deposit"), "credit": t("capital"), "amount": amount, "dir": "in" }))?;
    }

    let rule = t("sign_rule");
    let class = to.add("projects", json!({ "name": t("project_class"), "item": t("item"), "plan": 500_000, "sign_rule": rule }))?;
    let care = to.add("projects", json!({ "name": t("project_care"), "item": t("item"), "plan": 400_000, "sign_rule": rule }))?;
    to.add("card_payments", json!({ "code": "C-1024", "date": day(11), "store": t("store"), "amount": 120_000 }))?;
    to.add("allocations", json!({ "code": "C-1024", "month": month, "project": class, "amount": 80_000, "approval_no": "A-012", "allowed": "yes", "used_for": t("used_class") }))?;
    to.add("allocations", json!({ "code": "C-1024", "month": month, "project": care, "amount": 70_000, "approval_no": "A-013", "used_for": t("used_care") }))?;

    // 80 records of 30 people: 20 of them three times, 10 twice.
    for i in 0..80 {
        let user = i % 30 + 1;
        // The journals that say something belong to the first records of these three.
        let (d, journal) = match i + 1 {
            7 => (9, "journal_cancelled"),
            13 => (11, "journal_missed"),
            24 => (16, "journal_unsure"),
            _ => (3 + i % 18, "journal"),
        };
        to.add(
            "services",
            json!({ "user_no": format!("U-{user:02}"), "date": day(d), "minutes": 120, "project": if i % 3 == 2 { class } else { care }, "signed": journal == "journal",
                "journal_at": say.t("sample.journal_at", &[("n", (i + 1).to_string())]), "journal": t(journal) }),
        )?;
    }
    to.add("reported", json!({ "month": month, "doc": t("doc"), "figure": "shares_in", "value": 1_250_000 }))?;
    Ok(to.org)
}

fn rent(to: &Maker, say: &Say, day: &str, balance: i64) -> Out<i64> {
    let t = |k: &str| say.t(&format!("sample.{k}"), &[("month", say.month(&read::month_of(day)))]);
    let left = balance - 600_000;
    to.add("bank_txs", json!({ "date": day, "time": "10:20", "payer": t("rent_payer"), "memo": t("rent"), "dir": "out", "amount": 600_000, "balance": left }))?;
    to.add("vouchers", json!({ "date": day, "summary": t("rent"), "debit": t("rent_account"), "credit": t("deposit"), "amount": 600_000, "approval_no": "A-011", "dir": "out" }))?;
    Ok(left)
}

fn second(c: &Connection, say: &Say, month: &str) -> Out<i64> {
    let t = |k: &str| say.t(&format!("sample.{k}"), &[]);
    let day = |d: i64| format!("{month}-{d:02}");
    let mut to = Maker { c, org: 0 };
    to.org = to.add("orgs", json!({ "name": t("org_b"), "owner": t("owner_b"), "sample": true }))?;
    let mut balance = 3_000_000;
    let names = t("names_b");
    for (n, (name, (d, amount))) in names.split('|').zip([(4, 200_000), (9, 100_000)]).enumerate() {
        let no = format!("D-0{}", n + 1);
        let member = to.add("members", json!({ "no": no, "name": name, "role": t(if n == 0 { "role_a" } else { "role_b" }), "joined": "2025-09-01", "opening": 1_000_000 }))?;
        to.add("share_entries", json!({ "member": member, "month": month, "date": day(d), "amount": amount }))?;
        balance += amount;
        to.add("bank_txs", json!({ "date": day(d), "time": "11:30", "payer": name, "memo": say.t("sample.memo", &[("no", no)]), "dir": "in", "amount": amount, "balance": balance }))?;
    }
    let care = to.add("projects", json!({ "name": t("project_care"), "item": t("item"), "plan": 300_000, "sign_rule": t("sign_rule") }))?;
    for i in 0..6 {
        to.add(
            "services",
            json!({ "user_no": format!("D-U{}", i % 3 + 1), "date": day(5 + i * 2), "minutes": 90, "project": care, "signed": true,
                "journal_at": say.t("sample.journal_at", &[("n", (i + 1).to_string())]), "journal": t("journal") }),
        )?;
    }
    Ok(to.org)
}
