//! Expenses with their evidence, lines, files and refunds. The screen, bulk entry and the tools all save through `save`.
use crate::budget::Budget;
use crate::calc::{self, FUNDS, Funds, minus, payable, plus, sum};
use crate::checks::{self, Book};
use crate::files::{self, File};
use crate::project::{self, Project, funds_of, funds_text, parse, read_funds};
use crate::rpc::{Fault, Out, bad, day, ids, pick, strings, text, user, won};
use crate::text::Say;
use crate::util::comma;
use crate::{db, parse as reading, util};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, params, params_from_iter};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const KINDS: [&str; 4] = ["etax", "einvoice", "card", "other"];
pub const SUBS: [&str; 7] = ["income_report", "withholding_receipt", "giro", "travel", "resolution", "receipt", "etc"];
pub const VENDOR_TYPES: [&str; 3] = ["corp", "sole", "person"];
pub const PAYS: [&str; 4] = ["vendor", "grant", "card", "etc"];
pub const CONTRACTS: [&str; 5] = ["goods", "service", "build_general", "build_special", "build_other"];
pub const STATES: [&str; 3] = ["draft", "ready", "submitted"];
pub const MOST: i64 = 5000;
const LINES: usize = 50;
pub const FILES: usize = 30;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Evidence {
    pub id: i64,
    pub kind: String,
    pub number: String,
    pub date: String,
    pub issued: String,
    pub amount: Option<i64>,
    pub subs: Vec<String>,
    pub sub_text: String,
}

/// One line of an expense. `funds` is what was paid at first and `back` what refunds gave back.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part {
    pub id: i64,
    pub line_id: Option<i64>,
    pub goods: String,
    pub supply: i64,
    pub vat: i64,
    pub auto: bool,
    pub funds: Funds,
    pub back: Funds,
    pub back_supply: i64,
    pub back_vat: i64,
}

