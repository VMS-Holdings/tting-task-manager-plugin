//! Made-up expenses to look around with, dated in the month before. They go away together; what a person added stays.
use crate::app::{Act, App, Log};
use crate::expenses;
use crate::limits::is_holiday;
use crate::model::{Category, Data, Expense, Line};
use crate::rpc::{Out, Rpc, user};
use crate::{dates, db, money, receipts, reports, setup};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::collections::HashMap;

/// The days are moved off public holidays, so those of last month are asked for first.
pub fn before(app: &App) -> Out<()> {
    let day = app.read(|a| Ok(a.today.clone()))?;
    if cfg!(not(test)) && let Some((y, m, _)) = dates::parse(&day).map(dates::civil) {
        app.fetch_holidays(if m == 1 { y - 1 } else { y })?;
    }
    Ok(())
}

/// Won amounts in another currency, in amounts of about the same worth and always whole: every figure ends in 00 in won.
fn worth(won: i64, currency: &str) -> i64 {
    match currency {
        "KRW" | "CLP" => won,
        "CNY" | "AED" | "PLN" | "RON" | "MYR" | "SAR" | "ILS" | "HKD" | "SEK" | "NOK" | "DKK" | "MOP" => won / 2,
        "BRL" => won / 5 * 2,
        "TWD" | "THB" | "CZK" | "PHP" | "TRY" | "MXN" => won * 2,
        "INR" => won * 6,
        "HUF" => won * 25,
        "COP" => won * 300,
        "IDR" => won * 1200,
        "VND" => won * 20,
        _ => won / 10,
    }
}

struct Maker<'a> {
    a: &'a Act<'a>,
    d: Data,
    month: (i64, i64),
    pictures: HashMap<String, Vec<u8>>,
}

struct Spent<'a> {
    shop: &'a str,
    kind: &'a str,
    won: i64,
    day: i64,
    time: &'a str,
    category: Option<i64>,
    memo: &'a str,
    /// The first of them paid.
    people: Vec<i64>,
    /// Key of the picture of its receipt.
    receipt: Option<&'a str>,
}

impl Maker<'_> {
    fn t(&self, key: &str) -> String {
        if key.is_empty() { String::new() } else { self.a.env.t(&format!("sample.{key}"), &[]) }
    }

    /// The day of last month, or the next working day.
    fn day(&self, day: i64) -> String {
        let mut n = dates::days(self.month.0, self.month.1, day);
        while is_holiday(&self.d, &dates::text(n)) {
            n += 1;
        }
        dates::text(n)
    }

    fn worth(&self, won: i64) -> i64 {
        worth(won, &self.d.base)
    }

    fn person(&self, key: &str, team: &str, inside: bool) -> Out<i64> {
        self.a.c.execute(
            "INSERT INTO people (name, team, inside, sample, created_at, updated_at) VALUES (?1, ?2, ?3, 1, ?4, ?4)",
            (self.t(key), self.t(team), inside, self.a.now),
        )?;
        Ok(self.a.c.last_insert_rowid())
    }

    fn line(&self, s: &Spent<'_>, last4: &str, issuer: &str, approval_no: &str) -> Out<Line> {
        let total = self.worth(s.won);
        let vat = money::vat(total, self.d.vat_rate);
        let mut l = Line {
            date: self.day(s.day),
            time: s.time.into(),
            issuer: self.t(issuer),
            last4: last4.into(),
            approval_no: approval_no.into(),
            shop: self.t(s.shop),
            kind: self.t(s.kind),
            supply: Some(total - vat),
            vat,
            total,
            currency: self.d.base.clone(),
            nth: 1,
            sample: true,
            ..Line::default()
        };
        l.add(self.a.c, self.a.now)?;
        Ok(l)
    }

    fn expense(&self, s: &Spent<'_>, method: &str, line: Option<&Line>, report: Option<(i64, i64)>) -> Out<i64> {
        let amount = self.worth(s.won);
        let mut e = Expense {
            amount,
            base: amount,
            currency: self.d.base.clone(),
            vat: money::vat(amount, self.d.vat_rate),
            shop: self.t(s.shop),
            kind: self.t(s.kind),
            date: self.day(s.day),
            time: s.time.into(),
            method: method.into(),
            last4: line.map(|l| l.last4.clone()).unwrap_or_default(),
            approval_no: line.map(|l| l.approval_no.clone()).unwrap_or_default(),
            card_line: line.map(|l| l.id),
            source: if line.is_some() { "card" } else { "manual" }.into(),
            person: s.people[0],
            category: s.category,
            memo: self.t(s.memo),
            refund: crate::model::own_money(method),
            report: report.map(|r| r.0),
            report_sort: report.map_or(0, |r| r.1),
            attendees: s.people.iter().map(|p| (*p, 0)).collect(),
            sample: true,
            ..expenses::blank(&self.d)
        };
        e.share_equally();
        if s.receipt.is_some() {
            e.fine_print = format!("{}\n{} {}\n{} {}", e.shop, e.date, e.time, self.t("total"), self.a.env.money_with(e.amount, &e.currency));
        }
        e.put(self.a.c, self.a.now, &[])?;
        self.a.log(Log { report: e.report, expense: Some(e.id), what: "created", shop: &e.shop, ..Log::default() })?;
        if let Some(key) = s.receipt {
            let file = match self.pictures.get(key) {
                Some(bytes) => receipts::store_picture(self.a, "sample", bytes, true)?,
                None => receipts::store(self.a, "sample.txt", "text/plain", e.fine_print.as_bytes(), true)?,
            };
            expenses::attach(self.a, e.id, &[file])?;
        }
        Ok(e.id)
    }

    fn report(&self, title: &str, submitter: &str, approver: &str) -> Out<i64> {
        let id = reports::create(self.a, &json!({ "title": self.t(title), "submitter": submitter, "approver": approver }))?["id"].as_i64().unwrap_or(0);
        self.a.c.execute("UPDATE reports SET sample = 1 WHERE id = ?1", [id])?;
        Ok(id)
    }
}

