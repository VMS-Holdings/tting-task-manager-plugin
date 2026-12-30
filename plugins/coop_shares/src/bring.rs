//! Many rows at once, from a file, a pasted table or a note: read, checked line by line with the person, then saved together.
use crate::acts;
use crate::ai;
use crate::app::App;
use crate::book::Book;
use crate::coop::{self, Change, Data, Deposit, Kind, Member, NAME_MAX, NO_MAX, Refund, amount_top, clip, norm, plain, take};
use crate::day;
use crate::parse::{self, Cell, How, Table};
use crate::rpc::{Out, Rpc, s, user};
use crate::store::{Work, differing};
use crate::text::Texts;
use crate::views::person;
use base64::Engine;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const TEXT_TOP: usize = 8000;
pub const TEXT_ROWS: usize = 200;

/// The columns of each kind of table, in the order they are shown. True: needed.
pub fn fields(what: &str) -> Out<&'static [(&'static str, bool)]> {
    Ok(match what {
        "members" => &[("name", true), ("joined", true), ("shares", true), ("no", false), ("left", false), ("phone", false), ("aliases", false), ("note", false)],
        "deposits" => &[("date", true), ("time", false), ("payer", true), ("in", true), ("memo", false)],
        "refunds" => &[("date", true), ("name", true), ("paid", true), ("note", false)],
        _ => return Err(user("error.failed")),
    })
}

pub fn is_day(key: &str) -> bool {
    matches!(key, "date" | "joined" | "left")
}

pub fn is_money(key: &str) -> bool {
    matches!(key, "in" | "paid")
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Pick {
    #[default]
    Nobody,
    New,
    One(i64),
}

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub line: usize,
    /// None: not looked at yet.
    pub on: Option<bool>,
    pub cells: BTreeMap<String, String>,
    pub bad: BTreeMap<&'static str, &'static str>,
    pub warn: Vec<String>,
    /// The values each warning is about: a corrected cell needs no warning.
    pub about: Map<String, Value>,
    pub status: String,
    pub member: Option<i64>,
    pub pick: Pick,
    pub choices: Vec<i64>,
    pub change: Option<(i64, i64, &'static str, i64)>,
}

impl Row {
    pub fn of(v: &Value) -> Self {
        let words = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
        Row {
            line: v["line"].as_u64().unwrap_or(0) as usize,
            on: v["on"].as_bool(),
            cells: v["cells"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, String::from))).collect(),
            warn: words(&v["warn"]),
            about: v["about"].as_object().cloned().unwrap_or_default(),
            status: s(v, "status"),
            pick: match &v["pick"] {
                Value::String(p) if p == "new" => Pick::New,
                p => p.as_i64().map_or(Pick::Nobody, Pick::One),
            },
            ..Row::default()
        }
    }

    pub fn cell(&self, key: &str) -> &str {
        self.cells.get(key).map_or("", |c| c.trim())
    }

    fn set(&mut self, key: &str, value: impl Into<String>) {
        self.cells.insert(key.into(), value.into());
    }

    pub fn warn_about(&mut self, warn: &str, key: &str) {
        if !self.warn.iter().any(|w| w == warn) {
            self.warn.push(warn.into());
        }
        let value = json!(self.cell(key));
        self.about.entry(warn).or_insert_with(|| json!({}))[key] = value;
    }

    fn json(&self, ctx: &Ctx) -> Value {
        let who = |id: &i64| ctx.data.members.get(id).map_or(Value::Null, |m| person(m, ctx.book.get(*id)));
        json!({
            "line": self.line, "on": self.on.unwrap_or(true), "cells": self.cells, "bad": self.bad, "warn": self.warn, "about": self.about, "status": self.status,
            "member": self.member.as_ref().map_or(Value::Null, who), "pick": match &self.pick { Pick::Nobody => Value::Null, Pick::New => json!("new"), Pick::One(id) => json!(id) },
            "choices": self.choices.iter().map(who).collect::<Vec<_>>(),
            "change": self.change.map(|(from, to, kind, n)| json!({ "from": from, "to": to, "kind": kind, "shares": n }))
        })
    }

    pub fn to_fix(&self) -> bool {
        !self.bad.is_empty() || self.status == "who"
    }
}

/// What rows are checked against.
pub struct Ctx<'a> {
    pub data: &'a Data,
    book: Book,
    today: &'a str,
    lang: &'a str,
    change_date: String,
}

impl<'a> Ctx<'a> {
    pub fn new(data: &'a Data, today: &'a str, lang: &'a str, change_date: &str) -> Out<Self> {
        acts::ready(data)?;
        let change_date = match change_date.trim() {
            "" => today.to_string(),
            d => day::parse(d).map(day::text).ok_or_else(|| user("error.date_bad"))?,
        };
        if change_date.as_str() > today {
            return Err(user("error.date_future"));
        }
        Ok(Ctx { data, book: Book::new(data, today), today, lang, change_date })
    }

    fn how(&self) -> How<'a> {
        How { today: self.today, lang: self.lang, order: None }
    }

    fn digits(&self) -> u32 {
        self.data.digits()
    }
}

// ---------- checking ----------
/// Reads a day in its cell and writes it back as `2026-05-10`.
fn check_day(row: &mut Row, key: &'static str, ctx: &Ctx, need: bool) -> Option<String> {
    let text = row.cell(key).to_string();
    if text.is_empty() {
        if need {
            row.bad.insert(key, "bad.date_missing");
        }
        return None;
    }
    let Some(d) = parse::date(&text, &ctx.how()) else {
        row.bad.insert(key, "bad.date");
        return None;
    };
    row.set(key, d.date.clone());
    if d.unsure {
        row.warn_about("date_order", key);
    }
    if key == "date" && !d.time.is_empty() && row.cell("time").is_empty() && row.cells.contains_key("time") {
        row.set("time", d.time);
    }
    if d.date.as_str() > ctx.today {
        row.bad.insert(key, "bad.date_future");
        return None;
    }
    Some(d.date)
}

