//! Everything that is saved, read in one go: what each screen and tool counts from. Writing goes row by row.
use crate::db;
use crate::rpc::{Out, user};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, Row, params_from_iter};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub const METHODS: [&str; 5] = ["personal_corp", "corp", "personal_card", "other_card", "cash"];

/// Paid with a person's own money: refunded unless told otherwise.
pub fn own_money(method: &str) -> bool {
    matches!(method, "personal_card" | "other_card" | "cash")
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Expense {
    pub id: i64,
    pub rev: i64,
    pub amount: i64,
    pub currency: String,
    pub rate: Option<String>,
    pub base: i64,
    pub vat: i64,
    pub vat_manual: bool,
    pub shop: String,
    pub biz_no: String,
    pub kind: String,
    pub address: String,
    pub date: String,
    pub time: String,
    pub method: String,
    pub last4: String,
    pub approval_no: String,
    pub person: i64,
    pub category: Option<i64>,
    pub category_by: String,
    pub memo: String,
    pub memo_by: String,
    pub share_mode: String,
    pub refund: bool,
    pub refund_manual: Option<i64>,
    pub source: String,
    pub notes: Vec<String>,
    pub doubts: Vec<String>,
    pub card_line: Option<i64>,
    pub split_of: String,
    pub report: Option<i64>,
    pub report_sort: i64,
    pub held: Value,
    pub frozen: Value,
    pub returned_on: Option<String>,
    pub return_reason: String,
    pub exported_on: Option<String>,
    pub fine_print: String,
    pub trashed_at: Option<i64>,
    pub sample: bool,
    pub created_at: i64,
    pub updated_at: i64,
    /// Who was there and their part of `amount`, the person who paid among them.
    pub attendees: Vec<(i64, i64)>,
    pub receipts: Vec<String>,
}

const EXPENSE: &str = "amount, currency, rate, base, vat, vat_manual, shop, biz_no, kind, address, date, time, method, last4, approval_no, person, category, category_by, memo, memo_by, share_mode, refund, refund_manual, source, notes, doubts, card_line, split_of, report, report_sort, held, frozen, returned_on, return_reason, exported_on, fine_print, trashed_at, sample, created_at, updated_at";

fn list(text: String) -> Vec<String> {
    serde_json::from_str(&text).unwrap_or_default()
}

fn any(text: Option<String>) -> Value {
    text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

fn kept(v: &Value) -> Option<String> {
    (!v.is_null()).then(|| v.to_string())
}

impl Expense {
    fn read(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Expense {
            amount: r.get(0)?,
            currency: r.get(1)?,
            rate: r.get(2)?,
            base: r.get(3)?,
            vat: r.get(4)?,
            vat_manual: r.get(5)?,
            shop: r.get(6)?,
            biz_no: r.get(7)?,
            kind: r.get(8)?,
            address: r.get(9)?,
            date: r.get(10)?,
            time: r.get(11)?,
            method: r.get(12)?,
            last4: r.get(13)?,
            approval_no: r.get(14)?,
            person: r.get(15)?,
            category: r.get(16)?,
            category_by: r.get(17)?,
            memo: r.get(18)?,
            memo_by: r.get(19)?,
            share_mode: r.get(20)?,
            refund: r.get(21)?,
            refund_manual: r.get(22)?,
            source: r.get(23)?,
            notes: list(r.get(24)?),
            doubts: list(r.get(25)?),
            card_line: r.get(26)?,
            split_of: r.get(27)?,
            report: r.get(28)?,
            report_sort: r.get(29)?,
            held: any(r.get(30)?),
            frozen: any(r.get(31)?),
            returned_on: r.get(32)?,
            return_reason: r.get(33)?,
            exported_on: r.get(34)?,
            fine_print: r.get(35)?,
            trashed_at: r.get(36)?,
            sample: r.get(37)?,
            created_at: r.get(38)?,
            updated_at: r.get(39)?,
            id: r.get(40)?,
            rev: r.get(41)?,
            attendees: vec![],
            receipts: vec![],
        })
    }

    fn cells(&self) -> Vec<Sql> {
        let t = |s: &str| Sql::Text(s.into());
        let o = |s: &Option<String>| s.clone().map_or(Sql::Null, Sql::Text);
        let n = |v: Option<i64>| v.map_or(Sql::Null, Sql::Integer);
        let b = |v: bool| Sql::Integer(v.into());
        vec![
            Sql::Integer(self.amount),
            t(&self.currency),
            o(&self.rate),
            Sql::Integer(self.base),
            Sql::Integer(self.vat),
            b(self.vat_manual),
            t(&self.shop),
            t(&self.biz_no),
            t(&self.kind),
            t(&self.address),
            t(&self.date),
            t(&self.time),
            t(&self.method),
            t(&self.last4),
            t(&self.approval_no),
            Sql::Integer(self.person),
            n(self.category),
            t(&self.category_by),
            t(&self.memo),
            t(&self.memo_by),
            t(&self.share_mode),
            b(self.refund),
            n(self.refund_manual),
            t(&self.source),
            t(&json!(self.notes).to_string()),
            t(&json!(self.doubts).to_string()),
            n(self.card_line),
            t(&self.split_of),
            n(self.report),
            Sql::Integer(self.report_sort),
            o(&kept(&self.held)),
            o(&kept(&self.frozen)),
            o(&self.returned_on),
            t(&self.return_reason),
            o(&self.exported_on),
            t(&self.fine_print),
            n(self.trashed_at),
            b(self.sample),
            Sql::Integer(self.created_at),
            Sql::Integer(self.updated_at),
        ]
    }

    /// Writes the row and its attendees: a new one when `id` is 0. `fields` are the names of what changed.
    pub fn put(&mut self, c: &Connection, now: i64, fields: &[&str]) -> Out<()> {
        self.updated_at = now;
        let names: Vec<&str> = EXPENSE.split(", ").collect();
        if self.id == 0 {
            self.created_at = now;
            self.rev = 1;
            let marks = vec!["?"; names.len()].join(", ");
            c.prepare_cached(&format!("INSERT INTO expenses ({EXPENSE}) VALUES ({marks})"))?.execute(params_from_iter(self.cells()))?;
            self.id = c.last_insert_rowid();
        } else {
            self.rev += 1;
            let set: Vec<String> = names.iter().map(|n| format!("{n} = ?")).collect();
            let mut cells = self.cells();
            cells.extend([Sql::Integer(self.rev), Sql::Integer(self.id)]);
            c.prepare_cached(&format!("UPDATE expenses SET {}, rev = ? WHERE id = ?", set.join(", ")))?.execute(params_from_iter(cells))?;
            note_change(c, "expense", self.id, self.rev, fields)?;
            c.prepare_cached("DELETE FROM attendees WHERE expense = ?1")?.execute([self.id])?;
        }
        for (i, (person, share)) in self.attendees.iter().enumerate() {
            c.prepare_cached("INSERT INTO attendees (expense, person, sort, share) VALUES (?1, ?2, ?3, ?4)")?.execute((self.id, person, i as i64, share))?;
        }
        Ok(())
    }

    pub fn note(&mut self, name: &str) {
        if !self.notes.iter().any(|n| n == name) {
            self.notes.push(name.into());
        }
    }

    pub fn share_equally(&mut self) {
        self.share_mode = "equal".into();
        let shares = crate::money::split(self.amount, self.attendees.len());
        for (a, share) in self.attendees.iter_mut().zip(shares) {
            a.1 = share;
        }
    }

    pub fn month(&self) -> &str {
        self.date.get(..7).unwrap_or_default()
    }
}

/// Which fields changed at which rev, so a late save can tell what is new.
pub fn note_change(c: &Connection, kind: &str, id: i64, rev: i64, fields: &[&str]) -> Out<()> {
    let key = format!("changes.{kind}.{id}");
    let mut all = match db::setting(c, &key)? {
        Value::Array(a) => a,
        _ => vec![],
    };
    all.push(json!([rev, fields]));
    let from = all.len().saturating_sub(30);
    db::put_setting(c, &key, &json!(all[from..]))?;
    Ok(())
}

pub fn changed_since(c: &Connection, kind: &str, id: i64, rev: i64) -> Out<Vec<String>> {
    let all = db::setting(c, &format!("changes.{kind}.{id}"))?;
    let mut out: Vec<String> = vec![];
    for one in all.as_array().into_iter().flatten().filter(|o| o[0].as_i64() > Some(rev)) {
        for f in one[1].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if !out.iter().any(|o| o == f) {
                out.push(f.into());
            }
        }
    }
    Ok(out)
}

