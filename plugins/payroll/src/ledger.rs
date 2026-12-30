//! One month's ledger: made, filled in, closed and opened again. An open one is calculated each time it is read, a closed one is
//! what it was when it was closed.
use crate::book::{Book, MOST, clip};
use crate::calc::{self, Entries, Rec, Set, Sheet, Totals};
use crate::item::{self, Kind};
use crate::rpc::{Out, Rpc, s, user, user_with};
use crate::say::hundredths;
use crate::{day, db, issue};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const MEMO: usize = 500;
const WORD: usize = 200;
const WHY: usize = 100;
/// Names in one message.
const NAMED: usize = 5;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Ledger {
    pub month: String,
    pub pay_day: String,
    pub closed_at: Option<i64>,
    pub left_out: Vec<i64>,
    /// What the person said is fine, with the values it was said about.
    pub seen: BTreeMap<String, String>,
    pub memo: String,
    pub word: String,
    pub review: Value,
    pub undo: Value,
    pub draft: Value,
    pub sample: bool,
}

impl Ledger {
    pub fn closed(&self) -> bool {
        self.closed_at.is_some()
    }
}

pub fn find(c: &Connection, month: &str) -> Out<Option<Ledger>> {
    let sql = "SELECT month, pay_day, closed_at, left_out, seen, memo, word, review, undo, draft, sample FROM ledgers WHERE month = ?1";
    Ok(db::one(c, sql, [month], |r| {
        Ok(Ledger {
            month: r.get(0)?,
            pay_day: r.get(1)?,
            closed_at: r.get(2)?,
            left_out: serde_json::from_value(db::json_at(r, 3)?).unwrap_or_default(),
            seen: serde_json::from_value(db::json_at(r, 4)?).unwrap_or_default(),
            memo: r.get(5)?,
            word: r.get(6)?,
            review: db::json_at(r, 7)?,
            undo: db::json_at(r, 8)?,
            draft: db::json_at(r, 9)?,
            sample: r.get(10)?,
        })
    })?)
}

pub fn get(c: &Connection, month: &str) -> Out<Ledger> {
    find(c, month)?.ok_or_else(|| user("error.no_ledger"))
}

/// One that can still be changed.
pub fn open(c: &Connection, month: &str) -> Out<Ledger> {
    let l = get(c, month)?;
    if l.closed() { Err(user("error.closed")) } else { Ok(l) }
}

/// The month asked for, or the latest there is.
pub fn pick(c: &Connection, month: &str) -> Out<Option<String>> {
    if !month.is_empty() && find(c, month)?.is_some() {
        return Ok(Some(month.into()));
    }
    Ok(db::one(c, "SELECT max(month) FROM ledgers", [], |r| r.get::<_, Option<String>>(0))?.flatten())
}

/// Every open month, the earliest first.
/// Where changed terms start unless said otherwise: the first ledger that is open, else this month.
pub fn work_month(c: &Connection) -> Out<String> {
    Ok(open_months(c)?.into_iter().next().unwrap_or_else(|| day::month_of(day::today()).max(item::FIRST_MONTH.into())))
}

pub fn open_months(c: &Connection) -> Out<Vec<String>> {
    Ok(db::all(c, "SELECT month FROM ledgers WHERE closed_at IS NULL ORDER BY month", [], |r| r.get(0))?)
}

pub fn entries(c: &Connection, month: &str) -> Out<Entries> {
    let records = db::all(c, "SELECT staff, item, value, quotes FROM records WHERE month = ?1", [month], |r| {
        Ok(((r.get(0)?, r.get(1)?), Rec { value: r.get(2)?, quotes: serde_json::from_value(db::json_at(r, 3)?).unwrap_or_default() }))
    })?;
    let amounts = db::all(c, "SELECT staff, item, amount, why FROM amounts WHERE month = ?1", [month], |r| Ok(((r.get(0)?, r.get(1)?), Set { amount: r.get(2)?, why: r.get(3)? })))?;
    Ok(Entries { records: records.into_iter().collect(), amounts: amounts.into_iter().collect() })
}