fn check_money(row: &mut Row, key: &'static str, ctx: &Ctx) -> Option<i64> {
    let text = row.cell(key).to_string();
    if text.is_empty() {
        row.bad.insert(key, "bad.amount_missing");
        return None;
    }
    let digits = ctx.digits();
    match parse::money(&text, digits).filter(|n| (1..=amount_top(digits)).contains(n)) {
        Some(n) => {
            row.set(key, plain(n, digits, ctx.lang));
            Some(n)
        }
        None => {
            row.bad.insert(key, "bad.amount");
            None
        }
    }
}

/// Rows already kept, by what makes two alike. Each is matched once, so of k rows only the first m are "already there".
type Alike = HashMap<(String, String, i64), Vec<(String, bool)>>;

/// Times that may be the same: one is missing, or has no seconds.
fn fits(a: &str, b: &str) -> bool {
    a.is_empty() || b.is_empty() || a == b || (a.len() != b.len() && a.get(..5) == b.get(..5))
}

fn deposits_kept(data: &Data) -> Alike {
    let mut kept = Alike::new();
    for d in data.deposits.values() {
        kept.entry((d.date.clone(), norm(&d.name), d.amount)).or_default().push((d.time.clone(), false));
    }
    kept
}

fn refunds_kept(data: &Data) -> Alike {
    let mut kept = Alike::new();
    for f in data.refunds.values() {
        kept.entry((f.date.clone(), f.member.to_string(), f.paid)).or_default().push((String::new(), false));
    }
    kept
}

/// Whether one written by hand is there already, by the rule of a table.
pub fn has_deposit(data: &Data, d: &Deposit) -> bool {
    deposits_kept(data).get(&(d.date.clone(), norm(&d.name), d.amount)).is_some_and(|all| all.iter().any(|(t, _)| fits(t, &d.time)))
}

pub fn has_refund(data: &Data, r: &Refund) -> bool {
    refunds_kept(data).contains_key(&(r.date.clone(), r.member.to_string(), r.paid))
}

fn mark_same(rows: &mut [Row], keys: &[Option<(String, String, i64)>], kept: &mut Alike) {
    // The same time first, so that a row without one does not take its place.
    for exact in [true, false] {
        for (row, key) in rows.iter_mut().zip(keys) {
            let Some(all) = key.as_ref().filter(|_| row.status != "same").and_then(|k| kept.get_mut(k)) else { continue };
            let time = row.cell("time").to_string();
            let free = all.iter_mut().find(|(t, used)| !used && if exact { !time.is_empty() && *t == time } else { fits(t, &time) });
            if let Some(found) = free {
                found.1 = true;
                row.status = "same".into();
            }
        }
    }
}

/// Members of a table row's name.
fn of_name(data: &Data, name: &str) -> Vec<i64> {
    let key = norm(name);
    data.ordered().into_iter().filter(|m| norm(&m.name) == key).map(|m| m.id).collect()
}

/// Looks at every row again. What a person turned on or off stays, unless what the row is changed.
pub fn check(ctx: &Ctx, what: &str, rows: &mut [Row]) -> Out<()> {
    let old: Vec<String> = rows.iter().map(|r| r.status.clone()).collect();
    for r in rows.iter_mut() {
        r.bad.clear();
        r.choices.clear();
        (r.member, r.change) = (None, None);
        r.status = "new".into();
        for (key, _) in fields(what)? {
            r.cells.entry(key.to_string()).or_default();
        }
        let (cells, about) = (&r.cells, &r.about);
        r.warn.retain(|w| about.get(w).and_then(Value::as_object).is_none_or(|a| a.iter().any(|(k, v)| cells.get(k).map(|c| c.trim()) == v.as_str())));
    }
    match what {
        "members" => check_members(ctx, rows),
        "deposits" => {
            let mut keys = vec![];
            for r in rows.iter_mut() {
                let date = check_day(r, "date", ctx, true);
                if !r.cell("time").is_empty() {
                    match parse::time(r.cell("time")) {
                        Some(t) => r.set("time", t),
                        None => _ = r.bad.insert("time", "bad.date"),
                    }
                }
                let amount = check_money(r, "in", ctx);
                let payer = clip(r.cell("payer"), NAME_MAX);
                r.set("payer", payer.clone());
                let memo = coop::mask(r.cell("memo"));
                r.set("memo", memo);
                keys.push(date.zip(amount).map(|(d, n)| (d, norm(&payer), n)));
            }
            mark_same(rows, &keys, &mut deposits_kept(ctx.data));
        }
        _ => {
            let mut keys = vec![];
            for r in rows.iter_mut() {
                let date = check_day(r, "date", ctx, true);
                let paid = check_money(r, "paid", ctx);
                let name = clip(r.cell("name"), NAME_MAX);
                r.set("name", name.clone());
                let note = coop::note(r.cell("note"));
                r.set("note", note);
                let named = of_name(ctx.data, &name);
                r.member = match (&r.pick, &named[..]) {
                    (Pick::One(id), _) if ctx.data.members.contains_key(id) => Some(*id),
                    (_, [one]) => Some(*one),
                    _ => None,
                };
                if r.member.is_none() {
                    r.status = "who".into();
                    r.pick = Pick::Nobody;
                }
                if named.len() != 1 {
                    r.choices = named;
                }
                keys.push(date.zip(paid).zip(r.member).map(|((d, n), m)| (d, m.to_string(), n)));
            }
            mark_same(rows, &keys, &mut refunds_kept(ctx.data));
        }
    }
    let idle = |s: &str| matches!(s, "same" | "unchanged");
    for (r, old) in rows.iter_mut().zip(old) {
        if r.on.is_none() || (!old.is_empty() && idle(&old) != idle(&r.status)) {
            r.on = Some(!idle(&r.status));
        }
    }
    Ok(())
}

/// A register row, read.
#[derive(Clone, Debug, Default)]
struct Person {
    name: String,
    no: String,
    joined: Option<String>,
    left: Option<String>,
    shares: Option<i64>,
    phone4: String,
    aliases: Vec<String>,
    note: String,
}

