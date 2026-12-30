//! Expenses: adding, changing, splitting, pairing, and the way to the trash and back.
use crate::app::{Act, Log};
use crate::limits;
use crate::model::{self, Data, Expense, METHODS, own_money};
use crate::rpc::{Fault, Out, Rpc, user};
use crate::state::View;
use crate::{dates, db, money, receipts, reports, setup};
use serde_json::{Value, json};

pub const SHOP_MAX: usize = 100;
pub const MEMO_MAX: usize = 200;
const PEOPLE_MAX: usize = 100;
const ROWS_MAX: usize = 20;
pub const RECEIPTS_MAX: usize = 5;

pub fn clip(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

pub fn long(text: &str, max: usize) -> bool {
    text.chars().count() > max
}

pub fn conflict(gone: &str, now: Value, fields: Vec<String>) -> Value {
    json!({ "conflict": { "gone": gone, "now": now, "fields": fields } })
}

/// The values of one expense while it is filled in. Every mistake is noted with the place its field has in the window;
/// the first is the one a person hears about.
struct Draft<'a> {
    d: &'a Data,
    old: Option<&'a Expense>,
    e: Expense,
    notes: Vec<&'static str>,
    wrong: Vec<(u8, &'static str)>,
}

fn text(args: &Value, k: &str) -> Option<String> {
    args.get(k).map(|v| v.as_str().unwrap_or_default().trim().to_string())
}

impl<'a> Draft<'a> {
    fn new(d: &'a Data, old: Option<&'a Expense>) -> Self {
        let e = old.cloned().unwrap_or_else(|| blank(d));
        Draft { d, old, e, notes: vec![], wrong: vec![] }
    }

    fn fill(&mut self, args: &Value) {
        let has = |k: &str| args.get(k).is_some();
        let new = self.old.is_none();
        self.amount(args);
        for (key, need, at) in [("shop", "error.need_shop", 2), ("biz_no", "", 0), ("kind", "", 0), ("address", "", 0)] {
            let Some(v) = text(args, key) else { continue };
            if key == "shop" && long(&v, SHOP_MAX) {
                self.wrong.push((2, "error.too_long"));
            }
            let v = clip(&v, if key == "address" { 200 } else { SHOP_MAX });
            match key {
                "shop" => self.e.shop = v,
                "biz_no" => self.e.biz_no = v,
                "kind" => self.e.kind = v,
                _ => self.e.address = v,
            }
            if !need.is_empty() && self.e.shop.is_empty() {
                self.wrong.push((at, need));
            }
        }
        if let Some(v) = text(args, "date") {
            self.e.date = v;
        }
        if let Some(v) = text(args, "time") {
            if !v.is_empty() && dates::minutes(&v).is_none() {
                self.wrong.push((3, "error.bad_time"));
            }
            self.e.time = v;
        }
        if new && self.e.shop.is_empty() {
            self.wrong.push((2, "error.need_shop"));
        }
        if self.e.date.is_empty() {
            self.wrong.push((3, "error.need_date"));
        } else if dates::parse(&self.e.date).is_none() {
            self.wrong.push((3, "error.bad_date"));
        }
        self.method(args);
        self.people(args);
        if let Some(v) = args.get("category") {
            self.category(v.as_i64(), args);
        }
        if let Some(v) = text(args, "memo") {
            if long(&v, MEMO_MAX) {
                self.wrong.push((8, "error.long_memo"));
            }
            if v != self.e.memo {
                self.e.memo_by = String::new();
            }
            self.e.memo = v;
        }
        self.rule(new);
        self.vat(args);
        let c = self.e.category.and_then(|id| self.d.category(id));
        if c.is_some_and(|c| c.need_memo) && self.e.memo.is_empty() {
            self.wrong.push((7, "error.need_memo"));
        }
        self.refund(args, has("refund"));
        self.locked();
    }

    fn amount(&mut self, args: &Value) {
        let e = &mut self.e;
        let before = (e.amount, e.currency.clone());
        if let Some(v) = args.get("amount") {
            match v.as_i64() {
                Some(n) if (1..=money::MOST).contains(&n) => e.amount = n,
                Some(n) => {
                    e.amount = n.clamp(0, money::MOST);
                    self.wrong.push((1, "error.bad_amount"));
                }
                None => {
                    e.amount = 0;
                    self.wrong.push((0, if v.is_number() { "error.bad_amount" } else { "error.need_amount" }));
                }
            }
        } else if e.amount == 0 {
            self.wrong.push((0, "error.need_amount"));
        }
        if let Some(v) = text(args, "currency") {
            let v = v.to_uppercase();
            if money::digits(&v).is_some() {
                e.currency = v;
            } else {
                self.wrong.push((1, "error.bad_currency"));
            }
        }
        if before.1 != e.currency {
            e.rate = None;
        }
        if let Some(v) = args.get("rate") {
            e.rate = v.as_str().map(String::from).or_else(|| v.is_number().then(|| v.to_string())).and_then(|t| money::rate_text(&t));
        }
        if e.currency == self.d.base {
            e.rate = None;
            e.base = e.amount;
            return;
        }
        let Some(rate) = &e.rate else {
            e.base = 0;
            return self.wrong.push((5, "error.need_rate"));
        };
        match money::exchange(e.amount, &e.currency, rate, &self.d.base) {
            Some(n) if n > 0 => e.base = n,
            Some(_) => self.wrong.push((5, "error.zero_base")),
            None => self.wrong.push((5, "error.bad_amount")),
        }
    }

    fn method(&mut self, args: &Value) {
        if let Some(v) = text(args, "last4") {
            self.e.last4 = last4(&v);
        }
        if let Some(v) = text(args, "method") {
            if v.is_empty() {
                self.wrong.push((4, "error.need_method"));
            } else if !METHODS.contains(&v.as_str()) {
                self.wrong.push((4, "error.bad_method"));
            } else {
                self.e.method = v;
            }
        } else if self.e.method.is_empty() {
            self.wrong.push((4, "error.need_method"));
        }
    }

    fn people(&mut self, args: &Value) {
        let (d, e) = (self.d, &mut self.e);
        let was: Vec<i64> = e.attendees.iter().map(|a| a.0).collect();
        let amount_changed = self.old.is_some_and(|o| o.amount != e.amount);
        if let Some(v) = args.get("person") {
            let person = v.as_i64().unwrap_or_else(|| d.me());
            if d.person(person).is_none() {
                return self.wrong.push((9, "error.gone"));
            }
            if person != e.person {
                let old = std::mem::replace(&mut e.person, person);
                e.attendees.retain(|a| a.0 != person);
                e.attendees.iter_mut().filter(|a| a.0 == old).for_each(|a| a.0 = person);
            }
        }
        if args.get("attendees").is_some() {
            let given = model::ids(args, "attendees");
            if given.iter().any(|id| d.person(*id).is_none()) || given.len() > PEOPLE_MAX {
                return self.wrong.push((9, "error.gone"));
            }
            let kept: Vec<(i64, i64)> = given.iter().map(|id| (*id, e.attendees.iter().find(|a| a.0 == *id).map_or(0, |a| a.1))).collect();
            e.attendees = kept;
        }
        if !e.attendees.iter().any(|a| a.0 == e.person) {
            e.attendees.insert(0, (e.person, 0));
        }
        let was_manual = e.share_mode == "manual";
        if let Some(v) = text(args, "share_mode") {
            e.share_mode = if v == "manual" { v } else { "equal".into() };
        }
        if let Some(shares) = args["shares"].as_array().filter(|_| e.share_mode == "manual") {
            let shares: Vec<i64> = shares.iter().map(|s| s.as_i64().unwrap_or(-1)).collect();
            if shares.len() != e.attendees.len() || shares.iter().any(|s| *s < 0) || shares.iter().map(|s| *s as i128).sum::<i128>() != e.amount as i128 {
                self.wrong.push((9, "error.share_sum"));
            }
            for (a, share) in e.attendees.iter_mut().zip(shares) {
                a.1 = share.max(0);
            }
            return;
        }
        let same_people = was == e.attendees.iter().map(|a| a.0).collect::<Vec<_>>();
        if e.share_mode == "manual" && was_manual && same_people && !amount_changed {
            return;
        }
        if was_manual && (amount_changed || !same_people) {
            self.notes.push("saved_note.share_reset");
        }
        e.share_equally();
    }

    fn category(&mut self, id: Option<i64>, args: &Value) {
        let (d, e) = (self.d, &mut self.e);
        let Some(id) = id else {
            e.category = None;
            e.category_by = String::new();
            return;
        };
        let Some(c) = d.category(id) else { return self.wrong.push((6, "error.gone")) };
        if e.category == Some(id) {
            return;
        }
        if !d.is_on(c) {
            self.wrong.push((6, "error.category_off"));
        }
        if self.old.is_some_and(|o| d.state(o) == "review") {
            if c.limit_kind != "none" {
                self.wrong.push((6, "error.limited_category"));
            }
            e.held = d.hold(Some(id));
        }
        e.category = Some(id);
        e.category_by = match args["category_by"].as_str() {
            Some(by @ ("model" | "rule")) => by.into(),
            _ => String::new(),
        };
    }

    /// The rule for this shop fills what a new expense leaves empty.
    fn rule(&mut self, new: bool) {
        let (d, e) = (self.d, &mut self.e);
        let Some(rule) = d.rule_for(&e.shop).filter(|_| new) else { return };
        if e.memo.is_empty() && !rule.memo.is_empty() {
            e.memo = rule.memo.clone();
            e.memo_by = "rule".into();
        }
        let c = rule.category.and_then(|id| d.category(id)).filter(|c| d.is_on(c) && !(c.need_memo && e.memo.is_empty()));
        if e.category.is_none() && c.is_some() {
            e.category = c.map(|c| c.id);
            e.category_by = "rule".into();
        } else if e.category.is_some() && e.category == rule.category && e.category_by.is_empty() {
            e.category_by = "rule".into();
        }
    }

    fn vat(&mut self, args: &Value) {
        let auto = auto_vat(self.d, &self.e);
        let e = &mut self.e;
        if e.currency != self.d.base {
            e.vat = 0;
            e.vat_manual = false;
            return;
        }
        let given = args.get("vat").and_then(Value::as_i64);
        e.vat_manual = match (args.get("vat_manual").and_then(Value::as_bool), given) {
            (Some(by_hand), _) => by_hand,
            (None, Some(n)) => n != auto,
            _ => e.vat_manual,
        };
        if let Some(n) = given.filter(|_| e.vat_manual) {
            e.vat = n;
        } else if !e.vat_manual && e.card_line.is_none() {
            e.vat = auto;
        }
        if e.vat < 0 {
            self.wrong.push((6, "error.negative"));
        } else if e.vat > e.amount {
            self.wrong.push((6, "error.vat_over"));
        }
    }

    fn refund(&mut self, args: &Value, given: bool) {
        let e = &mut self.e;
        if given {
            e.refund = args["refund"] == true;
        } else if self.old.is_none_or(|o| o.method != e.method) {
            e.refund = own_money(&e.method);
        }
        if let Some(v) = args.get("refund_manual") {
            e.refund_manual = v.as_i64();
            if v.as_i64().is_some_and(|n| n < 0) || (v.is_number() && v.as_i64().is_none()) {
                self.wrong.push((10, "error.bad_refund"));
            }
        } else if let Some(o) = self.old.filter(|o| o.refund_manual.is_some()) {
            let people = |x: &Expense| x.attendees.clone();
            if (o.amount, o.base, o.category) != (e.amount, e.base, e.category) || people(o) != people(e) {
                e.refund_manual = None;
                self.notes.push("saved_note.refund_reset");
            }
        }
        if !e.refund {
            e.refund_manual = None;
        }
    }

    /// What came from the card stays as the card has it.
    fn locked(&mut self) {
        let Some(o) = self.old.filter(|o| o.card_line.is_some()) else { return };
        let of = |x: &Expense| (x.amount, x.currency.clone(), x.vat, x.shop.clone(), x.date.clone());
        if of(o) != of(&self.e) {
            self.wrong.push((0, "error.locked"));
        }
    }

    fn done(mut self) -> Out<(Expense, Vec<&'static str>)> {
        self.wrong.sort_by_key(|w| w.0);
        match self.wrong.first() {
            Some((_, key)) => Err(user(*key)),
            None => Ok((self.e, self.notes)),
        }
    }
}

/// The digits at the end of a card's number, when there are four.
pub fn last4(text: &str) -> String {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.len().checked_sub(4).map(|at| digits[at..].to_string()).unwrap_or_default()
}

/// Filled in only for what a person pays and types: a statement has its own tax.
pub fn auto_vat(d: &Data, e: &Expense) -> i64 {
    if own_money(&e.method) && e.currency == d.base { money::vat(e.amount, d.vat_rate) } else { 0 }
}

pub fn blank(d: &Data) -> Expense {
    Expense { currency: d.base.clone(), person: d.me(), share_mode: "equal".into(), source: "manual".into(), attendees: vec![(d.me(), 0)], ..Expense::default() }
}

fn names(d: &Data, e: &Expense) -> String {
    e.attendees.iter().filter_map(|a| d.person(a.0)).map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// What differs, by the names the screen uses, with both values as text.
fn differences(d: &Data, a: &Expense, b: &Expense) -> Vec<(&'static str, String, String)> {
    let mut out = vec![];
    let mut see = |k: &'static str, x: String, y: String| {
        if x != y {
            out.push((k, x, y));
        }
    };
    let flag = |v: bool| if v { "1".to_string() } else { "0".to_string() };
    let opt = |v: Option<i64>| v.map(|n| n.to_string()).unwrap_or_default();
    let person = |id: i64| d.person(id).map(|p| p.name.clone()).unwrap_or_default();
    see("amount", a.amount.to_string(), b.amount.to_string());
    see("currency", a.currency.clone(), b.currency.clone());
    see("rate", a.rate.clone().unwrap_or_default(), b.rate.clone().unwrap_or_default());
    see("vat", a.vat.to_string(), b.vat.to_string());
    see("shop", a.shop.clone(), b.shop.clone());
    see("biz_no", a.biz_no.clone(), b.biz_no.clone());
    see("date", a.date.clone(), b.date.clone());
    see("time", a.time.clone(), b.time.clone());
    see("method", a.method.clone(), b.method.clone());
    see("last4", a.last4.clone(), b.last4.clone());
    see("person", person(a.person), person(b.person));
    if a.category != b.category {
        out.push(("category", d.category_name(a), d.category_name(b)));
    }
    let mut see = |k: &'static str, x: String, y: String| {
        if x != y {
            out.push((k, x, y));
        }
    };
    see("memo", a.memo.clone(), b.memo.clone());
    see("attendees", names(d, a), names(d, b));
    if a.attendees.iter().map(|x| x.0).eq(b.attendees.iter().map(|x| x.0)) && a.amount == b.amount {
        let shares = |e: &Expense| e.attendees.iter().map(|x| x.1.to_string()).collect::<Vec<_>>().join(", ");
        see("shares", shares(a), shares(b));
    }
    see("refund", flag(a.refund), flag(b.refund));
    see("refund_manual", opt(a.refund_manual), opt(b.refund_manual));
    out
}