/// The ledger as it would be with these entries.
pub fn sheet_with(book: &Book, l: &Ledger, e: &Entries) -> Sheet {
    calc::sheet(book, &l.month, &l.pay_day, &l.left_out, e)
}

pub fn sheet(c: &Connection, book: &Book, l: &Ledger) -> Out<Sheet> {
    if l.closed() {
        let kept: Option<String> = db::one(c, "SELECT frozen FROM ledgers WHERE month = ?1", [&l.month], |r| r.get(0))?.flatten();
        return serde_json::from_str(&kept.unwrap_or_default()).map_err(|e| {
            eprintln!("closed ledger {}: {e}", l.month);
            user("error.storage")
        });
    }
    Ok(sheet_with(book, l, &entries(c, &l.month)?))
}

/// The ledger of the month right before, if there is one.
pub fn before(c: &Connection, book: &Book, month: &str) -> Out<Option<Sheet>> {
    find(c, &day::shift(month, -1))?.map(|l| sheet(c, book, &l)).transpose()
}

pub fn totals(c: &Connection, book: &Book, month: &str) -> Out<Totals> {
    let kept = db::one(c, "SELECT totals FROM ledgers WHERE month = ?1 AND closed_at IS NOT NULL", [month], |r| db::json_at(r, 0))?;
    match kept.and_then(|v| serde_json::from_value(v).ok()) {
        Some(t) => Ok(t),
        None => Ok(sheet(c, book, &get(c, month)?)?.totals()),
    }
}

// ---------- making and closing ----------

/// The month after the last ledger, or this month.
pub fn next_month(c: &Connection) -> Out<String> {
    Ok(match pick(c, "")? {
        Some(last) => day::shift(&last, 1),
        None => day::month_of(day::today()).max(item::FIRST_MONTH.into()),
    })
}

/// The last ledger before a month, to take hours from.
fn source(c: &Connection, month: &str) -> Out<Option<String>> {
    Ok(db::one(c, "SELECT max(month) FROM ledgers WHERE month < ?1", [month], |r| r.get::<_, Option<String>>(0))?.flatten())
}

/// What a new ledger would be like.
pub fn preview(c: &Connection, v: &Value) -> Rpc {
    let month = Some(s(v, "month")).filter(|m| !m.is_empty()).map_or_else(|| next_month(c), Ok)?;
    let book = Book::load(c)?;
    let from = source(c, &month)?;
    let count = |kinds: &str| -> Out<i64> {
        let Some(from) = &from else { return Ok(0) };
        Ok(db::count(c, &format!("SELECT count(*) FROM records JOIN items ON items.id = item WHERE month = ?1 AND kind IN ({kinds})"), [from])?)
    };
    Ok(json!({
        "month": month, "pay_day": book.settings.pay_day_of(&month), "people": calc::members(&book, &month, &[]).count(), "exists": find(c, &month)?.is_some(),
        "early": month.as_str() < item::FIRST_MONTH, "from": from, "hours": count("'hours', 'days'")?, "once": count("'once'")?,
    }))
}

/// `hours` and `once` bring those entries over from the ledger before.
pub fn create(c: &Connection, v: &Value, sample: bool) -> Rpc {
    let month = Some(s(v, "month")).filter(|m| !m.is_empty()).map_or_else(|| next_month(c), Ok)?;
    item::check_month(&month)?;
    if find(c, &month)?.is_some() {
        return Err(user("bad.month_same"));
    }
    let book = Book::load(c)?;
    let pay_day = pay_day(v, &month)?.unwrap_or_else(|| book.settings.pay_day_of(&month));
    c.execute("INSERT INTO ledgers (month, pay_day, sample) VALUES (?1, ?2, ?3)", params![month, pay_day, sample])?;
    if let Some(from) = source(c, &month)? {
        for (on, kinds) in [(&v["hours"], "'hours', 'days'"), (&v["once"], "'once'")] {
            if *on == true {
                c.execute(&format!("INSERT INTO records (month, staff, item, value) SELECT ?1, staff, item, value FROM records JOIN items ON items.id = item WHERE month = ?2 AND kind IN ({kinds})"), params![month, from])?;
            }
        }
        // Nobody who is not in the new ledger any more.
        let here: Vec<i64> = calc::members(&book, &month, &[]).map(|p| p.id).collect();
        for (who, _) in entries(c, &month)?.records.keys().filter(|(who, _)| !here.contains(who)) {
            c.execute("DELETE FROM records WHERE month = ?1 AND staff = ?2", params![month, who])?;
        }
    }
    db::bump(c)?;
    Ok(json!({ "month": month }))
}