fn read_person(row: &mut Row, ctx: &Ctx, known: bool) -> Person {
    let name = clip(row.cell("name"), NAME_MAX);
    if name.is_empty() {
        row.bad.insert("name", "bad.name");
    }
    row.set("name", name.clone());
    let no = clip(row.cell("no"), NO_MAX);
    row.set("no", no.clone());
    let joined = check_day(row, "joined", ctx, !known);
    let left = check_day(row, "left", ctx, false);
    if let (Some(j), Some(l)) = (&joined, &left)
        && l < j
    {
        row.bad.insert("left", "bad.left_before");
    }
    let leaves = !row.cell("left").is_empty();
    let text = row.cell("shares").to_string();
    let shares = parse::count(&text).filter(|n| (0..=coop::SHARES_TOP).contains(n));
    match shares {
        Some(n) => row.set("shares", n.to_string()),
        None if !text.is_empty() => _ = row.bad.insert("shares", "bad.shares"),
        None if known => {}
        None => _ = row.bad.insert("shares", if leaves { "bad.left_shares" } else { "bad.shares_missing" }),
    }
    let phone4 = coop::phone4(row.cell("phone"));
    // A sheet that kept `0937` as a number lost its zero.
    let phone4 = if phone4.len() == 3 { format!("0{phone4}") } else { phone4 };
    row.set("phone", phone4.clone());
    let aliases = coop::aliases(row.cell("aliases").split([',', ';', '、', '，', '|', '/']).map(String::from), &name);
    let note = coop::note(row.cell("note"));
    row.set("note", note.clone());
    Person { name, no, joined, left, shares, phone4, aliases, note }
}

fn check_members(ctx: &Ctx, rows: &mut [Row]) {
    let histories = ctx.data.histories();
    let by_no: HashMap<String, i64> = ctx.data.members.values().map(|m| (m.no.to_lowercase(), m.id)).collect();
    let mut named: HashMap<String, Vec<i64>> = HashMap::new();
    for m in ctx.data.ordered() {
        named.entry(norm(&m.name)).or_default().push(m.id);
    }
    let first = |id: &i64| histories.get(id).and_then(|h| h.iter().find(|c| c.kind == Kind::Join)).map(|c| c.date.clone());
    let (mut numbers, mut taken) = (HashSet::new(), HashSet::new());
    for r in rows.iter_mut() {
        let no = clip(r.cell("no"), NO_MAX).to_lowercase();
        let same = named.get(&norm(r.cell("name"))).cloned().unwrap_or_default();
        let joined = parse::date(r.cell("joined"), &ctx.how()).map(|d| d.date);
        let both: Vec<i64> = same.iter().filter(|id| joined.is_some() && first(id) == joined).copied().collect();
        let target = match (&r.pick, by_no.get(&no), &both[..]) {
            (Pick::One(id), _, _) if ctx.data.members.contains_key(id) => Some(*id),
            (Pick::New, None, _) => None,
            (_, Some(id), _) => Some(*id),
            (_, None, [one]) if no.is_empty() => Some(*one),
            _ if !same.is_empty() => {
                r.status = "who".into();
                r.pick = Pick::Nobody;
                None
            }
            _ => None,
        };
        r.choices = if by_no.contains_key(&no) || (no.is_empty() && both.len() == 1) { vec![] } else { same };
        let p = read_person(r, ctx, target.is_some());
        if !no.is_empty() && !numbers.insert(no) {
            r.bad.insert("no", "bad.no_same");
        }
        r.member = target;
        let Some(id) = target else { continue };
        if !taken.insert(id) {
            r.bad.insert("no", "bad.no_same");
        }
        // The change is tried on this member alone.
        let mut one = Data { setup: ctx.data.setup.clone(), ..Data::default() };
        one.members.insert(id, ctx.data.members[&id].clone());
        one.changes = histories.get(&id).into_iter().flatten().map(|c| (c.id, (*c).clone())).collect();
        one.next.changes = i64::MAX / 2;
        let was = one.clone();
        r.change = put_person(&mut one, id, &p, &ctx.change_date, ctx.today);
        r.status = if one.members == was.members && one.changes == was.changes { "unchanged" } else { "update" }.into();
        if coop::check_history(&one.history(id), one.unit(), one.digits()).is_err() {
            let moved = p.joined.is_some() && p.joined != first(&id);
            r.bad.entry(if moved { "joined" } else { "shares" }).or_insert(if moved { "bad.date" } else { "bad.shares" });
        }
    }
}

/// Writes a row over the member it is about. Empty cells leave what is there. Different shares become a change of their own, given back.
fn put_person(data: &mut Data, id: i64, p: &Person, change_date: &str, today: &str) -> Option<(i64, i64, &'static str, i64)> {
    let sample = data.members[&id].sample;
    if let Some(m) = data.members.get_mut(&id) {
        let keep = |new: &str, old: &str| if new.is_empty() { old.to_string() } else { new.to_string() };
        m.name = keep(&p.name, &m.name);
        m.no = keep(&p.no, &m.no);
        m.phone4 = keep(&p.phone4, &m.phone4);
        m.note = keep(&p.note, &m.note);
        m.aliases = coop::aliases(m.aliases.iter().chain(&p.aliases).cloned().collect::<Vec<_>>().into_iter(), &m.name);
    }
    let (first, last) = {
        let h = data.history(id);
        (h.iter().find(|c| c.kind == Kind::Join).map(|c| c.id), h.last().map(|c| (*c).clone()))
    };
    if let (Some(first), Some(j)) = (first, &p.joined) {
        data.changes.get_mut(&first).unwrap().date = j.clone();
    }
    let out = last.filter(|c| c.kind == Kind::Leave);
    let put = |data: &mut Data, date: &str, kind: Kind, shares: i64| {
        let c = Change { id: take(&mut data.next.changes), member: id, date: date.into(), kind, shares, sample, ver: 1 };
        data.changes.insert(c.id, c);
    };
    // Before the member left, if they did: that is what the row's shares mean.
    let held = match &out {
        Some(leave) => Book::new(data, &day::before(&leave.date, 1)).get(id).shares,
        None => Book::new(data, today).get(id).shares,
    };
    let on = match (&p.left, &out) {
        (Some(l), _) => l.as_str().min(change_date),
        (None, None) => change_date,
        // The row does not say that they left, so its shares cannot be told.
        (None, Some(_)) => return None,
    };
    let change = p.shares.filter(|n| *n != held && !(p.left.is_some() && *n == 0)).map(|n| {
        let kind = if n > held { Kind::Add } else { Kind::Reduce };
        put(data, on, kind, (n - held).abs());
        (held, n, kind.name(), (n - held).abs())
    });
    if let Some(left) = &p.left {
        match out {
            Some(leave) => data.changes.get_mut(&leave.id).unwrap().date = left.clone(),
            None => put(data, left, Kind::Leave, 0),
        }
    }
    change
}