/// Fields whose change makes an expense one that was corrected.
const CORRECTED: [&str; 7] = ["amount", "currency", "vat", "shop", "biz_no", "date", "time"];

/// What an assistant chose does not count among what the person used last.
fn chosen_by(a: &Act<'_>, old: Option<&Expense>, e: &mut Expense) {
    if a.who != "ai" {
        return;
    }
    if e.category_by.is_empty() && old.is_none_or(|o| o.category != e.category) {
        e.category_by = "model".into();
    }
    if e.memo_by.is_empty() && old.is_none_or(|o| o.memo != e.memo) {
        e.memo_by = "model".into();
    }
}

/// Saves an expense that was there, with its history. `more` names fields the differences do not show.
pub fn update(a: &Act<'_>, d: &Data, old: &Expense, mut e: Expense, more: &[&'static str]) -> Out<bool> {
    let found = differences(d, old, &e);
    if found.is_empty() && more.is_empty() && *old == e {
        return Ok(false);
    }
    if a.who != "rule" && found.iter().any(|f| CORRECTED.contains(&f.0)) {
        e.note("edited");
    }
    chosen_by(a, Some(old), &mut e);
    let fields: Vec<&str> = found.iter().map(|f| f.0).chain(more.iter().copied()).collect();
    e.put(a.c, a.now, &fields)?;
    for (field, before, after) in &found {
        a.log(Log { report: e.report, expense: Some(e.id), what: "edited", field, before, after, shop: &e.shop })?;
    }
    if let Some(report) = e.report.filter(|_| old.date != e.date) {
        reports::retitle(a, report)?;
    }
    Ok(true)
}