impl Part {
    pub fn left(&self) -> Funds {
        minus(&self.funds, &self.back)
    }
    pub fn exec(&self) -> i64 {
        sum(&self.left())
    }
    pub fn left_supply(&self) -> i64 {
        self.supply - self.back_supply
    }
    pub fn left_vat(&self) -> i64 {
        self.vat - self.back_vat
    }
    fn refunded(&self) -> bool {
        self.back_supply + self.back_vat > 0
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Refund {
    pub id: i64,
    pub line_id: i64,
    pub supply: i64,
    pub vat: i64,
    pub funds: Funds,
    pub reason: String,
    pub date: String,
    pub fee: i64,
    pub received: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Expense {
    pub id: i64,
    pub rev: i64,
    pub state: String,
    pub submitted_on: String,
    pub purpose: String,
    pub vendor: String,
    pub vendor_type: String,
    pub biz_no: String,
    pub sector: String,
    pub pay_method: String,
    pub holder: String,
    pub paid: String,
    pub contracted: String,
    pub delivered: String,
    pub contract_kind: String,
    pub withholding: i64,
    pub asset: bool,
    pub memo: String,
    pub evidence: Evidence,
    pub lines: Vec<Part>,
    pub files: Vec<File>,
    pub refunds: Vec<Refund>,
    /// `requested` while a request waits for an answer, else how it ended.
    pub review: String,
    /// What the person made of the model's remark.
    pub look: String,
}

impl Expense {
    pub fn gross(&self) -> i64 {
        self.lines.iter().map(|l| l.supply + l.vat).sum()
    }
    pub fn exec(&self) -> i64 {
        self.lines.iter().map(Part::exec).sum()
    }
    /// Every line was given back in full.
    pub fn cancelled(&self) -> bool {
        self.lines.iter().any(Part::refunded) && self.lines.iter().all(|l| l.left_supply() + l.left_vat() == 0)
    }
    /// The day two payments are compared by.
    pub fn pay_day(&self) -> &str {
        if self.paid.is_empty() { &self.evidence.date } else { &self.paid }
    }
    /// Undated ones are still being written, so they count as the newest.
    pub fn order(&self) -> (&str, i64) {
        (if self.evidence.date.is_empty() { "9" } else { &self.evidence.date }, if self.id > 0 { self.id } else { i64::MAX })
    }

    /// Fields to fill in before it can go into the portal.
    pub fn lacks(&self) -> Vec<String> {
        let mut out = vec![];
        for (at, empty) in [("purpose", self.purpose.is_empty()), ("vendor", self.vendor.is_empty()), ("evidence.date", self.evidence.date.is_empty())] {
            if empty {
                out.push(at.to_string());
            }
        }
        if self.evidence.kind == "other" && self.evidence.subs.is_empty() {
            out.push("evidence.subs".into());
        }
        if self.lines.is_empty() {
            out.push("lines".into());
        }
        for (n, l) in self.lines.iter().enumerate() {
            if l.line_id.is_none() {
                out.push(format!("lines.{n}.line_id"));
            }
            if l.supply + l.vat == 0 {
                out.push(format!("lines.{n}.supply"));
            } else if sum(&l.funds) == 0 {
                out.push(format!("lines.{n}.funds"));
            }
        }
        out
    }

    /// `disk`: the data folder, to see which files are gone from it.
    pub fn json(&self, p: &Project, disk: Option<&Path>) -> Value {
        let id = |n: i64| if n > 0 { json!(n) } else { Value::Null };
        let v = &self.evidence;
        let lines: Vec<Value> = self
            .lines
            .iter()
            .map(|l| {
                json!({ "id": id(l.id), "line_id": l.line_id, "goods": l.goods, "supply": l.supply, "vat": l.vat, "auto": l.auto, "funds": p.funds_json(&l.funds), "left_funds": p.funds_json(&l.left()),
                    "exec": sum(&l.funds), "outside": l.supply + l.vat - sum(&l.funds), "refunded": sum(&l.back), "left_exec": l.exec(), "left_supply": l.left_supply(), "left_vat": l.left_vat() })
            })
            .collect();
        json!({
            "id": id(self.id), "rev": self.rev, "state": self.state, "submitted_on": self.submitted_on, "purpose": self.purpose, "vendor": self.vendor, "vendor_type": self.vendor_type,
            "biz_no": self.biz_no, "sector": self.sector, "pay_method": self.pay_method, "holder": self.holder, "paid": self.paid, "contracted": self.contracted, "delivered": self.delivered,
            "contract_kind": self.contract_kind, "withholding": self.withholding, "asset": self.asset, "memo": self.memo,
            "evidence": { "id": id(v.id), "kind": v.kind, "number": v.number, "date": v.date, "issued": v.issued, "amount": v.amount, "subs": v.subs, "sub_text": v.sub_text },
            "lines": lines, "files": self.files.iter().map(|f| f.json(disk)).collect::<Vec<_>>(),
            "exec": self.exec(), "gross": self.gross(), "receive": self.gross() - self.withholding, "cancelled": self.cancelled(), "lacks": self.lacks(),
        })
    }

    /// The names of its budget items, each once.
    pub fn items(&self, b: &Budget) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for l in self.lines.iter().filter_map(|l| b.line(l.line_id?)) {
            if !out.contains(&l.item) {
                out.push(l.item.clone());
            }
        }
        out
    }
}

/// What a finding and a remark show of an expense.
pub fn brief(e: &Expense) -> Value {
    json!({ "id": e.id, "vendor": e.vendor, "date": e.evidence.date, "purpose": e.purpose, "number": e.evidence.number, "exec": e.exec() })
}

/// The names of missing fields, for a sentence.
pub fn lack_names(lacks: &[String], say: Say) -> String {
    let mut names: Vec<String> = vec![];
    for at in lacks {
        let last = at.rsplit('.').next().unwrap_or(at);
        let name = say.t(&format!("f.{}", if last == "line_id" { "line" } else { last }));
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(", ")
}

// ---------- reading ----------
/// All expenses of a project in the order they were added, or only one.
pub fn load(c: &Connection, project: i64, only: Option<i64>) -> Out<Vec<Expense>> {
    let (cond, key) = only.map_or(("e.project_id = ?1", project), |id| ("e.id = ?1", id));
    let mut all: Vec<Expense> = db::all(
        c,
        &format!(
            "SELECT e.id, e.rev, e.state, e.submitted_on, e.purpose, e.vendor, e.vendor_type, e.biz_no, e.sector, e.pay_method, e.holder, e.paid, e.contracted, e.delivered,
             e.contract_kind, e.withholding, e.asset, e.memo, v.id, v.kind, v.number, v.date, v.issued, v.amount, v.subs, v.sub_text, coalesce(k.state, '')
             FROM expenses e JOIN evidences v ON v.id = e.evidence_id LEFT JOIN looks k ON k.expense_id = e.id WHERE {cond} ORDER BY e.id"
        ),
        [key],
        |r| {
            let subs: String = r.get(24)?;
            Ok(Expense {
                id: r.get(0)?, rev: r.get(1)?, state: r.get(2)?, submitted_on: r.get(3)?, purpose: r.get(4)?, vendor: r.get(5)?, vendor_type: r.get(6)?, biz_no: r.get(7)?,
                sector: r.get(8)?, pay_method: r.get(9)?, holder: r.get(10)?, paid: r.get(11)?, contracted: r.get(12)?, delivered: r.get(13)?, contract_kind: r.get(14)?,
                withholding: r.get(15)?, asset: r.get(16)?, memo: r.get(17)?,
                evidence: Evidence {
                    id: r.get(18)?, kind: r.get(19)?, number: r.get(20)?, date: r.get(21)?, issued: r.get(22)?, amount: r.get(23)?,
                    subs: if subs == "[]" { vec![] } else { strings(&parse(&subs)) }, sub_text: r.get(25)?,
                },
                look: r.get(26)?,
                ..Default::default()
            })
        },
    )?;
    let at: HashMap<i64, usize> = all.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
    let parts = db::all(
        c,
        &format!("SELECT l.expense_id, l.id, l.line_id, l.goods, l.supply, l.vat, l.auto, l.funds FROM expense_lines l JOIN expenses e ON e.id = l.expense_id WHERE {cond} ORDER BY l.position, l.id"),
        [key],
        |r| {
            let funds = funds_of(&parse(&r.get::<_, String>(7)?));
            Ok((r.get::<_, i64>(0)?, Part { id: r.get(1)?, line_id: r.get(2)?, goods: r.get(3)?, supply: r.get(4)?, vat: r.get(5)?, auto: r.get(6)?, funds, ..Default::default() }))
        },
    )?;
    for (e, part) in parts {
        all[at[&e]].lines.push(part);
    }
    let back = db::all(
        c,
        &format!("SELECT f.expense_id, f.id, f.line_id, f.supply, f.vat, f.funds, f.reason, f.date, f.fee, f.received FROM refunds f JOIN expenses e ON e.id = f.expense_id WHERE {cond} ORDER BY f.id"),
        [key],
        |r| {
            let funds = funds_of(&parse(&r.get::<_, String>(5)?));
            Ok((r.get::<_, i64>(0)?, Refund { id: r.get(1)?, line_id: r.get(2)?, supply: r.get(3)?, vat: r.get(4)?, funds, reason: r.get(6)?, date: r.get(7)?, fee: r.get(8)?, received: r.get(9)? }))
        },
    )?;
    for (e, refund) in back {
        let e = &mut all[at[&e]];
        if let Some(l) = e.lines.iter_mut().find(|l| l.id == refund.line_id) {
            l.back = plus(&l.back, &refund.funds);
            l.back_supply += refund.supply;
            l.back_vat += refund.vat;
        }
        e.refunds.push(refund);
    }
    for (e, file) in files::linked(c, cond, key)? {
        all[at[&e]].files.push(file);
    }
    // The latest round comes last and is the one that counts.
    let sql = format!("SELECT w.expense_id, w.state, w.ours FROM reviews w JOIN expenses e ON e.id = w.expense_id WHERE {cond} ORDER BY w.round, w.id");
    for (e, state, ours) in db::all(c, &sql, [key], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
        all[at[&e]].review = if state == "requested" && !ours.is_empty() { ours } else { state };
    }
    Ok(all)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Expense>> {
    Ok(load(c, 0, Some(id))?.pop())
}

pub fn project_of(c: &Connection, id: i64) -> Out<Option<i64>> {
    Ok(db::one(c, "SELECT project_id FROM expenses WHERE id = ?1", [id], |r| r.get(0))?)
}

/// The project an expense is in, as arguments that name a project.
pub fn owner(c: &Connection, id: i64) -> Out<Value> {
    Ok(json!({ "project": project_of(c, id)?.ok_or_else(|| user("error.gone"))? }))
}

pub fn history(c: &Connection, id: i64) -> Out<Vec<Value>> {
    Ok(db::all(c, "SELECT at, who, what, field, before, after FROM history WHERE expense_id = ?1 ORDER BY id DESC", [id], |r| {
        Ok(json!({ "at": r.get::<_, i64>(0)?, "who": r.get::<_, String>(1)?, "what": r.get::<_, String>(2)?, "field": r.get::<_, String>(3)?, "before": r.get::<_, String>(4)?, "after": r.get::<_, String>(5)? }))
    })?)
}

pub fn log(c: &Connection, id: i64, who: &str, what: &str, field: &str, before: &str, after: &str) -> Out<()> {
    c.prepare_cached("INSERT INTO history (expense_id, at, who, what, field, before, after) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
        .execute(params![id, util::now_ms(), who, what, field, before, after])?;
    Ok(())
}

pub fn touch(c: &Connection, id: i64) -> Out<()> {
    c.prepare_cached("UPDATE expenses SET rev = rev + 1 WHERE id = ?1")?.execute([id])?;
    Ok(())
}

// ---------- what was sent, checked ----------
/// The budget the amount is divided by: the item's on the day, else the project's funds.
fn shares(b: &Budget, line: Option<i64>, date: &str) -> Funds {
    let of_line = line.map(|id| b.on(id, date)).unwrap_or_default();
    if sum(&of_line) > 0 { of_line } else { b.project.funds }
}

pub fn divide(b: &Budget, line: Option<i64>, date: &str, supply: i64, vat: i64) -> Funds {
    calc::split(payable(b.project.taxed, supply, vat), &shares(b, line, date), b.project.unit).unwrap_or_default()
}

/// Lays what was sent over what is saved: a field that was not sent stays.
fn over(saved: &mut Value, sent: &Value) {
    if let (Some(to), Some(from)) = (saved.as_object_mut(), sent.as_object()) {
        for (k, v) in from {
            match (to.get_mut(k), k.as_str()) {
                (Some(old), "evidence") => over(old, v),
                (Some(Value::Array(old)), "lines") if v.is_array() => {
                    let laid = |line: &Value| {
                        let mut whole = old.iter().find(|l| !l["id"].is_null() && l["id"] == line["id"]).cloned().unwrap_or_else(|| json!({}));
                        over(&mut whole, line);
                        whole
                    };
                    *old = v.as_array().into_iter().flatten().map(laid).collect();
                }
                _ => {
                    to.insert(k.clone(), v.clone());
                }
            }
        }
    }
}

/// `strict` off: for a preview, where a field that is not right yet counts as empty.
fn read(b: &Budget, v: &Value, cur: Option<&Expense>, strict: bool) -> Out<Expense> {
    fn soft<T: Default>(strict: bool, r: Out<T>) -> Out<T> {
        if strict { r } else { Ok(r.unwrap_or_default()) }
    }
    let words = |v: &Value, k: &str, most: usize, at: &str| soft(strict, text(&v[k], most, at));
    let mut e = Expense { id: cur.map_or(0, |e| e.id), rev: cur.map_or(0, |e| e.rev), state: cur.map_or("draft".into(), |e| e.state.clone()), submitted_on: cur.map_or(String::new(), |e| e.submitted_on.clone()), ..Default::default() };
    if let Some(cur) = cur {
        (e.refunds, e.files, e.review, e.look) = (cur.refunds.clone(), cur.files.clone(), cur.review.clone(), cur.look.clone());
    }
    e.purpose = words(v, "purpose", 200, "purpose")?;
    if e.purpose.is_empty() && strict {
        return Err(bad("required", "purpose"));
    }
    for (k, to, most) in [("vendor", &mut e.vendor, 100), ("biz_no", &mut e.biz_no, 30), ("sector", &mut e.sector, 100), ("holder", &mut e.holder, 100), ("memo", &mut e.memo, 1000)] {
        *to = words(v, k, most, k)?;
    }
    for (k, to, from) in [("vendor_type", &mut e.vendor_type, &VENDOR_TYPES[..]), ("pay_method", &mut e.pay_method, &PAYS[..]), ("contract_kind", &mut e.contract_kind, &CONTRACTS[..])] {
        *to = soft(strict, pick(&v[k], from, k))?;
    }
    for (k, to) in [("paid", &mut e.paid), ("contracted", &mut e.contracted), ("delivered", &mut e.delivered)] {
        *to = soft(strict, day(&v[k], k))?;
    }
    e.withholding = soft(strict, won(&v["withholding"], "withholding"))?;
    e.asset = v["asset"].as_bool().unwrap_or(false);

    let x = &v["evidence"];
    let p = &mut e.evidence;
    p.id = x["id"].as_i64().unwrap_or(0);
    p.kind = soft(strict, pick(&x["kind"], &KINDS, "evidence.kind"))?;
    p.number = words(x, "number", 60, "evidence.number")?;
    p.date = soft(strict, day(&x["date"], "evidence.date"))?;
    p.issued = soft(strict, day(&x["issued"], "evidence.issued"))?;
    p.amount = if x["amount"].is_null() { None } else { Some(soft(strict, won(&x["amount"], "evidence.amount"))?) };
    if p.kind == "other" {
        for s in strings(&x["subs"]) {
            if SUBS.contains(&s.as_str()) && !p.subs.contains(&s) {
                p.subs.push(s);
            } else if strict && !SUBS.contains(&s.as_str()) {
                return Err(bad("choice", "evidence.subs"));
            }
        }
        if p.subs.iter().any(|s| s == "etc") {
            p.sub_text = words(x, "sub_text", 100, "evidence.sub_text")?;
            if strict && !p.sub_text.is_empty() && p.sub_text.chars().count() < 5 {
                return Err(bad("sub_text", "evidence.sub_text"));
            }
        }
    }

    let blank = vec![json!({})];
    let rows = v["lines"].as_array().filter(|r| !r.is_empty()).unwrap_or(&blank);
    if rows.len() > LINES && strict {
        return Err(bad("lines", "lines"));
    }
    for (n, r) in rows.iter().take(LINES).enumerate() {
        let at = |k: &str| format!("lines.{n}.{k}");
        let old = r["id"].as_i64().and_then(|id| cur?.lines.iter().find(|l| l.id == id)).filter(|l| e.lines.iter().all(|x| x.id != l.id));
        let line_id = r["line_id"].as_i64();
        if strict && line_id.is_some_and(|id| b.line(id).is_none()) {
            return Err(bad("choice", &at("line_id")));
        }
        let mut l = Part {
            id: old.map_or(0, |l| l.id),
            line_id: line_id.filter(|id| b.line(*id).is_some()),
            goods: words(r, "goods", 200, &at("goods"))?,
            supply: soft(strict, won(&r["supply"], &at("supply")))?,
            vat: soft(strict, won(&r["vat"], &at("vat")))?,
            auto: r["auto"].as_bool().unwrap_or(b.project.mode == "auto" || r["funds"].is_null()),
            ..Default::default()
        };
        let given = || soft(strict, read_funds(&r["funds"], &at("funds")));
        match old {
            // A refund was divided over the funds as they were, so what it was taken from stays.
            Some(o) if o.refunded() => {
                if (o.supply, o.vat) != (l.supply, l.vat) {
                    return Err(user(format!("error.has_refund@{}", at("supply"))));
                }
                if !l.auto && !r["funds"].is_null() && given()? != o.funds {
                    return Err(user(format!("error.has_refund@{}", at("funds"))));
                }
                (l.funds, l.back, l.back_supply, l.back_vat) = (o.funds, o.back, o.back_supply, o.back_vat);
            }
            Some(o) if e.state == "submitted" && (l.auto || r["funds"].is_null()) => l.funds = o.funds,
            _ if l.auto => l.funds = divide(b, l.line_id, &e.evidence.date, l.supply, l.vat),
            _ => l.funds = given()?,
        }
        if strict && sum(&l.funds) > l.supply + l.vat {
            return Err(bad("exec_over", &at("funds")));
        }
        e.lines.push(l);
    }
    if strict {
        if e.withholding > e.gross() {
            return Err(bad("withholding", "withholding"));
        }
        if e.state != "draft"
            && let Some(at) = e.lacks().first()
        {
            return Err(bad(if at == "evidence.subs" { "subs" } else { "required" }, at));
        }
    }
    Ok(e)
}

/// Something read out of a text, in the shape an expense has before it is saved.
pub fn draft(b: &Budget, v: &Value) -> Out<Value> {
    Ok(read(b, v, None, false)?.json(&b.project, None))
}

/// What went into the portal cannot change here: amounts, days and the vendor. Moving money between the subsidy and the own share neither.
fn locked(old: &Expense, new: &Expense) -> Option<Fault> {
    let no = |at: &str| Some(user(format!("error.locked@{at}")));
    let (o, n) = (&old.evidence, &new.evidence);
    let same = [
        ("vendor", old.vendor == new.vendor),
        ("vendor_type", old.vendor_type == new.vendor_type),
        ("biz_no", old.biz_no == new.biz_no),
        ("paid", old.paid == new.paid),
        ("contracted", old.contracted == new.contracted),
        ("delivered", old.delivered == new.delivered),
        ("withholding", old.withholding == new.withholding),
        ("evidence.date", o.date == n.date),
        ("evidence.issued", o.issued == n.issued),
        ("evidence.amount", o.amount == n.amount),
        ("lines", old.lines.len() == new.lines.len()),
    ];
    if let Some((at, _)) = same.iter().find(|(_, same)| !same) {
        return no(at);
    }
    for (i, l) in new.lines.iter().enumerate() {
        let Some(was) = old.lines.iter().find(|x| x.id == l.id) else { return no("lines") };
        for (k, same) in [("supply", was.supply == l.supply), ("vat", was.vat == l.vat), ("funds", sum(&was.funds) == sum(&l.funds))] {
            if !same {
                return no(&format!("lines.{i}.{k}"));
            }
        }
    }
    let own = |e: &Expense| e.lines.iter().map(|l| calc::grouped(&l.funds)[2]).sum::<i64>();
    if own(old) != own(new) {
        return Some(user("error.fund_locked@lines.0.funds"));
    }
    None
}

// ---------- history ----------
fn funds_said(f: &Funds, say: Say) -> String {
    FUNDS.iter().zip(f).filter(|(_, n)| **n != 0).map(|(k, n)| format!("{} {}", say.t(&format!("fund_short.{k}")), comma(*n))).collect::<Vec<_>>().join(", ")
}

fn item_name(b: &Budget, id: Option<i64>) -> String {
    id.and_then(|id| b.line(id)).map(|l| l.item.clone()).unwrap_or_default()
}

fn evidence_changes(old: &Evidence, new: &Evidence, say: Say) -> Vec<(&'static str, String, String)> {
    let kind = |k: &str| if k.is_empty() { String::new() } else { say.t(&format!("evidence.{k}")) };
    let subs = |s: &[String]| s.iter().map(|s| say.t(&format!("sub.{s}"))).collect::<Vec<_>>().join(", ");
    let money = |n: Option<i64>| n.map(comma).unwrap_or_default();
    let mut out = vec![
        ("kind", kind(&old.kind), kind(&new.kind)),
        ("number", old.number.clone(), new.number.clone()),
        ("date", old.date.clone(), new.date.clone()),
        ("issued", old.issued.clone(), new.issued.clone()),
        ("amount", money(old.amount), money(new.amount)),
        ("subs", subs(&old.subs), subs(&new.subs)),
        ("sub_text", old.sub_text.clone(), new.sub_text.clone()),
    ];
    out.retain(|(_, a, b)| a != b);
    out
}

fn differences(b: &Budget, old: &Expense, new: &Expense, say: Say) -> Vec<(&'static str, String, String)> {
    let name = |group: &str, v: &str| if v.is_empty() { String::new() } else { say.t(&format!("{group}.{v}")) };
    let yes = |on: bool| say.t(if on { "ui.yes" } else { "ui.no" });
    let mut out = vec![
        ("purpose", old.purpose.clone(), new.purpose.clone()),
        ("vendor", old.vendor.clone(), new.vendor.clone()),
        ("vendor_type", name("vendor_type", &old.vendor_type), name("vendor_type", &new.vendor_type)),
        ("biz_no", old.biz_no.clone(), new.biz_no.clone()),
        ("sector", old.sector.clone(), new.sector.clone()),
        ("pay_method", name("pay", &old.pay_method), name("pay", &new.pay_method)),
        ("holder", old.holder.clone(), new.holder.clone()),
        ("paid", old.paid.clone(), new.paid.clone()),
        ("contracted", old.contracted.clone(), new.contracted.clone()),
        ("delivered", old.delivered.clone(), new.delivered.clone()),
        ("contract_kind", name("contract_kind", &old.contract_kind), name("contract_kind", &new.contract_kind)),
        ("withholding", comma(old.withholding), comma(new.withholding)),
        ("asset", yes(old.asset), yes(new.asset)),
        ("memo", old.memo.clone(), new.memo.clone()),
    ];
    out.extend(evidence_changes(&old.evidence, &new.evidence, say));
    let whole = |l: &Part| format!("{} {}", item_name(b, l.line_id), comma(l.supply + l.vat)).trim().to_string();
    for l in &new.lines {
        match old.lines.iter().find(|x| x.id == l.id) {
            Some(was) if l.id > 0 => out.extend([
                ("line", item_name(b, was.line_id), item_name(b, l.line_id)),
                ("goods", was.goods.clone(), l.goods.clone()),
                ("supply", comma(was.supply), comma(l.supply)),
                ("vat", comma(was.vat), comma(l.vat)),
                ("funds", funds_said(&was.funds, say), funds_said(&l.funds, say)),
            ]),
            _ => out.push(("lines", String::new(), whole(l))),
        }
    }
    out.extend(old.lines.iter().filter(|l| new.lines.iter().all(|x| x.id != l.id)).map(|l| ("lines", whole(l), String::new())));
    out.retain(|(_, a, b)| a != b);
    out
}

// ---------- saving ----------
/// What saving came to: the expense, or `{conflict}` or `{gone}` for the screen to settle.
pub enum Saved {
    Done { id: i64, rev: i64 },
    Not(Value),
}

fn evidence(c: &Connection, project: i64, id: i64) -> Out<Option<Evidence>> {
    Ok(db::one(c, "SELECT id, kind, number, date, issued, amount, subs, sub_text FROM evidences WHERE id = ?1 AND project_id = ?2", [id, project], |r| {
        Ok(Evidence { id: r.get(0)?, kind: r.get(1)?, number: r.get(2)?, date: r.get(3)?, issued: r.get(4)?, amount: r.get(5)?, subs: strings(&parse(&r.get::<_, String>(6)?)), sub_text: r.get(7)? })
    })?)
}

fn others(c: &Connection, evidence: i64, me: i64) -> Out<Vec<(i64, String)>> {
    Ok(db::all(c, "SELECT id, state FROM expenses WHERE evidence_id = ?1 AND id <> ?2", [evidence, me], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

fn drop_unused_evidence(c: &Connection, id: i64) -> Out<()> {
    c.prepare_cached("DELETE FROM evidences WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM expenses WHERE evidence_id = ?1)")?.execute([id])?;
    Ok(())
}

/// Writes the evidence and gives its id. Every expense on the same evidence changes with it, so none of them may be locked.
fn put_evidence(c: &Connection, project: i64, old: Option<&Evidence>, new: &Evidence, me: i64, who: &str, say: Say) -> Out<i64> {
    let subs = json!(new.subs).to_string();
    let Some(old) = old else {
        c.prepare_cached("INSERT INTO evidences (project_id, kind, number, date, issued, amount, subs, sub_text) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?
            .execute(params![project, new.kind, new.number, new.date, new.issued, new.amount, subs, new.sub_text])?;
        return Ok(c.last_insert_rowid());
    };
    let changes = evidence_changes(old, new, say);
    if changes.is_empty() {
        return Ok(old.id);
    }
    for (id, state) in others(c, old.id, me)? {
        if state == "submitted"
            && let Some((k, ..)) = changes.iter().find(|(k, ..)| ["date", "issued", "amount"].contains(k))
        {
            return Err(user(format!("error.locked@evidence.{k}")));
        }
        for (field, before, after) in &changes {
            log(c, id, who, "changed", field, before, after)?;
        }
        touch(c, id)?;
    }
    c.execute(
        "UPDATE evidences SET kind = ?2, number = ?3, date = ?4, issued = ?5, amount = ?6, subs = ?7, sub_text = ?8 WHERE id = ?1",
        params![old.id, new.kind, new.number, new.date, new.issued, new.amount, subs, new.sub_text],
    )?;
    Ok(old.id)
}

/// Adds an expense or changes one, with everything that is checked on every way in. `who`: `me`, `ai` or `import`.
pub fn save(c: &Connection, b: &Budget, v: &Value, note: &str, who: &str, batch: &str, say: Say) -> Out<Saved> {
    let project = b.project.id;
    let cur = match v["id"].as_i64() {
        Some(id) => match get(c, id)? {
            Some(e) if project_of(c, id)? == Some(project) => Some(e),
            _ => return Ok(Saved::Not(json!({ "gone": true }))),
        },
        None => None,
    };
    if let Some(cur) = &cur
        && v["rev"].as_i64().is_some_and(|rev| rev != cur.rev)
    {
        return Ok(Saved::Not(json!({ "conflict": { "now": cur.json(&b.project, None) } })));
    }
    if cur.is_none() && db::count(c, "SELECT count(*) FROM expenses WHERE project_id = ?1", [project])? >= MOST {
        return Err(user("error.too_many_expenses"));
    }
    // An evidence that other expenses are on: the id says which one, and no id asks for a new one.
    let given = v["evidence"]["id"].as_i64();
    let old_evidence = match (given, &cur) {
        (Some(id), Some(cur)) if id == cur.evidence.id => Some(cur.evidence.clone()),
        (Some(id), _) => Some(evidence(c, project, id)?.ok_or_else(|| bad("choice", "evidence.id"))?),
        (None, Some(cur)) if v["evidence"].get("id").is_none() || others(c, cur.evidence.id, cur.id)?.is_empty() => Some(cur.evidence.clone()),
        _ => None,
    };
    let mut merged = cur.as_ref().map_or_else(|| json!({ "evidence": {} }), |e| e.json(&b.project, None));
    if let Some(x) = old_evidence.as_ref().filter(|x| cur.as_ref().is_none_or(|e| e.evidence.id != x.id)) {
        merged["evidence"] = json!({ "id": x.id, "kind": x.kind, "number": x.number, "date": x.date, "issued": x.issued, "amount": x.amount, "subs": x.subs, "sub_text": x.sub_text });
    }
    over(&mut merged, v);
    let mut new = read(b, &merged, cur.as_ref(), true)?;
    new.evidence.id = old_evidence.as_ref().map_or(0, |x| x.id);
    if let Some(cur) = &cur {
        if cur.lines.iter().any(|l| l.refunded() && new.lines.iter().all(|x| x.id != l.id)) {
            return Err(user("error.has_refund@lines"));
        }
        if cur.state == "submitted"
            && let Some(no) = locked(cur, &new)
        {
            return Err(no);
        }
    }
    if v["files"].is_array() {
        new.files = files::chosen(c, project, &v["files"], &new.files)?;
    }
    if let Some(cur) = &cur
        && *cur == new
        && note.is_empty()
    {
        return Ok(Saved::Done { id: cur.id, rev: cur.rev });
    }

    let evidence_id = put_evidence(c, project, old_evidence.as_ref(), &new.evidence, new.id, who, say)?;
    let e = &new;
    let id = if let Some(cur) = &cur {
        c.execute(
            "UPDATE expenses SET rev = rev + 1, evidence_id = ?2, purpose = ?3, vendor = ?4, vendor_type = ?5, biz_no = ?6, sector = ?7, pay_method = ?8, holder = ?9, paid = ?10,
             contracted = ?11, delivered = ?12, contract_kind = ?13, withholding = ?14, asset = ?15, memo = ?16 WHERE id = ?1",
            params![cur.id, evidence_id, e.purpose, e.vendor, e.vendor_type, e.biz_no, e.sector, e.pay_method, e.holder, e.paid, e.contracted, e.delivered, e.contract_kind, e.withholding, e.asset, e.memo],
        )?;
        for (field, before, after) in differences(b, cur, e, say) {
            log(c, cur.id, who, "changed", field, &before, &after)?;
        }
        if cur.evidence.id != evidence_id {
            drop_unused_evidence(c, cur.evidence.id)?;
        }
        for l in cur.lines.iter().filter(|l| e.lines.iter().all(|x| x.id != l.id)) {
            c.execute("DELETE FROM expense_lines WHERE id = ?1", [l.id])?;
        }
        cur.id
    } else {
        c.prepare_cached(
            "INSERT INTO expenses (project_id, evidence_id, purpose, vendor, vendor_type, biz_no, sector, pay_method, holder, paid, contracted, delivered, contract_kind, withholding, asset, memo, batch, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
        )?
        .execute(params![
            project, evidence_id, e.purpose, e.vendor, e.vendor_type, e.biz_no, e.sector, e.pay_method, e.holder, e.paid, e.contracted, e.delivered, e.contract_kind, e.withholding, e.asset, e.memo, batch, util::now_ms()
        ])?;
        let id = c.last_insert_rowid();
        log(c, id, who, "created", "", "", "")?;
        id
    };
    for (n, l) in e.lines.iter().enumerate() {
        let funds = funds_text(&l.funds);
        if l.id > 0 {
            c.execute("UPDATE expense_lines SET position = ?2, line_id = ?3, goods = ?4, supply = ?5, vat = ?6, auto = ?7, funds = ?8 WHERE id = ?1", params![l.id, n as i64, l.line_id, l.goods, l.supply, l.vat, l.auto, funds])?;
        } else {
            c.prepare_cached("INSERT INTO expense_lines (expense_id, position, line_id, goods, supply, vat, auto, funds) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?
                .execute(params![id, n as i64, l.line_id, l.goods, l.supply, l.vat, l.auto, funds])?;
        }
    }
    files::relink(c, id, cur.as_ref().map_or(&[], |e| &e.files), &e.files, who)?;
    if !note.is_empty() {
        log(c, id, who, "changed", "", "", note)?;
    }
    Ok(Saved::Done { id, rev: cur.map_or(1, |e| e.rev + 1) })
}

/// Adds all of them or none.
pub fn add(c: &Connection, b: &Budget, rows: &[Value], who: &str, batch: &str, say: Say) -> Out<Vec<i64>> {
    let mut ids = vec![];
    for (n, v) in rows.iter().enumerate() {
        let mut v = v.clone();
        if let Some(o) = v.as_object_mut() {
            o.remove("id");
            o.remove("rev");
        }
        let saved = save(c, b, &v, "", who, batch, say).map_err(|e| match e.1.split_once('@') {
            Some((key, at)) => user(format!("{key}@expenses.{n}.{at}")),
            None => e,
        })?;
        match saved {
            Saved::Done { id, .. } => ids.push(id),
            Saved::Not(_) => return Err(user("error.changed")),
        }
    }
    Ok(ids)
}

// ---------- the project's tax status changed ----------
fn again<'a>(p: &'a Project, e: &'a Expense) -> impl Iterator<Item = &'a Part> {
    e.lines.iter().filter(|l| l.auto && !l.refunded() && sum(&l.funds) != payable(p.taxed, l.supply, l.vat))
}

/// Drafts that would be paid differently under `p`.
pub fn payable_changes(c: &Connection, p: &Project) -> Out<Vec<i64>> {
    Ok(load(c, p.id, None)?.iter().filter(|e| e.state == "draft" && again(p, e).next().is_some()).map(|e| e.id).collect())
}

pub fn divide_again(c: &Connection, p: &Project, ids: &[i64], say: Say) -> Out<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let b = Budget::load(c, p.clone())?;
    for id in ids {
        let Some(e) = get(c, *id)? else { continue };
        for l in again(p, &e) {
            let funds = divide(&b, l.line_id, &e.evidence.date, l.supply, l.vat);
            c.execute("UPDATE expense_lines SET funds = ?2 WHERE id = ?1", params![l.id, funds_text(&funds)])?;
            log(c, e.id, "me", "changed", "funds", &funds_said(&l.funds, say), &funds_said(&funds, say))?;
        }
        touch(c, e.id)?;
    }
    Ok(())
}

// ---------- states ----------
/// Moves many at once. What cannot move is left out and said why; open findings are asked about first.
pub fn set_state(c: &Connection, b: Budget, v: &Value, who: &str, say: Say) -> Out<Value> {
    let to = pick(&v["state"], &STATES, "state")?;
    if to.is_empty() {
        return Err(bad("required", "state"));
    }
    let mut date = day(&v["date"], "date")?;
    if date.is_empty() {
        date = util::today();
    }
    let reason = text(&v["reason"], 300, "reason")?;
    let book = Book::load(c, b)?;
    let (mut go, mut skipped) = (vec![], vec![]);
    for id in ids(&v["ids"]) {
        match book.get(id) {
            None => skipped.push(json!({ "id": id, "why": say.t("error.gone") })),
            Some(e) if e.state == to => {}
            Some(e) if to != "draft" && !e.lacks().is_empty() => skipped.push(json!({ "id": id, "why": say.with("panel.lacks", &[("names", lack_names(&e.lacks(), say))]) })),
            Some(e) => go.push(e),
        }
    }
    if reason.is_empty() && go.iter().any(|e| e.state == "submitted") {
        return Err(bad("reason", "reason"));
    }
    if to != "draft" && v["force"] != true {
        let need = checks::run(&book, say).iter().filter(|f| !f.acted && f.expenses.iter().any(|id| go.iter().any(|e| e.id == *id))).count();
        if need > 0 {
            return Ok(json!({ "done": [], "skipped": skipped, "ask": { "need": need } }));
        }
    }
    let name = |s: &str| say.t(&format!("state.{s}"));
    for e in &go {
        c.execute("UPDATE expenses SET rev = rev + 1, state = ?2, submitted_on = ?3 WHERE id = ?1", params![e.id, to, if to == "submitted" { date.as_str() } else { "" }])?;
        if e.state == "submitted" {
            log(c, e.id, who, "reopened", "state", &name(&e.state), &format!("{} ({reason})", name(&to)))?;
        } else {
            let after = if to == "submitted" { format!("{} ({date})", name(&to)) } else { name(&to) };
            log(c, e.id, who, "state", "state", &name(&e.state), &after)?;
        }
    }
    Ok(json!({ "done": go.iter().map(|e| e.id).collect::<Vec<_>>(), "skipped": skipped }))
}

// ---------- deleting and putting back ----------
/// What goes with an expense, by table: the column that points at it, and the columns that are kept to put it back.
const WITH: [(&str, &str, &[&str]); 5] = [
    ("expense_lines", "expense_id", &["id", "position", "line_id", "goods", "supply", "vat", "auto", "funds"]),
    ("refunds", "expense_id", &["id", "line_id", "supply", "vat", "funds", "reason", "date", "fee", "received"]),
    ("reviews", "expense_id", &["id", "rev", "round", "state", "disallowed", "content", "date", "ours", "action", "todos", "created_at"]),
    ("looks", "expense_id", &["reason", "state", "at"]),
    ("history", "expense_id", &["at", "who", "what", "field", "before", "after"]),
];
const EVIDENCE: &[&str] = &["id", "kind", "number", "date", "issued", "amount", "subs", "sub_text"];
const EXPENSE: &[&str] = &[
    "id", "rev", "state", "submitted_on", "purpose", "vendor", "vendor_type", "biz_no", "sector", "pay_method", "holder", "paid", "contracted", "delivered", "contract_kind", "withholding", "asset", "memo", "batch", "created_at",
];

fn quoted(cols: &[&str]) -> String {
    cols.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(", ")
}

fn rows(c: &Connection, table: &str, cols: &[&str], by: &str, id: i64) -> Out<Vec<Value>> {
    let sql = format!("SELECT {} FROM {table} WHERE {by} = ?1 ORDER BY rowid", quoted(cols));
    Ok(db::all(c, &sql, [id], |r| {
        let mut row = Map::new();
        for (i, k) in cols.iter().enumerate() {
            let v = match r.get_ref(i)? {
                ValueRef::Integer(n) => json!(n),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                _ => Value::Null,
            };
            row.insert(k.to_string(), v);
        }
        Ok(Value::Object(row))
    })?)
}

/// Puts a row back under its old id, or under a new one when that was given out since.
fn put_row(c: &Connection, table: &str, cols: &[&str], row: &Value, fixed: &[(&str, i64)]) -> Out<i64> {
    let taken = match row["id"].as_i64().filter(|_| cols.contains(&"id")) {
        Some(id) => db::count(c, &format!("SELECT count(*) FROM {table} WHERE id = ?1"), [id])? > 0,
        None => true,
    };
    let cols: Vec<&str> = cols.iter().copied().filter(|k| (*k != "id" || !taken) && fixed.iter().all(|(f, _)| f != k)).collect();
    let mut names: Vec<&str> = fixed.iter().map(|(k, _)| *k).collect();
    names.extend(&cols);
    let mut values: Vec<rusqlite::types::Value> = fixed.iter().map(|(_, n)| (*n).into()).collect();
    values.extend(cols.iter().map(|k| match &row[*k] {
        Value::Null => rusqlite::types::Value::Null,
        Value::Number(n) => n.as_i64().unwrap_or(0).into(),
        Value::Bool(on) => i64::from(*on).into(),
        Value::String(s) => s.clone().into(),
        other => other.to_string().into(),
    }));
    let marks = vec!["?"; names.len()].join(", ");
    c.prepare_cached(&format!("INSERT INTO {table} ({}) VALUES ({marks})", quoted(&names)))?.execute(params_from_iter(values))?;
    Ok(c.last_insert_rowid())
}

fn take_out(c: &Connection, project: i64, id: i64) -> Out<Value> {
    let evidence: i64 = db::count(c, "SELECT evidence_id FROM expenses WHERE id = ?1", [id])?;
    let mut out = json!({ "project": project, "expense": rows(c, "expenses", EXPENSE, "id", id)?.pop(), "evidence": rows(c, "evidences", EVIDENCE, "id", evidence)?.pop(),
        "files": db::all(c, "SELECT file_id FROM expense_files WHERE expense_id = ?1 ORDER BY rowid", [id], |r| r.get::<_, i64>(0))?, "notes": checks::forget(c, project, &id.to_string())? });
    for (table, by, cols) in WITH {
        out[table] = json!(rows(c, table, cols, by, id)?);
    }
    // The hour before an unused file is tidied away starts now.
    c.execute("UPDATE files SET created_at = ?2 WHERE id IN (SELECT file_id FROM expense_files WHERE expense_id = ?1)", params![id, util::now_ms()])?;
    c.execute("DELETE FROM expenses WHERE id = ?1", [id])?;
    drop_unused_evidence(c, evidence)?;
    if others(c, evidence, id)?.is_empty()
        && let (Some(notes), Value::Array(more)) = (out["notes"].as_array_mut(), checks::forget(c, project, &format!("evidence-{evidence}"))?)
    {
        notes.extend(more);
    }
    Ok(out)
}

/// Only drafts. What went into the portal is cancelled with a refund instead.
pub fn delete(c: &Connection, project: i64, which: &[i64], say: Say) -> Out<Value> {
    let (mut removed, mut skipped) = (vec![], vec![]);
    for id in which {
        let state: Option<String> = db::one(c, "SELECT state FROM expenses WHERE id = ?1 AND project_id = ?2", [*id, project], |r| r.get(0))?;
        match state.as_deref() {
            Some("draft") => removed.push(take_out(c, project, *id)?),
            Some(_) => skipped.push(json!({ "id": id, "why": say.t("error.only_draft") })),
            None => skipped.push(json!({ "id": id, "why": say.t("error.gone") })),
        }
    }
    // Whether its evidence went too shows only when all of them are gone.
    for x in &mut removed {
        x["alone"] = json!(db::count(c, "SELECT count(*) FROM evidences WHERE id = ?1", [x["evidence"]["id"].as_i64()])? == 0);
    }
    Ok(json!({ "n": removed.len(), "removed": removed, "skipped": skipped }))
}

pub fn restore(c: &Connection, removed: &Value) -> Out<Value> {
    let mut n = 0;
    // Two expenses that shared one evidence share it again.
    let mut evidences: HashMap<i64, i64> = HashMap::new();
    for x in removed.as_array().into_iter().flatten() {
        let Some(p) = x["project"].as_i64().map(|id| project::get(c, id)).transpose()?.flatten() else { return Err(user("error.gone")) };
        // Put back already.
        if db::count(c, "SELECT count(*) FROM expenses WHERE id = ?1 AND created_at = ?2 AND purpose = ?3", params![x["expense"]["id"].as_i64(), x["expense"]["created_at"].as_i64(), x["expense"]["purpose"].as_str()])? > 0 {
            continue;
        }
        let was = x["evidence"]["id"].as_i64().unwrap_or(0);
        let there = evidence(c, p.id, was)?.is_some() && x["alone"] != true;
        let evidence_id = match evidences.get(&was) {
            Some(id) => *id,
            None if there => was,
            None => put_row(c, "evidences", EVIDENCE, &x["evidence"], &[("project_id", p.id)])?,
        };
        evidences.insert(was, evidence_id);
        let id = put_row(c, "expenses", EXPENSE, &x["expense"], &[("project_id", p.id), ("evidence_id", evidence_id)])?;
        let mut parts: HashMap<i64, i64> = HashMap::new();
        for (table, by, cols) in WITH {
            for row in x[table].as_array().into_iter().flatten() {
                let mut row = row.clone();
                if table == "refunds" {
                    row["line_id"] = json!(row["line_id"].as_i64().and_then(|old| parts.get(&old)));
                } else if table == "expense_lines" {
                    let there = db::one(c, "SELECT id FROM budget_lines WHERE id = ?1 AND project_id = ?2", params![row["line_id"].as_i64(), p.id], |r| r.get::<_, i64>(0))?;
                    row["line_id"] = json!(there);
                }
                let new = put_row(c, table, cols, &row, &[(by, id)])?;
                if table == "expense_lines" {
                    parts.insert(row["id"].as_i64().unwrap_or(0), new);
                }
            }
        }
        for file in ids(&x["files"]) {
            c.execute("INSERT OR IGNORE INTO expense_files (expense_id, file_id) SELECT ?1, id FROM files WHERE id = ?2 AND project_id = ?3", [id, file, p.id])?;
        }
        if x["expense"]["id"] == id {
            checks::remember(c, p.id, &x["notes"])?;
        }
        log(c, id, "me", "restored", "", "", "")?;
        n += 1;
    }
    Ok(json!({ "n": n }))
}

/// Takes back everything added at once. What was changed since stays.
pub fn undo(c: &Connection, project: i64, batch: &str) -> Out<Value> {
    let all = db::all(
        c,
        "SELECT id, rev = 1 AND state = 'draft' AND NOT EXISTS (SELECT 1 FROM reviews WHERE expense_id = e.id) FROM expenses e WHERE project_id = ?1 AND batch = ?2 AND batch <> ''",
        params![project, batch],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?)),
    )?;
    for (id, _) in all.iter().filter(|(_, fresh)| *fresh) {
        take_out(c, project, *id)?;
    }
    let n = all.iter().filter(|(_, fresh)| *fresh).count();
    Ok(json!({ "n": n, "kept": all.len() - n }))
}

// ---------- refunds ----------
/// Divides the refunds of one line again, in the order they were made. An error names the field that is too big.
fn give_back_all(taxed: bool, l: &Part, refunds: &mut [Refund], edited: i64) -> Out<()> {
    let (mut supply, mut vat, mut funds) = (l.supply, l.vat, l.funds);
    for r in refunds {
        if r.supply > supply || r.vat > vat {
            return Err(bad("refund_over", if r.supply > supply || r.id != edited { "supply" } else { "vat" }));
        }
        (supply, vat) = (supply - r.supply, vat - r.vat);
        let back = if supply + vat == 0 { sum(&funds) } else { payable(taxed, r.supply, r.vat).min(sum(&funds)) };
        r.funds = calc::give_back(back, &funds);
        funds = minus(&funds, &r.funds);
    }
    Ok(())
}

fn refund_said(r: &Refund) -> String {
    format!("{} ({})", comma(r.supply + r.vat), r.reason)
}

fn write_refunds(c: &Connection, refunds: &[Refund]) -> Out<()> {
    for r in refunds {
        c.execute(
            "UPDATE refunds SET supply = ?2, vat = ?3, funds = ?4, reason = ?5, date = ?6, fee = ?7, received = ?8 WHERE id = ?1",
            params![r.id, r.supply, r.vat, funds_text(&r.funds), r.reason, r.date, r.fee, r.received],
        )?;
    }
    Ok(())
}

pub fn save_refund(c: &Connection, b: &Budget, v: &Value, who: &str) -> Out<Value> {
    let Some(e) = v["expense_id"].as_i64().map(|id| get(c, id)).transpose()?.flatten() else { return Ok(json!({ "gone": true })) };
    if v["expense_rev"].as_i64().is_some_and(|rev| rev != e.rev) {
        return Ok(json!({ "conflict": { "now": e.json(&b.project, None) } }));
    }
    let old = match v["id"].as_i64() {
        Some(id) => match e.refunds.iter().find(|r| r.id == id) {
            Some(r) => Some(r.clone()),
            None => return Ok(json!({ "gone": true })),
        },
        None => None,
    };
    let mut r = old.clone().unwrap_or_default();
    if old.is_none() {
        r.line_id = v["line_id"].as_i64().unwrap_or_else(|| if e.lines.len() == 1 { e.lines[0].id } else { 0 });
    }
    let l = e.lines.iter().find(|l| l.id == r.line_id).ok_or_else(|| bad("choice", "line_id"))?;
    let has = |k: &str| old.is_none() || !v[k].is_null();
    for (k, to) in [("supply", &mut r.supply), ("vat", &mut r.vat), ("fee", &mut r.fee)] {
        if has(k) {
            *to = won(&v[k], k)?;
        }
    }
    if r.supply + r.vat == 0 {
        return Err(bad("refund_zero", "supply"));
    }
    if has("reason") {
        r.reason = text(&v["reason"], 300, "reason")?;
    }
    if r.reason.is_empty() {
        return Err(bad("reason", "reason"));
    }
    for (k, to) in [("date", &mut r.date), ("received", &mut r.received)] {
        if has(k) {
            *to = day(&v[k], k)?;
        }
    }
    if r.date.is_empty() {
        return Err(bad("required", "date"));
    }
    if old.is_none() {
        c.execute("INSERT INTO refunds (expense_id, line_id, supply, vat, funds, reason, date) VALUES (?1, ?2, ?3, ?4, '{}', ?5, ?6)", params![e.id, r.line_id, r.supply, r.vat, r.reason, r.date])?;
        r.id = c.last_insert_rowid();
    }
    let mut all: Vec<Refund> = e.refunds.iter().filter(|x| x.line_id == l.id && x.id != r.id).cloned().collect();
    all.push(r.clone());
    all.sort_by_key(|x| x.id);
    give_back_all(b.project.taxed, l, &mut all, r.id)?;
    write_refunds(c, &all)?;
    let before = old.as_ref().map(refund_said).unwrap_or_default();
    log(c, e.id, who, if old.is_some() { "refund_changed" } else { "refund_added" }, "", &before, &refund_said(&r))?;
    touch(c, e.id)?;
    Ok(json!({ "id": r.id }))
}

fn after_refund(c: &Connection, b: &Budget, e: &Expense, line: i64, all: impl Iterator<Item = Refund>) -> Out<()> {
    if let Some(l) = e.lines.iter().find(|l| l.id == line) {
        let mut all: Vec<Refund> = all.filter(|r| r.line_id == line).collect();
        give_back_all(b.project.taxed, l, &mut all, 0)?;
        write_refunds(c, &all)?;
    }
    touch(c, e.id)
}

/// The expense a refund is of.
pub fn refund_owner(c: &Connection, id: i64) -> Out<Expense> {
    let e: Option<i64> = db::one(c, "SELECT expense_id FROM refunds WHERE id = ?1", [id], |r| r.get(0))?;
    get(c, e.ok_or_else(|| user("error.gone"))?)?.ok_or_else(|| user("error.gone"))
}

pub fn delete_refund(c: &Connection, b: &Budget, id: i64, who: &str) -> Out<Value> {
    let e = refund_owner(c, id)?;
    let r = e.refunds.iter().find(|r| r.id == id).cloned().unwrap_or_default();
    let (_, _, cols) = WITH[1];
    let mut row = rows(c, "refunds", cols, "id", id)?.pop().unwrap_or_default();
    row["expense_id"] = json!(e.id);
    c.execute("DELETE FROM refunds WHERE id = ?1", [id])?;
    after_refund(c, b, &e, r.line_id, e.refunds.iter().filter(|x| x.id != id).cloned())?;
    log(c, e.id, who, "refund_deleted", "", &refund_said(&r), "")?;
    Ok(json!({ "removed": row, "notes": checks::forget(c, b.project.id, &format!("refund-{id}"))? }))
}

pub fn restore_refund(c: &Connection, b: &Budget, removed: &Value) -> Out<Value> {
    let Some(e) = removed["expense_id"].as_i64().map(|id| get(c, id)).transpose()?.flatten() else { return Err(user("error.gone")) };
    let line = removed["line_id"].as_i64().unwrap_or(0);
    if e.lines.iter().all(|l| l.id != line) {
        return Err(user("error.changed"));
    }
    let (_, by, cols) = WITH[1];
    put_row(c, "refunds", cols, removed, &[(by, e.id)])?;
    let now = get(c, e.id)?.ok_or_else(|| user("error.gone"))?;
    after_refund(c, b, &now, line, now.refunds.iter().cloned()).map_err(|_| user("error.changed"))?;
    log(c, e.id, "me", "restored", "", "", "")?;
    Ok(json!({}))
}

pub fn refunds(e: &Expense) -> Value {
    let items: Vec<Value> = e
        .refunds
        .iter()
        .map(|r| json!({ "id": r.id, "line_id": r.line_id, "supply": r.supply, "vat": r.vat, "restored": sum(&r.funds), "reason": r.reason, "date": r.date, "fee": r.fee, "received": r.received }))
        .collect();
    json!({ "items": items })
}

// ---------- the list ----------
pub fn list(book: &Book, v: &Value, per: usize, say: Say) -> Out<Value> {
    let b = &book.budget;
    let found = checks::run(book, say);
    let mut need: HashMap<i64, usize> = HashMap::new();
    for id in found.iter().filter(|f| !f.acted).flat_map(|f| &f.expenses) {
        *need.entry(*id).or_default() += 1;
    }
    let words = v["q"].as_str().unwrap_or_default().trim().to_lowercase();
    let digits: String = words.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    let (from, to) = (v["from"].as_str().unwrap_or_default(), v["to"].as_str().unwrap_or_default());
    let (states, kinds) = (strings(&v["states"]), strings(&v["kinds"]));
    // `null` or 0 asks for lines that have no item yet.
    let lines: Vec<Option<i64>> = v["line_ids"].as_array().into_iter().flatten().map(|x| x.as_i64().filter(|n| *n > 0)).collect();
    let only = ids(&v["ids"]);
    let fund = FUNDS.iter().position(|k| v["fund"] == *k);
    let rule = v["finding"].as_str().unwrap_or_default();
    let with_rule: HashSet<i64> = if rule.is_empty() || rule == "need" { HashSet::new() } else { found.iter().filter(|f| !f.acted && f.rule == rule).flat_map(|f| f.expenses.clone()).collect() };
    let left = v["left"].as_str().unwrap_or_default();
    // With an item or a fund chosen the amount is what that item or fund paid, so the list adds up to the number it was opened from.
    let paid = |e: &Expense| -> i64 {
        let on = e.lines.iter().filter(|l| lines.is_empty() || lines.contains(&l.line_id));
        on.map(|l| fund.map_or_else(|| l.exec(), |i| l.left()[i])).sum()
    };
    let has = |s: &str| s.to_lowercase().contains(&words);
    let mut shown: Vec<&Expense> = book
        .expenses
        .iter()
        .filter(|e| {
            (words.is_empty() || has(&e.vendor) || has(&e.purpose) || has(&e.memo) || e.lines.iter().any(|l| has(&l.goods)) || (!digits.is_empty() && (checks::plain(&e.evidence.number).contains(&digits) || checks::plain(&e.biz_no).contains(&digits))))
                && (from.is_empty() || (!e.evidence.date.is_empty() && e.evidence.date.as_str() >= from))
                && (to.is_empty() || (!e.evidence.date.is_empty() && e.evidence.date.as_str() <= to))
                && (states.is_empty() || states.contains(&e.state) || (e.cancelled() && states.iter().any(|s| s == "cancelled")))
                && (kinds.is_empty() || kinds.iter().any(|k| *k == e.evidence.kind || (k == "none" && e.evidence.kind.is_empty())))
                && (lines.is_empty() || e.lines.iter().any(|l| lines.contains(&l.line_id)))
                && fund.is_none_or(|i| e.lines.iter().any(|l| l.funds[i] > 0))
                && (only.is_empty() || only.contains(&e.id))
                && (rule.is_empty() || if rule == "need" { need.contains_key(&e.id) } else { with_rule.contains(&e.id) })
                && (left.is_empty() || checks::is_left(e, left, need.contains_key(&e.id)))
        })
        .collect();
    let desc = v["desc"].as_bool().unwrap_or(true);
    match v["sort"].as_str().unwrap_or_default() {
        "exec" => shown.sort_by_key(|e| (paid(e), e.id)),
        "vendor" => shown.sort_by(|a, b| (&a.vendor, a.order()).cmp(&(&b.vendor, b.order()))),
        _ => shown.sort_by(|a, b| a.order().cmp(&b.order())),
    }
    if desc {
        shown.reverse();
    }
    let pages = shown.len().div_ceil(per).max(1);
    let page = (v["page"].as_u64().unwrap_or(1) as usize).clamp(1, pages);
    let rows: Vec<Value> = shown
        .iter()
        .skip((page - 1) * per)
        .take(per)
        .map(|e| {
            json!({ "id": e.id, "state": e.state, "date": e.evidence.date, "vendor": e.vendor, "purpose": e.purpose, "items": e.items(b), "kind": e.evidence.kind, "subs": e.evidence.subs,
                "files": e.files.len(), "exec": paid(e), "cancelled": e.cancelled(), "findings": need.get(&e.id).copied().unwrap_or(0), "lacks": e.lacks().len(), "review": e.review, "look": e.look })
        })
        .collect();
    Ok(json!({ "rows": rows, "count": shown.len(), "exec": shown.iter().map(|e| paid(e)).sum::<i64>(), "page": page, "pages": pages }))
}

/// What an expense comes to while it is being written. Nothing is saved.
pub fn preview(mut book: Book, v: &Value, say: Say) -> Out<Value> {
    let cur = v["id"].as_i64().and_then(|id| book.get(id)).cloned();
    let mut e = read(&book.budget, v, cur.as_ref(), false)?;
    if v["files"].is_array() {
        e.files = v["files"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                let id = f["id"].as_i64().unwrap_or(0);
                let known = book.expenses.iter().flat_map(|x| &x.files).find(|x| x.id == id).cloned().unwrap_or_default();
                File { id, label: f["label"].as_str().map_or(known.label.clone(), String::from), shared: f["shared"].as_bool().unwrap_or(known.shared), ..known }
            })
            .collect();
    }
    if e.evidence.id == 0 && let Some(cur) = &cur {
        let shared = book.expenses.iter().any(|x| x.id != cur.id && x.evidence.id == cur.evidence.id);
        e.evidence.id = if shared && v["evidence"].get("id").is_some() { 0 } else { cur.evidence.id };
    }
    // Others on the same evidence see it as it is being written.
    let mut used = if e.cancelled() { 0 } else { e.gross() };
    if e.evidence.id > 0 {
        for x in book.expenses.iter_mut().filter(|x| x.evidence.id == e.evidence.id && x.id != e.id) {
            x.evidence = e.evidence.clone();
            used += if x.cancelled() { 0 } else { x.gross() };
        }
    }
    let id = e.id;
    match book.expenses.iter_mut().find(|x| x.id == id) {
        Some(x) => *x = e.clone(),
        None => book.expenses.insert(0, e.clone()),
    }
    let b = &book.budget;
    let lines: Vec<Value> = e
        .lines
        .iter()
        .map(|l| {
            let left = l.line_id.map(|id| {
                let spent: i64 = book.expenses.iter().flat_map(|x| &x.lines).filter(|x| x.line_id == Some(id)).map(Part::exec).sum();
                sum(&b.now(id)) - spent
            });
            json!({ "exec": sum(&l.funds), "funds": b.project.funds_json(&l.funds), "outside": l.supply + l.vat - sum(&l.funds), "left": left })
        })
        .collect();
    let findings: Vec<Value> = checks::run(&book, say).iter().filter(|f| f.expenses.contains(&id)).map(|f| f.json(&book)).collect();
    Ok(json!({ "lines": lines, "evidence": { "used": used, "left": e.evidence.amount.map(|n| n - used) }, "exec": e.exec(), "gross": e.gross(), "receive": e.gross() - e.withholding,
        "missing": checks::missing_docs(&book, &e), "findings": findings, "active": book.working(), "unconfirmed": book.unconfirmed() }))
}

/// Vendors used before, the latest first, with the item last chosen for them.
pub fn vendors(all: &[Expense], q: &str) -> Value {
    let key = reading::vendor_key(q);
    let mut items: Vec<(String, Value)> = vec![];
    for e in all.iter().rev().filter(|e| !e.vendor.is_empty()) {
        let name = reading::vendor_key(&e.vendor);
        if (key.is_empty() || name.contains(&key)) && items.iter().all(|(k, _)| *k != name) {
            items.push((name, json!({ "vendor": e.vendor, "vendor_type": e.vendor_type, "biz_no": e.biz_no, "sector": e.sector, "holder": e.holder, "line_id": e.lines.first().and_then(|l| l.line_id) })));
        }
        if items.len() == 6 {
            break;
        }
    }
    json!({ "items": items.into_iter().map(|(_, v)| v).collect::<Vec<_>>() })
}

/// Evidence with money left in it, the latest first.
pub fn evidences(all: &[Expense], q: &str, most: usize) -> Value {
    let q = q.trim().to_lowercase();
    let mut used: HashMap<i64, i64> = HashMap::new();
    for e in all {
        *used.entry(e.evidence.id).or_default() += if e.cancelled() { 0 } else { e.gross() };
    }
    let mut items = vec![];
    let mut given = vec![];
    for e in all.iter().rev() {
        let v = &e.evidence;
        let Some(left) = v.amount.map(|n| n - used[&v.id]).filter(|n| *n > 0) else { continue };
        let hit = q.is_empty() || [&e.vendor, &e.purpose, &v.number].iter().any(|s| s.to_lowercase().contains(&q));
        if hit && !given.contains(&v.id) {
            given.push(v.id);
            items.push(json!({ "id": v.id, "kind": v.kind, "number": v.number, "date": v.date, "issued": v.issued, "subs": v.subs, "sub_text": v.sub_text, "vendor": e.vendor, "amount": v.amount, "used": used[&v.id], "left": left }));
        }
        if items.len() == most {
            break;
        }
    }
    json!({ "items": items })
}