// ---------- reading ----------
/// The names a column goes by in every language of the app, the screen's own language first.
fn names_of(texts: &Texts, lang: &str, key: &str) -> Vec<String> {
    let langs = [lang].into_iter().chain(crate::LANGS.into_iter().filter(|l| *l != lang));
    langs.flat_map(|l| texts.t(l, &format!("cols.{key}"), &[]).split('|').map(title).collect::<Vec<_>>()).collect()
}

/// A heading for comparing: `입금액(원)` is `입금액`.
fn title(s: &str) -> String {
    let bare: String = norm(s).split(['(', '[']).next().unwrap_or("").trim_end_matches(['*', ':', '.']).into();
    if bare.is_empty() { norm(s) } else { bare }
}

type Map1 = BTreeMap<String, Option<usize>>;

/// A bank statement brought in for its refunds calls the member the payer's column and the money paid the one that went out.
fn names_for(what: &str, texts: &Texts, lang: &str, key: &str) -> Vec<String> {
    let mut names = names_of(texts, lang, key);
    let also = match (what, key) {
        ("refunds", "name") => "payer",
        ("refunds", "paid") => "out",
        ("refunds", "note") => "memo",
        _ => return names,
    };
    names.extend(names_of(texts, lang, also));
    names
}

fn map_names(what: &str, texts: &Texts, lang: &str, titles: &[String]) -> Out<Map1> {
    let mut used = HashSet::new();
    let mut map = Map1::new();
    for (key, _) in fields(what)? {
        let names = names_for(what, texts, lang, key);
        let found = names.iter().find_map(|n| titles.iter().position(|t| t == n && !t.is_empty()).filter(|i| !used.contains(i)));
        used.extend(found);
        map.insert(key.to_string(), found);
    }
    Ok(map)
}

/// A table with its heading found, kept while its columns are being chosen.
#[derive(Clone)]
pub struct Kept {
    what: String,
    table: Table,
    titles: Vec<String>,
    /// Where the data begins.
    from: usize,
    /// Columns of account or resident numbers: never shown, sent or chosen.
    secret: HashSet<usize>,
    /// Columns of money going the other way than what is brought in.
    other: Vec<usize>,
}

/// None: not a table with a heading we know, nor one that looks like a table.
fn heading(what: &str, table: Table, texts: &Texts, lang: &str, is_table: bool) -> Out<Option<Kept>> {
    let titles = |r: &[Cell]| r.iter().map(|c| title(&c.text)).collect::<Vec<_>>();
    let mut best: Option<(usize, usize, usize)> = None;
    for (i, (_, row)) in table.rows.iter().enumerate().filter(|(_, (_, r))| r.iter().any(|c| *c != Cell::default())).take(parse::HEAD_WITHIN) {
        let map = map_names(what, texts, lang, &titles(row))?;
        let need = fields(what)?.iter().filter(|(k, need)| *need && map[*k].is_some()).count();
        let all = map.values().flatten().count();
        if all >= 2 && best.is_none_or(|(n, a, _)| (need, all) > (n, a)) {
            best = Some((need, all, i));
        }
    }
    let known = best.map(|(_, _, i)| i);
    if known.is_none() && !is_table {
        return Ok(None);
    }
    let how = How { today: "2000-01-01", lang, order: None };
    let value = |c: &Cell| c.num.is_some() || parse::money(&c.text, 2).is_some() || parse::date(&c.text, &how).is_some();
    // A heading in words we do not know still has no amounts or days in it.
    let wide = |r: &[Cell]| r.iter().filter(|c| **c != Cell::default()).count() >= 2;
    let guess = || table.rows.iter().position(|(_, r)| wide(r)).filter(|i| !table.rows[*i].1.iter().any(value));
    let head = known.or_else(guess);
    let width = table.width();
    let mut shown: Vec<String> = head.map_or(vec![], |i| table.rows[i].1.iter().map(|c| clip(&coop::mask(&c.text), 60)).collect());
    shown.resize(width, String::new());
    let from = head.map_or(0, |i| i + 1);
    let keys: Vec<String> = shown.iter().map(|t| title(t)).collect();
    let find = |key: &str| {
        let names = names_of(texts, lang, key);
        keys.iter().position(|t| !t.is_empty() && names.contains(t))
    };
    let phone = if what == "members" { find("phone") } else { None };
    let secret = (0..width).filter(|n| Some(*n) != phone && is_secret(&table, from, *n, &shown[*n])).collect();
    let other = match what {
        "deposits" => find("out").into_iter().collect(),
        "refunds" => {
            let (came, paid) = (names_of(texts, lang, "in"), names_for(what, texts, lang, "paid"));
            (0..width).filter(|n| came.contains(&keys[*n]) && !paid.contains(&keys[*n])).collect()
        }
        _ => vec![],
    };
    let k = Kept { what: what.into(), table, titles: shown, from, secret, other };
    if k.data().count() > parse::ROWS_TOP {
        return Err(user("error.too_many"));
    }
    Ok(Some(k))
}