/// A new expense from the fields of `expense.save`.
pub fn fresh(d: &Data, args: &Value) -> Out<Expense> {
    let mut draft = Draft::new(d, None);
    draft.fill(args);
    Ok(draft.done()?.0)
}

/// Saves a new expense: the rule for its shop, its shares and its first line of history.
pub fn add(a: &Act<'_>, d: &Data, e: Expense) -> Out<i64> {
    let mut draft = Draft { d, old: None, e, notes: vec![], wrong: vec![] };
    draft.rule(true);
    let mut e = draft.e;
    if e.attendees.is_empty() {
        e.attendees = vec![(e.person, 0)];
    }
    if e.attendees.iter().map(|x| x.1).sum::<i64>() != e.amount {
        e.share_equally();
    }
    chosen_by(a, None, &mut e);
    e.put(a.c, a.now, &[])?;
    a.log(Log { report: e.report, expense: Some(e.id), what: "created", shop: &e.shop, ..Log::default() })?;
    Ok(e.id)
}

pub fn attach(a: &Act<'_>, id: i64, files: &[String]) -> Out<()> {
    for file in files {
        a.c.execute("INSERT OR IGNORE INTO receipts (expense, file, sort) SELECT ?1, id, (SELECT COALESCE(MAX(sort), 0) + 1 FROM receipts WHERE expense = ?1) FROM files WHERE id = ?2", (id, file))?;
    }
    Ok(())
}