pub fn forget_changes(c: &Connection, kind: &str, id: i64) -> Out<()> {
    c.execute("DELETE FROM settings WHERE key = ?1", [format!("changes.{kind}.{id}")])?;
    Ok(())
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub id: i64,
    pub rev: i64,
    pub title: String,
    pub title_auto: bool,
    pub state: String,
    pub submitter: String,
    pub approver: String,
    pub submitted_on: Option<String>,
    pub resubmitted_on: Option<String>,
    pub submitted_at: Option<i64>,
    pub returned_on: Option<String>,
    pub return_reason: String,
    pub approved_on: Option<String>,
    pub fields: Value,
    pub exported_on: Option<String>,
    pub sample: bool,
    pub created_at: i64,
}

impl Report {
    fn read(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Report {
            id: r.get(0)?,
            rev: r.get(1)?,
            title: r.get(2)?,
            title_auto: r.get(3)?,
            state: r.get(4)?,
            submitter: r.get(5)?,
            approver: r.get(6)?,
            submitted_on: r.get(7)?,
            resubmitted_on: r.get(8)?,
            submitted_at: r.get(9)?,
            returned_on: r.get(10)?,
            return_reason: r.get(11)?,
            approved_on: r.get(12)?,
            fields: any(r.get(13)?),
            exported_on: r.get(14)?,
            sample: r.get(15)?,
            created_at: r.get(16)?,
        })
    }

    pub fn put(&mut self, c: &Connection, now: i64, fields: &[&str]) -> Out<()> {
        if self.fields.is_null() {
            self.fields = json!([]);
        }
        if self.id == 0 {
            c.execute("INSERT INTO reports (title, state, created_at, updated_at) VALUES ('', 'draft', ?1, ?1)", [now])?;
            self.id = c.last_insert_rowid();
            self.created_at = now;
            self.rev = 1;
        } else {
            self.rev += 1;
            note_change(c, "report", self.id, self.rev, fields)?;
        }
        c.execute(
            "UPDATE reports SET rev = ?2, title = ?3, title_auto = ?4, state = ?5, submitter = ?6, approver = ?7, submitted_on = ?8, resubmitted_on = ?9,
             submitted_at = ?10, returned_on = ?11, return_reason = ?12, approved_on = ?13, fields = ?14, exported_on = ?15, sample = ?16, updated_at = ?17 WHERE id = ?1",
            rusqlite::params![
                self.id,
                self.rev,
                self.title,
                self.title_auto,
                self.state,
                self.submitter,
                self.approver,
                self.submitted_on,
                self.resubmitted_on,
                self.submitted_at,
                self.returned_on,
                self.return_reason,
                self.approved_on,
                self.fields.to_string(),
                self.exported_on,
                self.sample,
                now
            ],
        )?;
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    pub id: i64,
    pub rev: i64,
    pub date: String,
    pub time: String,
    pub issuer: String,
    pub last4: String,
    pub approval_no: String,
    pub shop: String,
    pub biz_no: String,
    pub kind: String,
    pub address: String,
    pub supply: Option<i64>,
    pub vat: i64,
    pub service: i64,
    pub total: i64,
    pub currency: String,
    pub deductible: Option<bool>,
    pub remark: String,
    pub nth: i64,
    pub cancels: Option<i64>,
    pub receipt: String,
    pub sample: bool,
}