fn is_secret(table: &Table, from: usize, n: usize, name: &str) -> bool {
    let name = norm(name);
    if ["계좌번호", "주민등록번호", "주민번호", "accountnumber", "accountno", "口座番号", "账号", "iban", "númerodecuenta", "númerodaconta", "numérodecompte"].iter().any(|w| name.contains(w)) {
        return true;
    }
    let cells: Vec<&str> = table.rows[from..].iter().filter_map(|(_, r)| r.get(n)).map(|c| c.text.as_str()).filter(|t| !t.is_empty()).take(20).collect();
    let how = How { today: "2000-01-01", lang: "en", order: None };
    let long = |t: &&&str| coop::mask(t) == "•••" && parse::date(t, &how).is_none();
    !cells.is_empty() && cells.iter().filter(long).count() * 2 > cells.len()
}

impl Kept {
    /// The rows under the heading, blank ones left out.
    fn data(&self) -> impl Iterator<Item = &(usize, Vec<Cell>)> {
        self.table.rows[self.from..].iter().filter(|(_, r)| r.iter().any(|c| *c != Cell::default()))
    }

    fn sample(&self, n: usize) -> String {
        let shown = |c: &Cell| if c.text.is_empty() { c.time().unwrap_or_default() } else { clip(&coop::mask_phones(&c.text), 40) };
        self.data().filter_map(|(_, r)| r.get(n)).map(shown).find(|t| !t.is_empty()).unwrap_or_default()
    }

    fn may(&self, n: usize) -> bool {
        // Money that came in is never what was paid back, whoever says so.
        n < self.titles.len() && !self.secret.contains(&n) && !(self.what == "refunds" && self.other.contains(&n))
    }

    /// What the model sees to match columns: the headings and five rows.
    fn shown(&self) -> Vec<Value> {
        let cells = |n: usize| self.data().take(5).map(|(_, r)| r.get(n).map_or(String::new(), |c| clip(&coop::mask_phones(&c.text), 60))).collect::<Vec<_>>();
        (0..self.titles.len()).filter(|n| self.may(*n)).map(|n| json!({ "column": n, "heading": self.titles[n], "rows": cells(n) })).collect()
    }

    /// Whether the column holds what the field asks for in most of its first rows.
    fn bears(&self, n: usize, key: &str, how: &How, digits: u32) -> bool {
        let cells: Vec<&Cell> = self.data().filter_map(|(_, r)| r.get(n)).filter(|c| **c != Cell::default()).take(20).collect();
        let good = |c: &&&Cell| match key {
            k if is_day(k) => c.date(how).is_some(),
            k if is_money(k) => c.money(digits).is_some(),
            "shares" => parse::count(&c.text).is_some(),
            "time" => c.time().is_some() || c.date(how).is_some_and(|d| !d.time.is_empty()),
            _ => true,
        };
        !cells.is_empty() && cells.iter().filter(good).count() * 2 >= cells.len()
    }

    /// Turns the table into rows with the chosen columns. Gives the rows left out: money going the other way, and blanks and sums.
    fn rows(&self, map: &Map1, ctx: &Ctx, texts: &Texts) -> Out<(Vec<Row>, usize, usize)> {
        let totals = names_of(texts, ctx.lang, "total");
        let digits = ctx.digits();
        let mut hows: HashMap<&str, How> = HashMap::new();
        for (key, _) in fields(&self.what)?.iter().filter(|(k, _)| is_day(k)) {
            if let Some(n) = map[*key] {
                let order = parse::order_of(self.data().filter_map(|(_, r)| r.get(n)).filter(|c| c.num.is_none()).map(|c| c.text.as_str()));
                hows.insert(key, How { order, ..ctx.how() });
            }
        }
        let (mut rows, mut other, mut blank) = (vec![], 0, self.table.rows.len() - self.from - self.data().count());
        let none = Cell::default();
        // One column with both signs is a statement: what is below zero went out.
        let paid = map.get("paid").copied().flatten();
        let signed = paid.is_some_and(|n| self.data().filter_map(|(_, r)| r.get(n)?.money(digits)).any(|n| n < 0));
        for (line, r) in self.data() {
            let at = |key: &str| map.get(key).copied().flatten().and_then(|n| r.get(n)).unwrap_or(&none);
            let head = r.iter().map(|c| title(&c.text)).find(|t| !t.is_empty()).unwrap_or_default();
            let dated = hows.iter().any(|(k, how)| at(k).date(how).is_some());
            let again = self.from > 0 && r.iter().zip(&self.titles).filter(|(c, t)| !c.text.is_empty() && c.text == **t).count() >= 2;
            if again || (!dated && totals.contains(&head)) || fields(&self.what)?.iter().all(|(k, need)| !need || *at(k) == none) {
                blank += 1;
                continue;
            }
            if let Some(key) = ["in", "paid"].into_iter().find(|k| map.get(*k).copied().flatten().is_some()) {
                let amount = at(key).money(digits);
                let moved = self.other.iter().filter_map(|n| r.get(*n)?.money(digits)).any(|n| n != 0);
                let nothing = amount == Some(0) || (*at(key) == none && !self.other.is_empty());
                let against = amount.is_some_and(|n| if key == "in" { n < 0 } else { signed && n > 0 });
                if against || (nothing && moved) {
                    other += 1;
                    continue;
                }
                if nothing {
                    blank += 1;
                    continue;
                }
            }
            let mut row = Row { line: *line, ..Row::default() };
            for (key, _) in fields(&self.what)? {
                let c = at(key);
                let text = match *key {
                    k if is_day(k) => match hows.get(k).and_then(|how| c.date(how)) {
                        Some(d) => {
                            row.set(k, d.date.clone());
                            if d.unsure {
                                row.warn_about("date_order", k);
                            }
                            if k == "date" && !d.time.is_empty() && at("time").time().is_none() {
                                row.set("time", d.time);
                            }
                            d.date
                        }
                        None => c.text.clone(),
                    },
                    // A date and time in the time column, too.
                    "time" => c.time().or_else(|| c.date(&ctx.how()).map(|d| d.time)).filter(|t| !t.is_empty()).unwrap_or_else(|| row.cell("time").into()),
                    k if is_money(k) => c.money(digits).map_or_else(|| c.text.clone(), |n| plain(n.abs(), digits, ctx.lang)),
                    _ => c.text.clone(),
                };
                row.set(key, text);
            }
            // Shares of someone who left mean the shares before. Nothing there, or 0, is for the person to say.
            if self.what == "members" && !row.cell("left").is_empty() && parse::count(row.cell("shares")) == Some(0) {
                row.set("shares", "");
            }
            rows.push(row);
        }
        Ok((rows, other, blank))
    }
}