/// The category the sample needs: the one from the first start, or a new one that goes away with the sample.
fn category(a: &Act<'_>, key: &str, parent: Option<i64>) -> Out<i64> {
    let d = a.data()?;
    if let Some(c) = db::setting(a.c, "first_categories")?[key].as_i64().and_then(|id| d.category(id)).filter(|c| d.is_on(c)) {
        return Ok(c.id);
    }
    let name = a.env.t(&format!("category.{key}"), &[]);
    if let Some(c) = d.categories.iter().find(|c| c.parent == parent && c.name == name && d.is_on(c)) {
        return Ok(c.id);
    }
    let taken = d.categories.iter().any(|c| c.parent == parent && c.name == name);
    let mut c = Category {
        name: if taken { format!("{name} 2") } else { name },
        parent,
        on: true,
        limit_kind: "none".into(),
        receipt: "common".into(),
        sort: 99,
        sample: true,
        ..Category::default()
    };
    c.put(a.c, a.now, &[])?;
    Ok(c.id)
}

/// Sets a rule for the sample and keeps what was there, to be put back if nobody changes it meanwhile.
fn borrow(a: &Act<'_>, id: i64, change: impl FnOnce(&mut Category)) -> Out<()> {
    let d = a.data()?;
    let Some(old) = d.category(id) else { return Ok(()) };
    let mut c = old.clone();
    change(&mut c);
    if c.rules() == old.rules() {
        return Ok(());
    }
    c.put(a.c, a.now, &["limit", "limit_kind", "from", "to", "no_deduct", "need_memo"])?;
    a.c.execute("UPDATE categories SET sample_before = ?2, sample_rev = ?3 WHERE id = ?1", (id, old.rules().to_string(), c.rev))?;
    Ok(())
}