/// The expense to change, or the answer that says why it cannot be: it moved on since it was opened.
fn current<'a>(a: &Act<'_>, v: &'a View, args: &Value) -> Out<Result<&'a Expense, Value>> {
    let id = args["id"].as_i64().unwrap_or(0);
    let Some(e) = v.d.expense(id) else { return Ok(Err(conflict("purged", Value::Null, vec![]))) };
    let rev = args["rev"].as_i64();
    let now = |gone: &str| -> Out<Value> { Ok(conflict(gone, v.expense(e), model::changed_since(a.c, "expense", id, rev.unwrap_or(0))?)) };
    if e.trashed_at.is_some() {
        return Ok(Err(now("trash")?));
    }
    let same = rev == Some(e.rev);
    if v.d.state(e) == "approved" {
        return if same { Err(user("error.approved")) } else { Ok(Err(now("approved")?)) };
    }
    if !same && args["force"] != true {
        return Ok(Err(now("")?));
    }
    Ok(Ok(e))
}

pub fn save(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let d = &v.d;
    let old = match args["id"].is_null() {
        true => None,
        false => match current(a, &v, args)? {
            Ok(e) => Some(e),
            Err(answer) => return Ok(answer),
        },
    };
    let mut draft = Draft::new(d, old);
    draft.fill(args);
    let (mut e, mut notes) = draft.done()?;
    let files: Vec<String> = args["receipts"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(String::from)).collect();
    if files.len() > RECEIPTS_MAX {
        return Err(user("error.file_many"));
    }
    let job = args["job"].as_i64();
    if a.who == "person" && old.is_some_and(|_| !args.as_object().is_some_and(|o| o.keys().all(|k| ["id", "rev", "force", "memo", "refund", "refund_manual"].contains(&k.as_str())))) {
        e.doubts.clear();
    }
    check_refund(d, &e, old, &mut notes)?;
    let id = match old {
        Some(old) => {
            update(a, d, old, e, &[])?;
            old.id
        }
        None => {
            match a.who {
                "ai" => e.source = "ai".into(),
                _ if job.is_some() => e.source = "receipt".into(),
                _ => {}
            }
            add(a, d, e)?
        }
    };
    if args.get("receipts").is_some() {
        if old.is_some() {
            a.c.execute("DELETE FROM receipts WHERE expense = ?1", [id])?;
        }
        attach(a, id, &files)?;
    }
    if let Some(job) = job {
        receipts::settle(a, job, id)?;
    }
    if let Some(report) = args.get("report") {
        match report.as_i64() {
            Some(r) if old.and_then(|o| o.report) != Some(r) => {
                if old.is_some_and(|o| o.report.is_some()) {
                    reports::take_out(a, &a.data()?, &[id])?;
                }
                let n = reports::put(a, &json!({ "id": r, "ids": [id] }))?;
                if n["n"] != 1 {
                    return Err(user("error.not_draft"));
                }
            }
            None if old.is_some_and(|o| o.report.is_some()) && reports::take_out(a, &a.data()?, &[id])? == 0 => return Err(user("error.not_draft")),
            _ => {}
        }
    }
    if args["remember"] == true {
        let d = a.data()?;
        if let Some(e) = d.expense(id) {
            setup::rule_save(a, &json!({ "shop": e.shop, "category": e.category, "memo": e.memo, "existing": args["remember_existing"] }))?;
        }
    }
    Ok(json!({ "id": id, "notes": notes }))
}