fn pay_day(v: &Value, month: &str) -> Out<Option<String>> {
    if !v["pay_day"].is_string() {
        return Ok(None);
    }
    // Not before the month, and not years away: the day chooses the tax table.
    let day = s(v, "pay_day");
    let fine = day::read(&day).is_some() && day.as_str() >= month && day <= format!("{}-31", day::shift(month, 12));
    if fine { Ok(Some(day)) } else { Err(user("bad.pay_date")) }
}

pub fn save(c: &Connection, v: &Value) -> Rpc {
    let month = s(v, "month");
    let mut l = get(c, &month)?;
    // A note for oneself can be written at any time; the rest is on the payslips.
    if let Some(memo) = v["memo"].as_str() {
        l.memo = memo.trim().chars().take(MEMO).collect();
    }
    if ["pay_day", "word", "leave_out", "put_back"].iter().any(|k| !v[*k].is_null()) && l.closed() {
        return Err(user("error.closed"));
    }
    if let Some(word) = v["word"].as_str() {
        l.word = word.trim().chars().take(WORD).collect();
    }
    if let Some(day) = pay_day(v, &month)? {
        l.pay_day = day;
    }
    let ids = |k: &str| v[k].as_array().into_iter().flatten().filter_map(Value::as_i64).collect::<Vec<_>>();
    let book = Book::load(c)?;
    for id in ids("leave_out") {
        book.person(id).ok_or_else(|| user("error.no_staff"))?;
        if !l.left_out.contains(&id) {
            l.left_out.push(id);
        }
    }
    let back = ids("put_back");
    l.left_out.retain(|id| !back.contains(id));
    c.execute("UPDATE ledgers SET pay_day = ?2, memo = ?3, word = ?4, left_out = ?5 WHERE month = ?1", params![month, l.pay_day, l.memo, l.word, json!(l.left_out).to_string()])?;
    db::bump(c)?;
    Ok(json!({ "month": month }))
}

fn names(all: &[&str]) -> Value {
    let rest = all.len().saturating_sub(NAMED);
    let some = all.iter().take(NAMED).copied().collect::<Vec<_>>().join(", ");
    json!({ "names": if rest > 0 { format!("{some} +{rest}") } else { some }, "n": all.len() })
}

/// Why the ledger cannot be closed.
pub fn blocked(sheet: &Sheet) -> Option<crate::rpc::Fault> {
    let of = |f: fn(&calc::Line) -> bool| sheet.lines.iter().filter(|l| f(l)).map(|l| l.staff.name.as_str()).collect::<Vec<_>>();
    if sheet.lines.is_empty() {
        return Some(user("error.close_nobody"));
    }
    for (key, who) in [("error.close_no_terms", of(|l| l.terms.is_none())), ("error.close_negative", of(|l| l.net < 0))] {
        if !who.is_empty() {
            return Some(user_with(key, names(&who)));
        }
    }
    None
}