pub fn load(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    if d.expenses.iter().any(|e| e.sample) || d.reports.iter().any(|r| r.sample) || d.lines.iter().any(|l| l.sample) {
        return Ok(json!({ "added": false }));
    }
    let (y, m, _) = dates::parse(&a.today).map(dates::civil).ok_or_else(|| user("error.failed"))?;
    let month = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
    let pictures = args["pictures"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["key"].as_str()?.to_string(), STANDARD.decode(p["b64"].as_str()?).ok().filter(|b| b.len() <= receipts::RECEIPT_MAX)?)))
        .collect();
    let base = d.base.clone();
    let w = |won: i64| worth(won, &base);

    let meal = category(a, "meal", None)?;
    let lunch = category(a, "lunch", Some(meal))?;
    let meeting = category(a, "meeting", None)?;
    let client = category(a, "client", None)?;
    let transport = category(a, "transport", None)?;
    let taxi = category(a, "taxi", Some(transport))?;
    let supplies = category(a, "supplies", None)?;
    let limit = |kind: &'static str, won: i64| {
        let amount = w(won);
        move |c: &mut Category| {
            c.limit_kind = kind.into();
            c.limit = Some(amount);
        }
    };
    borrow(a, lunch, |c| {
        limit("each", 12_000)(c);
        c.from = "11:00".into();
        c.to = "14:00".into();
    })?;
    borrow(a, meeting, limit("each", 8_000))?;
    borrow(a, taxi, limit("month", 200_000))?;
    borrow(a, client, |c| {
        c.no_deduct = true;
        c.need_memo = true;
    })?;
    let common = json!({ "receipt_min": { "on": true, "amount": w(30_000) }, "max": { "on": true, "amount": w(500_000) } });
    let before = json!({ "receipt_min": d.policy["receipt_min"], "max": d.policy["max"] });
    setup::policy_change(a, &d, &common)?;
    db::put_setting(a.c, "sample_policy", &json!({ "before": before, "set": common }))?;

    let k = Maker { a, d: a.data()?, month, pictures };
    let me = k.d.me();
    let my_name = k.d.person(me).map(|p| p.name.clone()).unwrap_or_default();
    let ora = k.person("p_ora", "", true)?;
    let jung = k.person("p_jung", "", true)?;
    let han = k.person("p_han", "", true)?;
    let guest = k.person("p_guest", "guest_team", false)?;
    for (last4, name, kind, person) in [("4821", "issuer_a", "personal_corp", me), ("7730", "issuer_b", "corp", jung)] {
        a.c.execute("INSERT OR IGNORE INTO wallet (last4, name, kind, person, sample) VALUES (?1, ?2, ?3, ?4, 1)", (last4, k.t(name), kind, person))?;
    }
    let boss = k.t("p_han");

    let sales = k.report("r_sales", &k.t("p_jung"), &boss)?;
    let spent = |shop, kind, won, day, time, category, memo, people, receipt| Spent { shop, kind, won, day, time, category, memo, people, receipt };
    for (i, s) in [
        spent("parking", "kind_parking", 5_500, 12, "09:40", Some(transport), "", vec![jung], None),
        spent("lunchbox", "kind_food", 11_000, 12, "12:20", Some(lunch), "", vec![jung], None),
        spent("lunchbox", "kind_food", 12_000, 13, "12:15", Some(lunch), "", vec![jung], None),
        spent("cafe_c", "kind_cafe", 8_800, 17, "15:30", Some(meeting), "memo_client", vec![jung, han], None),
        spent("diner", "kind_food", 33_000, 18, "12:40", Some(client), "memo_client_meal", vec![jung, guest], None),
    ]
    .iter()
    .enumerate()
    {
        let line = k.line(s, "7730", "issuer_b", &format!("2204{}", 1180 + i * 37))?;
        k.expense(s, "corp", Some(&line), Some((sales, i as i64 + 1)))?;
    }
    let meet = k.report("r_meeting", &k.t("p_ora"), &boss)?;
    for (i, s) in [
        spent("cafe_a", "kind_cafe", 9_900, 6, "10:05", Some(meeting), "memo_meeting", vec![ora], None),
        spent("cafe_b", "kind_cafe", 35_400, 6, "14:20", Some(meeting), "memo_client", vec![ora, han, guest], Some("cafe_b")),
        spent("cafe_b", "kind_cafe", 25_200, 6, "16:10", Some(meeting), "memo_retro", vec![ora, han], None),
        spent("taxi", "kind_taxi", 18_600, 7, "23:40", Some(taxi), "memo_taxi", vec![ora], None),
    ]
    .iter()
    .enumerate()
    {
        k.expense(s, "personal_card", None, Some((meet, i as i64 + 1)))?;
    }
    let mine = k.report("r_mine", &my_name, &boss)?;
    let pens = spent("stationery", "kind_stationery", 23_100, 16, "", Some(supplies), "memo_supplies", vec![me], Some("stationery"));
    k.expense(&pens, "personal_card", None, Some((mine, 1)))?;
    let eaten = spent("lunch", "kind_food", 14_000, 11, "12:31", Some(lunch), "", vec![me, han], Some("lunch"));
    k.expense(&eaten, "cash", None, Some((mine, 2)))?;

    let book = spent("book", "kind_book", 18_700, 19, "", Some(supplies), "", vec![me], None);
    k.expense(&book, "personal_corp", None, None)?;
    let line = k.line(&book, "4821", "issuer_a", "30011482")?;
    k.expense(&book, "personal_corp", Some(&line), None)?;
    let software = spent("software", "kind_software", 29_000, 18, "", None, "", vec![me], None);
    let line = k.line(&software, "4821", "issuer_a", "30012795")?;
    k.expense(&software, "personal_corp", Some(&line), None)?;

    let trip = k.line(&spent("travel", "kind_travel", 44_000, 10, "10:00", None, "", vec![me], None), "4821", "issuer_a", "40004120")?;
    let back = k.worth(11_000);
    let mut cancel = Line { id: 0, date: k.day(12), time: "11:00".into(), total: -back, vat: -money::vat(back, k.d.vat_rate), supply: None, cancels: Some(trip.id), ..trip };
    cancel.add(a.c, a.now)?;
    for (shop, kind, won, day, time, no) in [
        ("electronics", "kind_goods", 290_000, 17, "13:02", "40002311"),
        ("electronics", "kind_goods", 290_000, 17, "13:05", "40002318"),
        ("noodle", "kind_food", 23_000, 15, "12:31", "40003577"),
        ("fuel", "kind_fuel", 60_000, 20, "08:12", "40005064"),
    ] {
        k.line(&spent(shop, kind, won, day, time, None, "", vec![me], None), "4821", "issuer_a", no)?;
    }

    for (id, on) in [(sales, k.day(20)), (meet, k.day(10))] {
        reports::hand_in(a, &a.data()?, id)?;
        a.c.execute("UPDATE reports SET submitted_on = ?2 WHERE id = ?1", (id, on))?;
    }
    reports::approve(a, &json!({ "ids": [sales] }))?;
    a.c.execute("UPDATE reports SET approved_on = ?2 WHERE id = ?1", (sales, k.day(23)))?;
    Ok(json!({ "added": true }))
}