const LINE: &str = "date, time, issuer, last4, approval_no, shop, biz_no, kind, address, supply, vat, service, total, currency, deductible, remark, nth, cancels, receipt, sample";

impl Line {
    fn read(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Line {
            date: r.get(0)?,
            time: r.get(1)?,
            issuer: r.get(2)?,
            last4: r.get(3)?,
            approval_no: r.get(4)?,
            shop: r.get(5)?,
            biz_no: r.get(6)?,
            kind: r.get(7)?,
            address: r.get(8)?,
            supply: r.get(9)?,
            vat: r.get(10)?,
            service: r.get(11)?,
            total: r.get(12)?,
            currency: r.get(13)?,
            deductible: r.get(14)?,
            remark: r.get(15)?,
            nth: r.get(16)?,
            cancels: r.get(17)?,
            receipt: r.get(18)?,
            sample: r.get(19)?,
            id: r.get(20)?,
            rev: r.get(21)?,
        })
    }

    pub fn add(&mut self, c: &Connection, now: i64) -> Out<()> {
        c.prepare_cached(&format!("INSERT INTO card_lines ({LINE}, created_at, updated_at) VALUES ({}, ?21, ?21)", (1..=20).map(|n| format!("?{n}")).collect::<Vec<_>>().join(", ")))?
            .execute(rusqlite::params![
                self.date,
                self.time,
                self.issuer,
                self.last4,
                self.approval_no,
                self.shop,
                self.biz_no,
                self.kind,
                self.address,
                self.supply,
                self.vat,
                self.service,
                self.total,
                self.currency,
                self.deductible,
                self.remark,
                self.nth,
                self.cancels,
                self.receipt,
                self.sample,
                now
            ])?;
        self.id = c.last_insert_rowid();
        self.rev = 1;
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Category {
    pub id: i64,
    pub rev: i64,
    pub parent: Option<i64>,
    pub name: String,
    pub code: String,
    pub on: bool,
    pub sort: i64,
    pub limit_kind: String,
    pub limit: Option<i64>,
    pub from: String,
    pub to: String,
    pub no_deduct: bool,
    pub need_others: bool,
    pub need_memo: bool,
    pub memo_hint: String,
    pub receipt: String,
    pub sample: bool,
}

const CATEGORY: &str = "id, rev, parent, name, code, is_on, sort, limit_kind, limit_amount, time_from, time_to, no_deduct, need_others, need_memo, memo_hint, receipt, sample";

impl Category {
    fn read(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Category {
            id: r.get(0)?,
            rev: r.get(1)?,
            parent: r.get(2)?,
            name: r.get(3)?,
            code: r.get(4)?,
            on: r.get(5)?,
            sort: r.get(6)?,
            limit_kind: r.get(7)?,
            limit: r.get(8)?,
            from: r.get(9)?,
            to: r.get(10)?,
            no_deduct: r.get(11)?,
            need_others: r.get(12)?,
            need_memo: r.get(13)?,
            memo_hint: r.get(14)?,
            receipt: r.get(15)?,
            sample: r.get(16)?,
        })
    }

    pub fn put(&mut self, c: &Connection, now: i64, fields: &[&str]) -> Out<()> {
        if self.id == 0 {
            c.execute("INSERT INTO categories (name, created_at, updated_at) VALUES ('', ?1, ?1)", [now])?;
            self.id = c.last_insert_rowid();
            self.rev = 1;
        } else {
            self.rev += 1;
            note_change(c, "category", self.id, self.rev, fields)?;
        }
        c.execute(
            "UPDATE categories SET rev = ?2, parent = ?3, name = ?4, code = ?5, is_on = ?6, sort = ?7, limit_kind = ?8, limit_amount = ?9, time_from = ?10, time_to = ?11,
             no_deduct = ?12, need_others = ?13, need_memo = ?14, memo_hint = ?15, receipt = ?16, sample = ?17, updated_at = ?18 WHERE id = ?1",
            rusqlite::params![
                self.id,
                self.rev,
                self.parent,
                self.name,
                self.code,
                self.on,
                self.sort,
                self.limit_kind,
                self.limit,
                self.from,
                self.to,
                self.no_deduct,
                self.need_others,
                self.need_memo,
                self.memo_hint,
                self.receipt,
                self.sample,
                now
            ],
        )?;
        Ok(())
    }

    /// The rules of the category, without its name, code and place.
    pub fn rules(&self) -> Value {
        json!({ "limit_kind": self.limit_kind, "limit": self.limit, "from": self.from, "to": self.to, "no_deduct": self.no_deduct,
            "need_others": self.need_others, "need_memo": self.need_memo, "memo_hint": self.memo_hint, "receipt": self.receipt })
    }

    pub fn take_rules(&mut self, of: &Category) {
        let mine = std::mem::take(self);
        *self = Category { id: mine.id, rev: mine.rev, parent: mine.parent, name: mine.name, code: mine.code, on: mine.on, sort: mine.sort, sample: mine.sample, ..of.clone() };
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Person {
    pub id: i64,
    pub rev: i64,
    pub name: String,
    pub team: String,
    pub inside: bool,
    pub me: bool,
    pub hidden: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Card {
    pub last4: String,
    pub name: String,
    pub kind: String,
    pub person: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AutoRule {
    pub id: i64,
    pub shop: String,
    pub key: String,
    pub category: Option<i64>,
    pub memo: String,
}

/// What a category was when the report was handed in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Limit {
    pub category: i64,
    pub kind: String,
    pub amount: i64,
}

#[derive(Clone, Default)]
pub struct Data {
    pub rev: i64,
    pub today: String,
    pub base: String,
    pub vat_rate: i64,
    pub title_form: String,
    pub country: String,
    pub accounts: Value,
    pub policy: Value,
    pub policy_rev: i64,
    pub ai_notice: bool,
    pub people: Vec<Person>,
    pub cards: Vec<Card>,
    pub categories: Vec<Category>,
    pub rules: Vec<AutoRule>,
    pub reports: Vec<Report>,
    pub lines: Vec<Line>,
    pub expenses: Vec<Expense>,
    pub not_same: HashMap<(i64, i64), String>,
    pub holidays: HashSet<String>,
    expense_at: HashMap<i64, usize>,
    report_at: HashMap<i64, usize>,
    line_at: HashMap<i64, usize>,
    category_at: HashMap<i64, usize>,
    person_at: HashMap<i64, usize>,
}

pub const POLICIES: [&str; 9] = ["max", "receipt_min", "real_receipt", "guest_year", "block_no_category", "block_violation", "expiry", "expiry_returned", "block_new_after_return"];

pub fn policy_start() -> Value {
    json!({ "max": { "on": false, "amount": null }, "receipt_min": { "on": false, "amount": null }, "real_receipt": { "on": false }, "guest_year": { "on": false, "amount": null },
        "block_no_category": { "on": false }, "block_violation": { "on": false }, "expiry": { "on": false, "days": null, "weekdays": false },
        "expiry_returned": { "on": false, "days": null, "weekdays": false }, "block_new_after_return": { "on": false } })
}

impl Data {
    pub fn load(c: &Connection, today: &str) -> Out<Self> {
        let mut settings: Map<String, Value> = db::all(c, "SELECT key, value FROM settings WHERE key NOT LIKE 'changes.%' AND key NOT LIKE 'export.%'", [], |r| Ok((r.get(0)?, any(r.get(1)?))))?.into_iter().collect();
        let mut take = |k: &str| settings.remove(k).unwrap_or(Value::Null);
        let mut policy = policy_start();
        if let Value::Object(saved) = take("policy") {
            for (k, v) in saved {
                policy[k] = v;
            }
        }
        let mut d = Data {
            today: today.into(),
            rev: take("rev").as_i64().unwrap_or(0),
            base: take("base_currency").as_str().unwrap_or("KRW").into(),
            vat_rate: take("vat_rate").as_i64().unwrap_or(0),
            title_form: take("title_form").as_str().unwrap_or("{submitter} {from} ~ {to}").into(),
            country: take("country").as_str().unwrap_or("KR").into(),
            accounts: take("accounts"),
            policy,
            policy_rev: take("policy_rev").as_i64().unwrap_or(1),
            ai_notice: take("ai_notice") == true,
            ..Data::default()
        };
        d.people = db::all(c, "SELECT id, rev, name, team, inside, me, hidden FROM people ORDER BY me DESC, id", [], |r| {
            Ok(Person { id: r.get(0)?, rev: r.get(1)?, name: r.get(2)?, team: r.get(3)?, inside: r.get(4)?, me: r.get(5)?, hidden: r.get(6)? })
        })?;
        d.cards = db::all(c, "SELECT last4, name, kind, person FROM wallet ORDER BY last4", [], |r| Ok(Card { last4: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, person: r.get(3)? }))?;
        let all = db::all(c, &format!("SELECT {CATEGORY} FROM categories ORDER BY sort, id"), [], Category::read)?;
        for top in all.iter().filter(|c| c.parent.is_none()) {
            d.categories.push(top.clone());
            d.categories.extend(all.iter().filter(|c| c.parent == Some(top.id)).cloned());
        }
        d.rules = db::all(c, "SELECT id, shop, shop_key, category, memo FROM auto_rules ORDER BY shop, id", [], |r| {
            Ok(AutoRule { id: r.get(0)?, shop: r.get(1)?, key: r.get(2)?, category: r.get(3)?, memo: r.get(4)? })
        })?;
        d.reports = db::all(
            c,
            "SELECT id, rev, title, title_auto, state, submitter, approver, submitted_on, resubmitted_on, submitted_at, returned_on, return_reason, approved_on, fields, exported_on, sample, created_at
             FROM reports ORDER BY id DESC",
            [],
            Report::read,
        )?;
        d.lines = db::all(c, &format!("SELECT {LINE}, id, rev FROM card_lines ORDER BY date DESC, time DESC, id DESC"), [], Line::read)?;
        d.expenses = db::all(c, &format!("SELECT {EXPENSE}, id, rev FROM expenses ORDER BY date DESC, time DESC, id DESC"), [], Expense::read)?;
        d.index();
        for (e, p, share) in db::all(c, "SELECT expense, person, share FROM attendees ORDER BY expense, sort", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
            if let Some(i) = d.expense_at.get(&e) {
                d.expenses[*i].attendees.push((p, share));
            }
        }
        for (e, f) in db::all(c, "SELECT expense, file FROM receipts ORDER BY expense, sort", [], |r| Ok((r.get(0)?, r.get(1)?)))? {
            if let Some(i) = d.expense_at.get(&e) {
                d.expenses[*i].receipts.push(f);
            }
        }
        d.not_same = db::all(c, "SELECT a, b, print FROM not_same", [], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?.into_iter().collect();
        for days in db::all(c, "SELECT days FROM holidays WHERE country = ?1", [&d.country], |r| r.get::<_, String>(0))? {
            d.holidays.extend(list(days));
        }
        Ok(d)
    }

    fn index(&mut self) {
        self.expense_at = self.expenses.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        self.report_at = self.reports.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        self.line_at = self.lines.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        self.category_at = self.categories.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        self.person_at = self.people.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
    }

    /// The same data with this expense in it, as if it were saved.
    pub fn with(&mut self, e: Expense) {
        match self.expense_at.get(&e.id) {
            Some(i) => self.expenses[*i] = e,
            None => {
                self.expense_at.insert(e.id, self.expenses.len());
                self.expenses.push(e);
            }
        }
    }

    /// The same for a category that a table is about to make or change.
    pub fn pretend_category(&mut self, mut c: Category) {
        if let Some(i) = self.category_at.get(&c.id) {
            self.categories[*i] = c;
            return;
        }
        c.id = -1 - self.categories.len() as i64;
        self.category_at.insert(c.id, self.categories.len());
        self.categories.push(c);
    }

    pub fn expense(&self, id: i64) -> Option<&Expense> {
        self.expense_at.get(&id).map(|i| &self.expenses[*i])
    }

    pub fn report(&self, id: i64) -> Option<&Report> {
        self.report_at.get(&id).map(|i| &self.reports[*i])
    }

    pub fn need_report(&self, id: &Value) -> Out<&Report> {
        id.as_i64().and_then(|id| self.report(id)).ok_or_else(|| user("error.gone"))
    }

    pub fn line(&self, id: i64) -> Option<&Line> {
        self.line_at.get(&id).map(|i| &self.lines[*i])
    }

    pub fn category(&self, id: i64) -> Option<&Category> {
        self.category_at.get(&id).map(|i| &self.categories[*i])
    }

    pub fn person(&self, id: i64) -> Option<&Person> {
        self.person_at.get(&id).map(|i| &self.people[*i])
    }

    pub fn me(&self) -> i64 {
        self.people.iter().find(|p| p.me).map_or(0, |p| p.id)
    }

    pub fn card(&self, last4: &str) -> Option<&Card> {
        self.cards.iter().find(|c| !last4.is_empty() && c.last4 == last4)
    }

    pub fn state<'a>(&'a self, e: &Expense) -> &'a str {
        if e.trashed_at.is_some() {
            return "trash";
        }
        e.report.and_then(|r| self.report(r)).map_or("loose", |r| &r.state)
    }

    /// Not handed in yet: everything about it can still change.
    pub fn is_open(&self, e: &Expense) -> bool {
        matches!(self.state(e), "loose" | "draft")
    }

    /// A category that is on, and so is the one above it.
    pub fn is_on(&self, c: &Category) -> bool {
        c.on && c.parent.and_then(|p| self.category(p)).is_none_or(|p| p.on)
    }

    pub fn full_name(&self, id: i64) -> String {
        let Some(c) = self.category(id) else { return String::new() };
        match c.parent.and_then(|p| self.category(p)) {
            Some(p) => format!("{} - {}", p.name, c.name),
            None => c.name.clone(),
        }
    }

    pub fn code(&self, id: i64) -> String {
        let Some(c) = self.category(id) else { return String::new() };
        if !c.code.is_empty() {
            return c.code.clone();
        }
        c.parent.and_then(|p| self.category(p)).map(|p| p.code.clone()).unwrap_or_default()
    }

    /// The name shown for an expense: one that was handed in keeps the name of a category deleted since.
    pub fn category_name(&self, e: &Expense) -> String {
        match e.category {
            Some(id) => self.full_name(id),
            None => e.held["name"].as_str().unwrap_or_default().into(),
        }
    }

    /// What is written down when a report is handed in.
    pub fn hold(&self, category: Option<i64>) -> Value {
        let Some(c) = category.and_then(|id| self.category(id)) else { return Value::Null };
        json!({ "category": c.id, "name": self.full_name(c.id), "code": self.code(c.id), "limit_kind": c.limit_kind, "limit": c.limit, "no_deduct": c.no_deduct })
    }

    pub fn limit_of(&self, e: &Expense) -> Option<Limit> {
        let (category, kind, amount) = if !e.held.is_null() && !self.is_open(e) {
            (e.held["category"].as_i64()?, e.held["limit_kind"].as_str()?, e.held["limit"].as_i64())
        } else {
            let c = self.category(e.category?)?;
            (c.id, c.limit_kind.as_str(), c.limit)
        };
        (kind != "none").then(|| Limit { category, kind: kind.into(), amount: amount.unwrap_or(0) })
    }

    pub fn is_policy(&self, key: &str) -> bool {
        self.policy[key]["on"] == true
    }

    /// The amount of a common rule that is on.
    pub fn policy_amount(&self, key: &str) -> Option<i64> {
        self.is_policy(key).then(|| self.policy[key]["amount"].as_i64()).flatten()
    }

    /// Expenses of a report in the order they were put in.
    pub fn of_report(&self, id: i64) -> Vec<&Expense> {
        let mut out: Vec<&Expense> = self.expenses.iter().filter(|e| e.report == Some(id) && e.trashed_at.is_none()).collect();
        out.sort_by_key(|e| (e.report_sort, e.id));
        out
    }

    pub fn rule_for(&self, shop: &str) -> Option<&AutoRule> {
        let key = crate::words::tidy(shop);
        self.rules.iter().find(|r| r.key == key)
    }
}

/// Ids in the order given, each once.
pub fn ids(args: &Value, key: &str) -> Vec<i64> {
    let mut seen = HashSet::new();
    args[key].as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|i| seen.insert(*i)).collect()
}