/// Closes it when nothing stands against it. `anyway`: with things left to look at. Without it they come back as `issues`.
pub fn close(c: &Connection, v: &Value) -> Rpc {
    let month = s(v, "month");
    let l = open(c, &month)?;
    let book = Book::load(c)?;
    let sheet = sheet(c, &book, &l)?;
    if let Some(e) = blocked(&sheet) {
        return Err(e);
    }
    let left = issue::list(&book, &l, &sheet, before(c, &book, &month)?.as_ref()).iter().filter(|i| !i.seen).count();
    if left > 0 && v["anyway"] != true {
        return Ok(json!({ "closed": false, "issues": left }));
    }
    c.execute(
        "UPDATE ledgers SET closed_at = ?2, frozen = ?3, totals = ?4, undo = NULL WHERE month = ?1",
        params![month, day::now_ms(), json!(sheet).to_string(), json!(sheet.totals()).to_string()],
    )?;
    db::bump(c)?;
    Ok(json!({ "closed": true, "issues": left }))
}

/// Whose pay would be another one if the closed ledger were calculated again now.
pub fn reopen_preview(c: &Connection, month: &str) -> Rpc {
    let l = get(c, month)?;
    if !l.closed() {
        return Err(user("error.not_closed"));
    }
    let book = Book::load(c)?;
    let (was, now) = (sheet(c, &book, &l)?, sheet_with(&book, &l, &entries(c, month)?));
    Ok(json!({ "changes": moved(&was, &now), "from": was.totals().net, "to": now.totals().net }))
}

/// Everyone whose net pay differs. Null: not in that ledger.
pub fn moved(was: &Sheet, now: &Sheet) -> Vec<Value> {
    let gone = was.lines.iter().filter(|l| now.line(l.staff.id).is_none()).map(|l| json!({ "staff": l.staff.id, "name": l.staff.name, "from": l.net, "to": null }));
    let here = now.lines.iter().filter_map(|l| {
        let from = was.line(l.staff.id).map(|w| w.net);
        (from != Some(l.net)).then(|| json!({ "staff": l.staff.id, "name": l.staff.name, "from": from, "to": l.net }))
    });
    here.chain(gone).collect()
}

pub fn reopen(c: &Connection, month: &str) -> Rpc {
    if !get(c, month)?.closed() {
        return Err(user("error.not_closed"));
    }
    c.execute("UPDATE ledgers SET closed_at = NULL, frozen = NULL, totals = NULL WHERE month = ?1", [month])?;
    db::bump(c)?;
    Ok(json!({ "month": month }))
}

pub fn delete(c: &Connection, month: &str) -> Rpc {
    if get(c, month)?.closed() {
        return Err(user("error.delete_closed"));
    }
    c.execute("DELETE FROM ledgers WHERE month = ?1", [month])?;
    db::bump(c)?;
    Ok(json!({ "month": month }))
}

// ---------- filling in ----------

/// Checks what is put in for one person and one item. None: the cell is emptied.
pub fn check_value(kind: Kind, pay: bool, v: &Value) -> Out<Option<i64>> {
    if v.is_null() || v == "" {
        return Ok(None);
    }
    let n = hundredths(v).ok_or_else(|| user("bad.number_only"))?;
    let value = match kind {
        Kind::Hours => Some(n).filter(|n| (0..=30_000).contains(n)).ok_or_else(|| user("bad.hours"))?,
        Kind::Days => Some(n).filter(|n| (0..=3_100).contains(n) && n % 50 == 0).ok_or_else(|| user("bad.days"))?,
        _ => {
            let won = n / 100;
            let fine = n % 100 == 0 && won.abs() <= MOST && (won >= 0 || !pay);
            Some(won).filter(|_| fine).ok_or_else(|| user(if pay || n % 100 != 0 { "bad.amount" } else { "bad.amount_most" }))?
        }
    };
    Ok(Some(value).filter(|n| *n != 0))
}

/// Without a value the record goes away.
pub fn put_record(c: &Connection, month: &str, staff: i64, item: i64, value: Option<i64>, quotes: &[String]) -> Out<()> {
    match value {
        None => c.execute("DELETE FROM records WHERE month = ?1 AND staff = ?2 AND item = ?3", params![month, staff, item])?,
        Some(n) => c.execute(
            "INSERT INTO records (month, staff, item, value, quotes) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE SET value = excluded.value, quotes = excluded.quotes",
            params![month, staff, item, n, json!(quotes).to_string()],
        )?,
    };
    Ok(())
}