/// An amount set by hand stays within what counts. When it was within it before, it is lowered; a new one is refused.
fn check_refund(d: &Data, e: &Expense, old: Option<&Expense>, notes: &mut Vec<&'static str>) -> Out<()> {
    let Some(n) = e.refund_manual else { return Ok(()) };
    let mut with = d.clone();
    with.with(e.clone());
    let most = limits::compute(&with).get(&e.id).map_or(0, |c| c.refund_max);
    if n <= most {
        return Ok(());
    }
    if old.is_some_and(|o| o.refund_manual == Some(n)) {
        notes.push("saved_note.refund_less");
        return Ok(());
    }
    Err(user("error.bad_refund"))
}

pub fn preview(a: &Act<'_>, args: &Value) -> Rpc {
    let mut v = View::load(a)?;
    let old = args["id"].as_i64().and_then(|id| v.d.expense(id)).cloned();
    let mut draft = Draft::new(&v.d, old.as_ref());
    draft.fill(args);
    let rate_missing = draft.wrong.iter().any(|w| w.1 == "error.need_rate");
    let mut e = draft.e;
    // The rule is told apart, so the window can show it as a suggestion.
    if old.is_none() && args["category"].is_null() {
        e.category = None;
    }
    if e.attendees.iter().map(|x| x.1).sum::<i64>() != e.amount && e.share_mode != "manual" {
        e.share_equally();
    }
    let id = e.id;
    let vat_auto = auto_vat(&v.d, &e);
    v.d.with(e.clone());
    v.calcs = limits::compute(&v.d);
    let calc = v.calc(id);
    let shares: Vec<Value> = e.attendees.iter().enumerate().map(|(i, (p, share))| json!({ "person": p, "share": share, "counted": calc.counted.get(i).copied().unwrap_or(0) })).collect();
    let limit = e.category.filter(|c| v.d.category(*c).is_some_and(|c| c.limit_kind != "none")).map(|c| {
        let only = v.d.category(c).is_some_and(|c| c.limit_kind == "each").then_some(id);
        v.usage(e.person, c, &e.date, only)
    });
    let rule = v.d.rule_for(&e.shop).filter(|_| !e.shop.is_empty()).map(|r| json!({ "category": r.category, "memo": r.memo }));
    Ok(json!({ "base": if rate_missing { Value::Null } else { json!(e.base) }, "vat_auto": vat_auto, "shares": shares, "refund_amount": calc.refund, "refund_max": calc.refund_max,
        "limit": limit, "violations": calc.violations.iter().map(|v| v.json()).collect::<Vec<_>>(), "odd": calc.odd.iter().map(|o| o.json()).collect::<Vec<_>>(),
        "rule": rule, "existing": same_shop(&v.d, &e.shop).filter(|x| x.id != id).count() }))
}