/// Rows of a kept table under one choice of columns.
fn preview(app: &App, ctx: &Ctx, texts: &Texts, id: &str, kept: &Kept, map: &Map1, mapped_by: &str) -> Rpc {
    let missing: Vec<&str> = fields(&kept.what)?.iter().filter(|(k, need)| *need && map[*k].is_none()).map(|(k, _)| *k).collect();
    let (mut rows, other, blank) = if missing.is_empty() { kept.rows(map, ctx, texts)? } else { (vec![], 0, 0) };
    check(ctx, &kept.what, &mut rows)?;
    let columns: Vec<Value> = (0..kept.titles.len()).filter(|n| kept.may(*n)).map(|n| json!({ "n": n, "title": kept.titles[n], "sample": kept.sample(n) })).collect();
    let fields: Vec<Value> = fields(&kept.what)?.iter().map(|(key, need)| json!({ "key": key, "need": need })).collect();
    app.keep_table(id, kept);
    let (came, gone) = if kept.what == "refunds" { (other, 0) } else { (0, other) };
    Ok(shape(ctx, &kept.what, rows, json!({
        "what": kept.what, "table": id, "by": "table", "mapped_by": mapped_by, "columns": columns, "fields": fields, "map": map, "missing": missing, "skipped": { "in": came, "out": gone, "blank": blank }
    })))
}

/// Lines to correct come first. `absent` counts members the table does not speak of.
fn shape(ctx: &Ctx, what: &str, mut rows: Vec<Row>, mut v: Value) -> Value {
    rows.sort_by_key(|r| !r.to_fix());
    let seen: HashSet<i64> = rows.iter().filter_map(|r| r.member).collect();
    let absent = if what == "members" && !rows.is_empty() { ctx.data.members.keys().filter(|id| ctx.book.get(**id).is_in && !seen.contains(id)).count() } else { 0 };
    v["rows"] = json!(rows.iter().map(|r| r.json(ctx)).collect::<Vec<_>>());
    v["absent"] = json!(absent);
    v
}

fn bytes(app: &App, args: &Value) -> Out<Vec<u8>> {
    if let Some(data) = args["data"].as_str() {
        let data = data.rsplit_once("base64,").map_or(data, |(_, d)| d);
        if data.len() > parse::FILE_TOP / 3 * 4 + 8 {
            return Err(user("error.too_big"));
        }
        return base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|_| user("error.file_kind"));
    }
    // Only what the app put into the plugin's own folder.
    let root = app.env().data.canonicalize().map_err(|_| user("error.file_kind"))?;
    let path = root.join(s(args, "path")).canonicalize().map_err(|_| user("error.file_kind"))?;
    let size = std::fs::metadata(&path).map_err(|_| user("error.file_kind"))?;
    if !path.starts_with(&root) || !size.is_file() {
        return Err(user("error.file_kind"));
    }
    if size.len() > parse::FILE_TOP as u64 {
        return Err(user("error.too_big"));
    }
    std::fs::read(&path).map_err(|_| user("error.file_kind"))
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let what = s(args, "what");
    fields(&what)?;
    let e = app.env();
    let today = app.today();
    let data = Data::load(&app.db()?)?;
    let ctx = Ctx::new(&data, &today, &e.lang, "")?;
    let text = args["text"].as_str();
    let table = match text {
        Some(t) if t.trim().is_empty() => return Err(user("error.nothing")),
        Some(t) if t.len() > parse::FILE_TOP => return Err(user("error.too_big")),
        Some(t) => parse::cut(t, if t.contains('\t') { '\t' } else { parse::delimiter(t) }),
        None => parse::file(&bytes(app, args)?, &e.lang)?,
    };
    if !table.rows.iter().any(|(_, r)| r.iter().any(|c| *c != Cell::default())) {
        return Err(user("error.no_rows"));
    }
    let is_table = text.is_none_or(|t| t.contains('\t'));
    let Some(kept) = heading(&what, table, &e.texts, &e.lang, is_table)? else {
        return read_note(app, &ctx, &what, text.unwrap_or_default());
    };
    let titles: Vec<String> = kept.titles.iter().enumerate().map(|(n, t)| if kept.may(n) { title(t) } else { String::new() }).collect();
    let mut map = map_names(&what, &e.texts, &e.lang, &titles)?;
    let missing = fields(&what)?.iter().any(|(k, need)| *need && map[*k].is_none());
    let mut by = "names";
    if missing && let Some(found) = ai::columns(app, &what, &kept.shown(), &map) {
        let how = ctx.how();
        for (key, n) in found {
            let free = map.get(&key).is_some_and(Option::is_none) && !map.values().flatten().any(|m| *m == n);
            if free && kept.may(n) && kept.bears(n, &key, &how, ctx.digits()) {
                map.insert(key, Some(n));
                by = "model";
            }
        }
    }
    preview(app, &ctx, &e.texts, &app.new_id(), &kept, &map, by)
}

/// The same table with the columns a person chose.
pub fn map(app: &App, args: &Value) -> Rpc {
    let id = s(args, "table");
    let kept = app.table(&id).ok_or_else(|| user("error.nothing"))?;
    let e = app.env();
    let today = app.today();
    let data = Data::load(&app.db()?)?;
    let ctx = Ctx::new(&data, &today, &e.lang, &s(args, "change_date"))?;
    let given = |key: &str| args["map"][key].as_u64().map(|n| n as usize).filter(|n| kept.may(*n));
    let map: Map1 = fields(&kept.what)?.iter().map(|(k, _)| (k.to_string(), given(k))).collect();
    preview(app, &ctx, &e.texts, &id, &kept, &map, "names")
}