pub fn clear(a: &Act<'_>, _: &Value) -> Rpc {
    let d = a.data()?;
    let mut n = 0;
    for e in d.expenses.iter().filter(|e| e.sample) {
        expenses::remove(a, e.id)?;
        n += 1;
    }
    let d = a.data()?;
    for r in d.reports.iter().filter(|r| r.sample) {
        reports::remove(a, &d, r)?;
        n += 1;
    }
    let files = db::all(a.c, "SELECT file FROM receipt_jobs WHERE sample UNION SELECT receipt FROM card_lines WHERE sample AND receipt <> ''", [], |r| r.get(0))?;
    a.c.execute("DELETE FROM receipt_jobs WHERE sample", [])?;
    n += a.c.execute("DELETE FROM card_lines WHERE sample AND cancels IS NULL", [])? as i64;
    a.c.execute("DELETE FROM card_lines WHERE sample", [])?;
    receipts::drop_unused(a, &files)?;
    a.c.execute("DELETE FROM wallet WHERE sample", [])?;
    for id in db::all(a.c, "SELECT id FROM people WHERE sample AND NOT hidden", [], |r| r.get(0))? {
        setup::person_remove(a, id)?;
    }
    give_back_rules(a)?;
    Ok(json!({ "n": n }))
}

fn give_back_rules(a: &Act<'_>) -> Out<()> {
    let d = a.data()?;
    let kept: Vec<(i64, String)> = db::all(a.c, "SELECT id, sample_before FROM categories WHERE sample_before IS NOT NULL AND sample_rev = rev AND NOT sample", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    for (id, before) in kept {
        let Some(old) = d.category(id) else { continue };
        let was: Value = serde_json::from_str(&before).unwrap_or(Value::Null);
        let text = |k: &str| was[k].as_str().unwrap_or_default().to_string();
        let mut c = Category {
            limit_kind: text("limit_kind"),
            limit: was["limit"].as_i64(),
            from: text("from"),
            to: text("to"),
            no_deduct: was["no_deduct"] == true,
            need_others: was["need_others"] == true,
            need_memo: was["need_memo"] == true,
            memo_hint: text("memo_hint"),
            receipt: text("receipt"),
            ..old.clone()
        };
        c.put(a.c, a.now, &["limit", "limit_kind", "from", "to", "no_deduct", "need_memo"])?;
    }
    a.c.execute("UPDATE categories SET sample_before = NULL, sample_rev = NULL", [])?;
    // Lower ones first, so an upper one is only gone when nothing of the person is under it.
    for pass in ["parent IS NOT NULL", "parent IS NULL AND id NOT IN (SELECT parent FROM categories WHERE parent IS NOT NULL)"] {
        a.c.execute(&format!("DELETE FROM categories WHERE sample AND {pass} AND id NOT IN (SELECT category FROM expenses WHERE category IS NOT NULL)"), [])?;
    }
    let kept = db::setting(a.c, "sample_policy")?;
    let mut back = json!({});
    for key in ["max", "receipt_min"] {
        let set = &kept["set"][key];
        if set.is_object() && set["on"] == d.policy[key]["on"] && set["amount"] == d.policy[key]["amount"] {
            back[key] = kept["before"][key].clone();
        }
    }
    setup::policy_change(a, &d, &back)?;
    a.c.execute("DELETE FROM settings WHERE key = 'sample_policy'", [])?;
    Ok(())
}