/// Expenses of the shop that are not handed in and still lack a category or a memo.
pub fn same_shop<'a>(d: &'a Data, shop: &str) -> impl Iterator<Item = &'a Expense> {
    let key = crate::words::tidy(shop);
    d.expenses.iter().filter(move |e| !key.is_empty() && d.is_open(e) && (e.category.is_none() || e.memo.is_empty()) && crate::words::tidy(&e.shop) == key)
}

pub fn bulk(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let set = args["set"].as_object().filter(|s| !s.is_empty()).ok_or_else(|| user("error.nothing"))?;
    let patch: serde_json::Map<String, Value> = set.iter().filter(|(k, _)| ["category", "memo", "method", "attendees", "refund", "category_by"].contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    let patch = Value::Object(patch);
    let ids = model::ids(args, "ids");
    if ids.is_empty() {
        return Err(user("error.nothing"));
    }
    let (mut changed, mut skipped, mut why) = (0, 0, None);
    for id in ids {
        let Some(old) = d.expense(id).filter(|e| !matches!(d.state(e), "approved" | "trash")) else {
            skipped += 1;
            continue;
        };
        let mut draft = Draft::new(&d, Some(old));
        draft.fill(&patch);
        match draft.done() {
            Ok((e, _)) => {
                update(a, &d, old, e, &[])?;
                changed += 1;
            }
            Err(Fault(_, key)) => {
                skipped += 1;
                why.get_or_insert(key);
            }
        }
    }
    match why {
        Some(key) if changed == 0 => Err(user(key)),
        why => Ok(json!({ "changed": changed, "skipped": skipped, "why": why })),
    }
}

pub fn split(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let d = &v.d;
    let old = match current(a, &v, args)? {
        Ok(e) => e,
        Err(answer) => return Ok(answer),
    };
    let rows: Vec<(Option<i64>, i64)> = args["rows"].as_array().into_iter().flatten().map(|r| (r["category"].as_i64(), r["amount"].as_i64().unwrap_or(0))).collect();
    if rows.len() + 1 > ROWS_MAX {
        return Err(user("error.split_many"));
    }
    let sum: i128 = rows.iter().map(|r| r.1 as i128).sum();
    if rows.is_empty() || rows.iter().any(|r| r.1 < 1) || old.amount as i128 - sum < 1 {
        return Err(user("error.split_rows"));
    }
    let of = if old.split_of.is_empty() { format!("{}-{}", old.id, a.now) } else { old.split_of.clone() };
    let (mut vat, mut base) = (old.vat, old.base);
    let mut parts = vec![];
    for (category, amount) in rows {
        let mut e = Expense { id: 0, amount, split_of: of.clone(), source: "split".into(), exported_on: None, ..old.clone() };
        e.vat = money::portion(old.vat, amount, old.amount).min(vat);
        e.base = if old.currency == d.base { amount } else { money::portion(old.base, amount, old.amount) };
        vat -= e.vat;
        base -= e.base;
        if e.base < 1 || base < 1 {
            return Err(user("error.split_rows"));
        }
        let mut draft = Draft { d, old: Some(old), e, notes: vec![], wrong: vec![] };
        draft.category(category, args);
        let mut e = draft.done()?.0;
        if e.category.and_then(|c| d.category(c)).is_some_and(|c| c.need_memo) && e.memo.is_empty() {
            return Err(user("error.need_memo"));
        }
        if e.category != old.category && d.state(old) == "review" {
            e.held = d.hold(e.category);
        }
        parts.push(e);
    }
    let mut first = Expense { amount: old.amount - sum as i64, vat, base, split_of: of, ..old.clone() };
    if args["first"].get("category").is_some_and(|c| c.as_i64() != old.category) {
        let mut draft = Draft { d, old: Some(old), e: first, notes: vec![], wrong: vec![] };
        draft.category(args["first"]["category"].as_i64(), args);
        first = draft.done()?.0;
        if first.category.and_then(|c| d.category(c)).is_some_and(|c| c.need_memo) && first.memo.is_empty() {
            return Err(user("error.need_memo"));
        }
        if d.state(old) == "review" {
            first.held = d.hold(first.category);
        }
    }
    let mut ids = vec![old.id];
    for e in std::iter::once(&mut first).chain(parts.iter_mut()) {
        e.refund_manual = None;
        e.vat_manual = true;
        e.note("split");
        e.share_equally();
    }
    update(a, d, old, first, &["split_of"])?;
    for mut e in parts {
        e.put(a.c, a.now, &[])?;
        a.log(Log { report: e.report, expense: Some(e.id), what: "created", field: "split", after: &e.amount.to_string(), shop: &e.shop, ..Log::default() })?;
        attach(a, e.id, &old.receipts)?;
        ids.push(e.id);
    }
    Ok(json!({ "ids": ids }))
}

pub fn trash(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let ids = model::ids(args, "ids");
    let mut n = 0;
    for old in ids.iter().filter_map(|id| d.expense(*id)).filter(|e| d.is_open(e)) {
        into_trash(a, old)?;
        n += 1;
    }
    Ok(json!({ "n": n, "skipped": ids.len() - n }))
}

pub fn into_trash(a: &Act<'_>, old: &Expense) -> Out<()> {
    let mut e = old.clone();
    e.trashed_at = Some(a.now);
    e.report = None;
    e.held = Value::Null;
    e.put(a.c, a.now, &["state"])?;
    a.log(Log { report: old.report, expense: Some(e.id), what: "taken", field: "trash", shop: &e.shop, ..Log::default() })?;
    if let Some(r) = old.report {
        reports::retitle(a, r)?;
    }
    Ok(())
}

pub fn restore(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let ids = model::ids(args, "ids");
    let mut n = 0;
    for old in ids.iter().filter_map(|id| d.expense(*id)).filter(|e| e.trashed_at.is_some()) {
        let mut e = old.clone();
        e.trashed_at = None;
        e.put(a.c, a.now, &["state"])?;
        n += 1;
    }
    Ok(json!({ "n": n, "skipped": ids.len() - n }))
}

pub fn purge(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let ids = model::ids(args, "ids");
    let mut n = 0;
    for e in ids.iter().filter_map(|id| d.expense(*id)).filter(|e| e.trashed_at.is_some()) {
        remove(a, e.id)?;
        n += 1;
    }
    Ok(json!({ "n": n, "skipped": ids.len() - n }))
}

pub fn remove(a: &Act<'_>, id: i64) -> Out<()> {
    let files = db::all(a.c, "SELECT file FROM receipts WHERE expense = ?1", [id], |r| r.get(0))?;
    a.c.execute("DELETE FROM expenses WHERE id = ?1", [id])?;
    receipts::drop_unused(a, &files)?;
    model::forget_changes(a.c, "expense", id)
}

pub fn pair(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let find = |k: &str| args[k].as_i64().and_then(|id| d.expense(id)).filter(|e| e.trashed_at.is_none()).ok_or_else(|| user("error.gone"));
    let (one, two) = (find("a")?, find("b")?);
    if one.id == two.id {
        return Err(user("error.nothing"));
    }
    if args["act"] == "keep" {
        let (x, y) = if one.id < two.id { (one, two) } else { (two, one) };
        a.c.execute("INSERT OR REPLACE INTO not_same (a, b, print) VALUES (?1, ?2, ?3)", (x.id, y.id, limits::pair_print(x, y)))?;
        return Ok(json!({ "id": one.id }));
    }
    if args["act"] != "merge" {
        return Err(user("error.nothing"));
    }
    if !d.is_open(one) || !d.is_open(two) {
        return Err(user("error.pair_state"));
    }
    let (stays, goes, other) = if two.card_line.is_some() && one.card_line.is_none() { (two, one, "a") } else { (one, two, "b") };
    let mut e = merged(stays, goes, |field| args["take"][field] == other);
    if e.attendees.iter().map(|x| x.1).sum::<i64>() != e.amount {
        e.share_equally();
    }
    let wants_memo = e.category.and_then(|c| d.category(c)).is_some_and(|c| c.need_memo);
    if wants_memo && e.memo.is_empty() {
        return Err(user("error.need_memo"));
    }
    e.report_sort = if e.report == stays.report { stays.report_sort } else { goes.report_sort };
    if [stays.report, goes.report].iter().flatten().any(|r| Some(*r) != e.report) {
        a.log(Log { report: if e.report == stays.report { goes.report } else { stays.report }, expense: Some(e.id), what: "taken", shop: &e.shop, ..Log::default() })?;
    }
    let id = e.id;
    update(a, &d, stays, e, &["report"])?;
    attach(a, id, &goes.receipts)?;
    into_trash(a, goes)?;
    for r in [stays.report, goes.report].into_iter().flatten() {
        reports::retitle(a, r)?;
    }
    Ok(json!({ "id": id }))
}

/// `stays` with the fields taken from the other, and with the other's where its own are empty.
fn merged(stays: &Expense, goes: &Expense, take: impl Fn(&str) -> bool) -> Expense {
    let mut e = stays.clone();
    if stays.card_line.is_none() {
        if take("amount") {
            e.amount = goes.amount;
            e.currency = goes.currency.clone();
            e.rate = goes.rate.clone();
            e.base = goes.base;
            e.refund_manual = None;
        }
        if take("vat") || take("amount") {
            e.vat = goes.vat.min(e.amount);
            e.vat_manual = goes.vat_manual;
        }
        if take("shop") {
            e.shop = goes.shop.clone();
        }
        if take("date") {
            e.date = goes.date.clone();
        }
    }
    let mut fill = |field: &str, to: fn(&mut Expense) -> &mut String, from: &String| {
        if take(field) || to(&mut e).is_empty() {
            *to(&mut e) = from.clone();
        }
    };
    fill("time", |e| &mut e.time, &goes.time);
    fill("biz_no", |e| &mut e.biz_no, &goes.biz_no);
    fill("kind", |e| &mut e.kind, &goes.kind);
    fill("address", |e| &mut e.address, &goes.address);
    fill("approval_no", |e| &mut e.approval_no, &goes.approval_no);
    fill("memo", |e| &mut e.memo, &goes.memo);
    fill("fine_print", |e| &mut e.fine_print, &goes.fine_print);
    if take("method") {
        e.method = goes.method.clone();
        e.last4 = goes.last4.clone();
        e.refund = goes.refund;
    }
    if take("refund") {
        e.refund = goes.refund;
        e.refund_manual = goes.refund_manual;
    }
    if take("category") || e.category.is_none() {
        e.category = goes.category;
        e.category_by = goes.category_by.clone();
    }
    if take("person") {
        e.person = goes.person;
    }
    if take("attendees") {
        e.attendees = goes.attendees.clone();
        e.share_mode = goes.share_mode.clone();
    }
    if !e.attendees.iter().any(|x| x.0 == e.person) {
        e.attendees.insert(0, (e.person, 0));
        e.share_equally();
    }
    if take("report") || e.report.is_none() {
        e.report = goes.report;
    }
    if !e.refund {
        e.refund_manual = None;
    }
    e
}