pub fn again(app: &App, args: &Value) -> Rpc {
    let what = s(args, "what");
    let e = app.env();
    let today = app.today();
    let data = Data::load(&app.db()?)?;
    let ctx = Ctx::new(&data, &today, &e.lang, &s(args, "change_date"))?;
    let mut rows = given(args)?;
    check(&ctx, &what, &mut rows)?;
    Ok(json!({ "rows": rows.iter().map(|r| r.json(&ctx)).collect::<Vec<_>>() }))
}

fn given(args: &Value) -> Out<Vec<Row>> {
    let rows: Vec<Row> = args["rows"].as_array().into_iter().flatten().map(Row::of).collect();
    if rows.len() > parse::ROWS_TOP { Err(user("error.too_many")) } else { Ok(rows) }
}

/// Text that is no table: the model reads it, the code checks what it said, and line by line rules read it otherwise.
fn read_note(app: &App, ctx: &Ctx, what: &str, note: &str) -> Rpc {
    let note = note.trim();
    if note.chars().count() > TEXT_TOP {
        return Err(user("error.too_long"));
    }
    let hidden = if what == "members" { coop::mask_phones(note) } else { coop::mask(note) };
    let (by, mut rows) = match ai::rows(app, what, &hidden) {
        Some(cells) if !cells.is_empty() => ("model", written(ctx, what, &hidden, cells)),
        _ => ("rules", by_rules(ctx, what, note)),
    };
    if rows.is_empty() {
        return Err(user("error.no_rows"));
    }
    check(ctx, what, &mut rows)?;
    Ok(shape(ctx, what, rows, json!({
        "what": what, "table": "", "by": by, "mapped_by": "names", "columns": [], "fields": [], "map": {}, "missing": [], "skipped": { "in": 0, "out": 0, "blank": 0 }
    })))
}

/// Marks every name, day and amount of the model that the text does not bear out.
fn written(ctx: &Ctx, what: &str, note: &str, all: Vec<Map<String, Value>>) -> Vec<Row> {
    let squeezed = norm(note);
    let how = ctx.how();
    let (mut days, mut sums) = (HashSet::new(), HashSet::new());
    for line in note.lines() {
        let mut from = 0;
        while let Some((_, end, d)) = parse::find_date(&line[from..], &how) {
            days.insert(d.date);
            from += end;
        }
        let mut from = 0;
        while let Some((_, end, n)) = parse::find_money(&line[from..], ctx.digits()) {
            sums.insert(n);
            from += end;
        }
    }
    let read = |(i, cells): (usize, Map<String, Value>)| {
        let mut row = Row { line: i + 1, ..Row::default() };
        for (key, _) in fields(what).unwrap_or(&[]) {
            let text = cells.get(*key).map_or(String::new(), |v| v.as_str().map_or_else(|| if v.is_number() { v.to_string() } else { String::new() }, String::from));
            row.set(key, clip(&text, coop::NOTE_MAX));
            let text = row.cell(key).to_string();
            if text.is_empty() {
                continue;
            }
            let there = squeezed.contains(&norm(&text));
            let ok = match *key {
                k if is_day(k) => {
                    let d = parse::date(&text, &how).map(|d| d.date);
                    if let Some(d) = &d {
                        row.set(key, d.clone());
                    }
                    there || d.is_some_and(|d| days.contains(&d))
                }
                k if is_money(k) => {
                    let n = parse::money(&text, ctx.digits());
                    if let Some(n) = n.filter(|n| *n > 0) {
                        row.set(key, plain(n, ctx.digits(), ctx.lang));
                    }
                    there || n.is_some_and(|n| sums.contains(&n))
                }
                "name" | "payer" | "shares" => there,
                _ => true,
            };
            if !ok {
                row.warn_about("not_written", key);
            }
        }
        row
    };
    all.into_iter().take(TEXT_ROWS).enumerate().map(read).collect()
}

/// One row a line: a day, an amount or shares, and what is left is the name.
fn by_rules(ctx: &Ctx, what: &str, note: &str) -> Vec<Row> {
    let how = ctx.how();
    let lines = note.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()).take(TEXT_ROWS);
    let read = |(i, line): (usize, &str)| {
        let mut row = Row { line: i + 1, ..Row::default() };
        let mut rest = line.to_string();
        let day = if what == "members" { "joined" } else { "date" };
        if let Some((a, b, d)) = parse::find_date(&rest, &how) {
            row.set(day, d.date.clone());
            if d.unsure {
                row.warn_about("date_order", day);
            }
            if what == "deposits" {
                row.set("time", d.time);
            }
            rest.replace_range(a..b, "\u{1}");
        }
        // After the day: `20260510143005` is one, not an account number.
        rest = if what == "members" { coop::mask_phones(&rest) } else { coop::mask(&rest) };
        if what == "members" {
            if let Some((a, b, n)) = parse::find_count(&rest) {
                row.set("shares", n.to_string());
                rest.replace_range(a..b, "\u{1}");
            }
        } else if let Some((a, b, n)) = parse::find_money(&rest, ctx.digits()) {
            row.set(if what == "deposits" { "in" } else { "paid" }, plain(n, ctx.digits(), ctx.lang));
            rest.replace_range(a..b, "\u{1}");
        }
        let name = rest.split('\u{1}').map(|p| p.trim_matches(|c: char| c.is_whitespace() || ",;:|/·-–、，".contains(c))).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
        row.set(if what == "deposits" { "payer" } else { "name" }, clip(&name, NAME_MAX));
        row
    };
    lines.map(read).collect()
}