/// The person and the item of a cell in an open ledger.
fn cell(c: &Connection, v: &Value) -> Out<(String, i64, item::Item)> {
    let month = s(v, "month");
    let l = open(c, &month)?;
    let book = Book::load(c)?;
    let staff = v["staff"].as_i64().unwrap_or(0);
    if !calc::members(&book, &month, &l.left_out).any(|p| p.id == staff) {
        return Err(user("error.not_in_ledger"));
    }
    let item = v["item"].as_i64().and_then(|id| book.item(id)).filter(|i| i.active).cloned().ok_or_else(|| user("error.no_item"))?;
    Ok((month, staff, item))
}

pub fn set_record(c: &Connection, v: &Value) -> Rpc {
    let (month, staff, item) = cell(c, v)?;
    if !item.kind.entered() {
        return Err(user("error.not_entered"));
    }
    let value = check_value(item.kind, item.pay, &v["value"])?;
    let old = entries(c, &month)?.records.get(&(staff, item.id)).cloned();
    let quotes: Vec<String> = v["quotes"].as_array().into_iter().flatten().filter_map(|q| q.as_str().map(String::from)).collect();
    if old.as_ref().map(|r| r.value) != value || !quotes.is_empty() {
        put_record(c, &month, staff, item.id, value, &quotes)?;
        db::bump(c)?;
    }
    Ok(json!({ "ok": true }))
}

/// An amount of this month in place of the calculated one. Null goes back to that.
pub fn set_amount(c: &Connection, v: &Value) -> Rpc {
    let (month, staff, item) = cell(c, v)?;
    if item.kind == Kind::Once {
        return set_record(c, &json!({ "month": month, "staff": staff, "item": item.id, "value": v["amount"] }));
    }
    if v["amount"].is_null() || v["amount"] == "" {
        c.execute("DELETE FROM amounts WHERE month = ?1 AND staff = ?2 AND item = ?3", params![month, staff, item.id])?;
    } else {
        let n = hundredths(&v["amount"]).filter(|n| n % 100 == 0 && (0..=MOST * 100).contains(n)).ok_or_else(|| user("bad.amount"))? / 100;
        c.execute(
            "INSERT INTO amounts (month, staff, item, amount, why) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE SET amount = excluded.amount, why = excluded.why",
            params![month, staff, item.id, n, clip(&s(v, "why"), WHY)],
        )?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true }))
}

/// Says that something to look at is fine as it is, until its values change.
pub fn see(c: &Connection, v: &Value) -> Rpc {
    let month = s(v, "month");
    let mut l = open(c, &month)?;
    let book = Book::load(c)?;
    let sheet = sheet(c, &book, &l)?;
    let id = s(v, "id");
    let all = issue::list(&book, &l, &sheet, before(c, &book, &month)?.as_ref());
    let found = all.iter().find(|i| i.id == id).ok_or_else(|| user("error.no_issue"))?;
    if !found.passes() {
        return Err(user("error.issue_stays"));
    }
    if v["seen"] == false { l.seen.remove(&id) } else { l.seen.insert(id, found.stamp.clone()) };
    c.execute("UPDATE ledgers SET seen = ?2 WHERE month = ?1", params![month, json!(l.seen).to_string()])?;
    db::bump(c)?;
    Ok(json!({ "ok": true }))
}

/// Keeps one JSON part of a ledger: `draft`, `review` or `undo`.
pub fn keep(c: &Connection, month: &str, part: &str, v: &Value) -> Out<()> {
    debug_assert!(["draft", "review", "undo"].contains(&part));
    let text = (!v.is_null()).then(|| v.to_string());
    c.execute(&format!("UPDATE ledgers SET {part} = ?2 WHERE month = ?1"), params![month, text])?;
    db::bump(c)?;
    Ok(())
}