// ---------- saving ----------
pub fn save(w: &mut Work, args: &Value) -> Rpc {
    let what = s(args, "what");
    let mut rows = given(args)?;
    let seen: Vec<(String, Value)> = args["rows"].as_array().into_iter().flatten().map(|r| (s(r, "status"), r["change"].clone())).collect();
    let (today, lang) = (w.today.clone(), w.lang.clone());
    let was = w.now.clone();
    let ctx = Ctx::new(&was, &today, &lang, &s(args, "change_date"))?;
    check(&ctx, &what, &mut rows)?;
    for ((r, (old, change)), sent) in rows.iter().zip(&seen).zip(args["rows"].as_array().into_iter().flatten()) {
        // Turned on by the person as they saw it. Anything new about the row has to be seen first.
        if sent["on"] != json!(true) || old.is_empty() || old == "who" {
            continue;
        }
        let moved = r.change.map_or(Value::Null, |(from, to, kind, n)| json!({ "from": from, "to": to, "kind": kind, "shares": n }));
        if r.bad.is_empty() && (*old != r.status || *change != moved) && (what == "members" || r.status == "same") {
            return Err(user("error.import_changed"));
        }
    }
    for (r, sent) in rows.iter_mut().zip(args["rows"].as_array().into_iter().flatten()) {
        if let Some(on) = sent["on"].as_bool() {
            r.on = Some(on);
        }
    }
    put(w, &ctx, &what, &rows)
}

/// Saves the rows that are on. The rest of the answer is counted after the deposits were linked.
pub fn put(w: &mut Work, ctx: &Ctx, what: &str, rows: &[Row]) -> Rpc {
    let on: Vec<&Row> = rows.iter().filter(|r| r.on != Some(false)).collect();
    if on.is_empty() {
        return Err(user("error.nothing"));
    }
    if on.iter().any(|r| r.to_fix()) {
        return Err(user("error.unread"));
    }
    let digits = ctx.digits();
    let batch = crate::store::batch();
    let money = |r: &Row, key: &str| parse::money(r.cell(key), digits).unwrap_or(0);
    let (mut added, mut updated, mut ids) = (0, 0, vec![]);
    let mut n = on.len();
    match what {
        "deposits" => {
            for r in &on {
                let id = take(&mut w.now.next.deposits);
                let d = Deposit { id, date: r.cell("date").into(), time: r.cell("time").into(), name: r.cell("payer").into(), amount: money(r, "in"), memo: clip(r.cell("memo"), coop::NOTE_MAX), batch: batch.clone(), ver: 1, ..Deposit::default() };
                w.now.deposits.insert(id, d);
                ids.push(id);
            }
            w.log("import_deposits", None, json!({ "n": n }), None, None, false);
        }
        "refunds" => {
            for r in &on {
                let id = take(&mut w.now.next.refunds);
                let paid = money(r, "paid");
                let member = r.member.ok_or_else(|| user("error.unread"))?;
                w.now.refunds.insert(id, Refund { id, member, date: r.cell("date").into(), paid, closed: paid, note: r.cell("note").into(), batch: batch.clone(), sample: false, ver: 1 });
                ids.push(id);
            }
            w.log("import_refunds", None, json!({ "n": n }), None, None, false);
        }
        _ => {
            // Numbers in the table are taken before free ones are given out.
            let mut top = on.iter().filter_map(|r| r.cell("no").parse::<u64>().ok()).filter(|n| *n < 1_000_000_000_000).max().unwrap_or(0);
            top = top.max(w.now.free_no().parse::<u64>().unwrap_or(1) - 1);
            for r in &on {
                let mut r = (*r).clone();
                let known = r.member.is_some();
                let p = read_person(&mut r, ctx, known);
                if let Some(id) = r.member {
                    let fields = |m: &Member| json!({ "name": m.name, "no": m.no, "phone4": m.phone4, "aliases": m.aliases.join(", "), "note": m.note });
                    let old = fields(&w.now.members[&id]);
                    let joined = acts::joined_of(&w.now, id).map(|c| c.date.clone());
                    let before: HashSet<i64> = w.now.changes.keys().copied().collect();
                    put_person(&mut w.now, id, &p, &ctx.change_date, ctx.today);
                    let m = w.now.members[&id].clone();
                    let (mut b, mut a) = differing(old, fields(&m));
                    if let (Some(b), Some(a), Some(new)) = (&mut b, &mut a, p.joined.filter(|j| Some(j) != joined.as_ref())) {
                        b["joined"] = json!(joined);
                        a["joined"] = json!(new);
                    }
                    if a != Some(json!({})) {
                        w.log("member_edit", Some(id), json!({ "name": m.name }), b, a, m.sample);
                    }
                    let new: Vec<Change> = w.now.changes.values().filter(|c| !before.contains(&c.id)).cloned().collect();
                    for c in new {
                        let act = ["change_join", "change_add", "change_reduce", "change_leave"][c.kind as usize];
                        w.log(act, Some(id), json!({ "name": m.name, "shares": c.shares, "kind": c.kind.name() }), None, Some(json!({ "date": c.date, "shares": c.shares })), m.sample);
                    }
                    updated += usize::from(r.status != "unchanged");
                    ids.push(id);
                    continue;
                }
                let id = take(&mut w.now.next.members);
                let no = if p.no.is_empty() {
                    top += 1;
                    top.to_string()
                } else {
                    p.no
                };
                w.now.members.insert(id, Member { id, no, name: p.name, phone4: p.phone4, aliases: p.aliases, due: None, note: p.note, sample: false, ver: 1 });
                let mut put = |date: Option<String>, kind: Kind, shares: i64| {
                    if let Some(date) = date {
                        let c = Change { id: take(&mut w.now.next.changes), member: id, date, kind, shares, sample: false, ver: 1 };
                        w.now.changes.insert(c.id, c);
                    }
                };
                put(p.joined, Kind::Join, p.shares.unwrap_or(0));
                put(p.left, Kind::Leave, 0);
                added += 1;
                ids.push(id);
            }
            n = added + updated;
            w.log("import_members", None, json!({ "n": n }), None, None, false);
        }
    }
    w.settle();
    let state = |s: &str| if what == "deposits" { ids.iter().filter(|id| w.now.deposits[id].state() == s).count() } else { 0 };
    Ok(json!({ "n": n, "ok": state("ok"), "held": state("held"), "added": added, "updated": updated, "ids": ids }))
}
