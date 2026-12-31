//! A bank's list of transactions: which column is what, what each row says, and which rows are already here.
use crate::money::MOST;
use crate::store::{self, Project, bad, clip, date, given, int, refuse, refuse_at, text, won};
use crate::table::{self, LINES, Row, Sheet};
use crate::undo::{Keep, new_id};
use chrono::{Datelike, NaiveDate};
use plugin_kit::Env;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

pub const ROLES: [&str; 9] = ["date", "time", "memo", "party", "in", "out", "amount", "side", "balance"];
const SHOWN: usize = 8;
const BAD_SHOWN: usize = 50;
pub const MEMO: usize = 300;

// ---------- columns ----------

/// The words of a title without what differs from bank to bank.
fn word(title: &str) -> String {
    title.to_lowercase().replace("(원)", "").chars().filter(|c| c.is_alphanumeric()).collect()
}

fn role(title: &str) -> &'static str {
    let w = word(title);
    let has = |any: &[&str]| any.iter().any(|x| w.contains(x));
    if w.is_empty() || w.chars().count() > 20 {
        ""
    } else if has(&["잔액", "balance"]) {
        "balance"
    } else if has(&["계좌번호", "은행", "취급점", "거래점", "지점"]) {
        ""
    } else if has(&["입출금액"]) {
        "amount"
    } else if has(&["입출", "구분", "입금출금"]) {
        "side"
    } else if has(&["입금인", "입금자", "보낸분", "받는분", "받은분", "의뢰", "수취", "상대", "거래처", "예금주", "성명"]) {
        "party"
    } else if has(&["입금", "맡기신", "받은금액", "deposit", "credit"]) {
        "in"
    } else if has(&["출금", "찾으신", "보낸금액", "지급금액", "지급액", "withdraw", "debit"]) {
        "out"
    } else if has(&["금액", "amount"]) {
        "amount"
    } else if has(&["거래일", "일자", "날짜", "일시", "date"]) {
        "date"
    } else if has(&["시각", "시간", "time"]) {
        "time"
    } else if has(&["적요", "내용", "기재", "비고", "메모", "description", "memo"]) {
        "memo"
    } else {
        ""
    }
}

fn roles_of(titles: &[String]) -> Vec<&'static str> {
    let mut out: Vec<&str> = titles.iter().map(|t| role(t)).collect();
    // The first column of each kind counts, but 적요 before 거래내용 or 메모.
    for r in ROLES {
        let same: Vec<usize> = (0..out.len()).filter(|n| out[*n] == r).collect();
        let keep = same.iter().find(|n| titles[**n].contains("적요")).or(same.first()).copied();
        for n in same {
            if Some(n) != keep {
                out[n] = "";
            }
        }
    }
    if out.contains(&"in") && out.contains(&"out") {
        for r in out.iter_mut().filter(|r| matches!(**r, "amount" | "side")) {
            *r = "";
        }
    }
    out
}

/// The first of the first 30 rows that names three columns of a bank.
fn header(rows: &[Row]) -> Option<usize> {
    rows.iter().take(30).position(|r| roles_of(&r.cells).iter().filter(|x| !x.is_empty()).count() >= 3)
}

fn header_key(titles: &[String]) -> String {
    clip(&titles.iter().map(|t| word(t)).collect::<Vec<_>>().join("|"), 1000)
}

// ---------- one cell ----------

/// A day without its year has none.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Day {
    pub year: Option<i32>,
    pub month: u32,
    pub day: u32,
}

/// The digits of a text in runs, each with what stands before it.
pub fn runs(t: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut between = String::new();
    for ch in t.chars() {
        if ch.is_ascii_digit() {
            if !between.is_empty() || out.is_empty() {
                out.push((std::mem::take(&mut between).trim().to_string(), String::new()));
            }
            if let Some(last) = out.last_mut() {
                last.1.push(ch);
            }
        } else {
            between.push(ch);
        }
    }
    out
}

pub fn time_of(t: &str) -> Option<String> {
    let found = runs(t);
    let whole = |n: usize| found.get(n).map(|r| r.1.as_str());
    let parts: Vec<&str> = match (found.len(), whole(0)?.len()) {
        (1, 6) => vec![&whole(0)?[..2], &whole(0)?[2..4], &whole(0)?[4..]],
        (1, 4) => vec![&whole(0)?[..2], &whole(0)?[2..]],
        (2 | 3, 1 | 2) => found.iter().map(|r| r.1.as_str()).collect(),
        _ => return None,
    };
    let n: Vec<u32> = parts.iter().filter(|p| p.len() <= 2).filter_map(|p| p.parse().ok()).collect();
    let late = t.contains("오후") && n.first().is_some_and(|h| *h < 12);
    let ok = n.len() == parts.len() && n[0] < 24 && n[1..].iter().all(|x| *x < 60);
    ok.then(|| std::iter::once(n[0] + if late { 12 } else { 0 }).chain(n[1..].iter().copied()).map(|x| format!("{x:02}")).collect::<Vec<_>>().join(":"))
}

/// A date, and the time when one is written behind it.
pub fn day_of(t: &str) -> Option<(Day, Option<String>)> {
    let t = t.trim();
    let found = runs(t);
    let first = found.first().filter(|r| r.0.is_empty())?;
    let n = |at: usize| found.get(at).and_then(|r| r.1.parse::<u32>().ok());
    let short = |at: usize| found.get(at).is_some_and(|r| r.1.len() <= 2);
    let joined = |at: usize| found.get(at).is_some_and(|r| matches!(r.0.as_str(), "." | "-" | "/" | "년" | "월"));
    // Behind the first `used` runs only a time may follow.
    let behind = |used: usize| {
        let from = found.iter().skip(used).map(|r| r.1.as_str()).collect::<Vec<_>>();
        if from.is_empty() { Some(None) } else { time_of(&format!("{}{}", if t.contains("오후") { "오후 " } else { "" }, from.join(":"))).map(Some) }
    };
    let cut = |a: usize, b: usize| first.1.get(a..b).and_then(|x| x.parse::<u32>().ok());
    let (year, month, day, time) = match first.1.len() {
        8 => (Some(cut(0, 4)?), cut(4, 6)?, cut(6, 8)?, behind(1)?),
        12 | 14 if found.len() == 1 => (Some(cut(0, 4)?), cut(4, 6)?, cut(6, 8)?, Some(time_of(&first.1[8..])?)),
        4 if joined(1) && joined(2) && short(1) && short(2) => (Some(n(0)?), n(1)?, n(2)?, behind(3)?),
        2 if joined(1) && joined(2) && short(1) && short(2) => (Some(2000 + n(0)?), n(1)?, n(2)?, behind(3)?),
        1 | 2 if joined(1) && short(1) && !joined(2) => (None, n(0)?, n(1)?, behind(2)?),
        _ => return None,
    };
    // 29 February is a day of some years, so without a year it passes here and is looked at again with one.
    let year = year.map(|y| y as i32);
    let real = NaiveDate::from_ymd_opt(year.unwrap_or(2024), month, day).is_some();
    (real && year.is_none_or(|y| (1990..=2100).contains(&y))).then_some((Day { year, month, day }, time))
}

/// The year in which a day without one lies in the project, else the project's year.
fn year_for(d: Day, p: &Project) -> i32 {
    let (start, end) = (p.start.as_deref().and_then(store::day), p.end.as_deref().and_then(store::day));
    let years = start.or(end).zip(end.or(start)).map(|(a, b)| a.year()..=b.year());
    let inside = |y: &i32| NaiveDate::from_ymd_opt(*y, d.month, d.day).is_some_and(|x| start.is_none_or(|s| x >= s) && end.is_none_or(|e| x <= e));
    years.and_then(|mut ys| ys.find(inside)).or(p.year.map(|y| y as i32)).unwrap_or_else(|| store::today().year())
}

/// Whole won with its sign. Err when it is no whole number.
pub fn amount_of(t: &str) -> Result<i64, ()> {
    let plain: String = t.chars().filter(|c| !c.is_whitespace() && !matches!(c, ',' | '원' | '₩' | '￦')).collect();
    if plain.is_empty() || plain == "-" {
        return Ok(0);
    }
    let (minus, digits) = if let Some(inner) = plain.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        (true, inner)
    } else if let Some(rest) = plain.strip_prefix(['-', '−', '△', '▲']) {
        (true, rest)
    } else {
        (false, plain.strip_prefix('+').unwrap_or(&plain))
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(());
    }
    let n: i64 = digits.parse().map_err(|_| ())?;
    if n > MOST { Err(()) } else { Ok(if minus { -n } else { n }) }
}

// ---------- rows ----------

#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub date: String,
    pub time: String,
    pub memo: String,
    pub party: String,
    pub money_in: i64,
    pub money_out: i64,
    pub balance: Option<i64>,
}

type Key = (String, String, i64, i64, Option<i64>, String);

impl Read {
    fn key(&self) -> Key {
        (self.date.clone(), self.time.clone(), self.money_in, self.money_out, self.balance, self.memo.clone())
    }
}

struct Columns<'a> {
    roles: &'a [String],
}

impl Columns<'_> {
    fn has(&self, role: &str) -> bool {
        self.roles.iter().any(|r| r == role)
    }

    fn enough(&self) -> bool {
        self.has("date") && (self.has("in") || self.has("out") || self.has("amount"))
    }

    fn cell<'r>(&self, row: &'r Row, role: &str) -> &'r str {
        self.roles.iter().position(|r| r == role).and_then(|n| row.cells.get(n)).map_or("", String::as_str)
    }

    /// What came in and what went out.
    fn moved(&self, row: &Row) -> Result<(i64, i64), &'static str> {
        let read = |role: &str| amount_of(self.cell(row, role)).map_err(|()| "bad.amount");
        let (mut money_in, mut money_out) = (0, 0);
        // Money with a minus went the other way.
        let mut put = |n: i64, out: bool| if (n > 0) == out { money_out += n.abs() } else { money_in += n.abs() };
        if self.has("in") || self.has("out") {
            put(read("in")?, false);
            put(read("out")?, true);
        } else {
            let n = read("amount")?;
            let side = self.cell(row, "side");
            let says = |any: &[&str], sign: &str| side == sign || any.iter().any(|x| side.to_lowercase().contains(x));
            let (said_in, said_out) = (says(&["입", "받", "credit"], "+"), says(&["출", "지급", "보낸", "debit"], "-"));
            match (self.has("side"), said_in, said_out) {
                (true, true, false) => put(n, false),
                (true, false, true) => put(n.abs(), true),
                (true, ..) if n > 0 => return Err("bad.amount"),
                _ => put(n, false),
            }
        }
        match (money_in > 0, money_out > 0) {
            (true, true) => Err("bad.both"),
            (false, false) => Err("bad.neither"),
            _ if money_in.max(money_out) > MOST => Err("bad.amount"),
            _ => Ok((money_in, money_out)),
        }
    }

    fn row(&self, row: &Row, p: &Project, year_set: &mut Option<i32>) -> Result<Read, &'static str> {
        let (d, behind) = day_of(self.cell(row, "date")).ok_or("bad.date")?;
        let year = d.year.unwrap_or_else(|| year_for(d, p));
        let day = NaiveDate::from_ymd_opt(year, d.month, d.day).ok_or("bad.date")?;
        let (money_in, money_out) = self.moved(row)?;
        let balance = match self.cell(row, "balance") {
            "" | "-" => None,
            t => Some(amount_of(t).map_err(|()| "bad.amount")?),
        };
        if d.year.is_none() {
            year_set.get_or_insert(year);
        }
        Ok(Read {
            date: day.to_string(),
            time: time_of(self.cell(row, "time")).or(behind).unwrap_or_default(),
            memo: clip(self.cell(row, "memo"), MEMO),
            party: clip(self.cell(row, "party"), 200),
            money_in,
            money_out,
            balance,
        })
    }
}

/// How many balances follow from the one before.
fn follows<'a>(rows: impl Iterator<Item = &'a Read>) -> usize {
    let mut before: Option<i64> = None;
    rows.filter(|r| {
        let ok = before.zip(r.balance).is_some_and(|(b, now)| b + r.money_in - r.money_out == now);
        before = r.balance;
        ok
    })
    .count()
}

/// Oldest first. A bank lists either way, and the balances tell which.
fn in_order(mut rows: Vec<Read>) -> Vec<Read> {
    let (down, up) = (follows(rows.iter()), follows(rows.iter().rev()));
    if up > down {
        rows.reverse();
    } else if up == down {
        rows.sort_by(|a, b| (&a.date, &a.time).cmp(&(&b.date, &b.time)));
    }
    rows
}

struct Reading {
    sheets: Vec<String>,
    sheet: Sheet,
    header: Option<usize>,
    titles: Vec<String>,
    roles: Vec<String>,
    enough: bool,
    new: Vec<Read>,
    same: usize,
    bad: Vec<(usize, &'static str, String)>,
    year_set: Option<i32>,
}

/// The account of the arguments, else the organisation's own. Belongs to the project.
fn account(c: &Connection, p: &Project, a: &Value) -> Out<i64> {
    match given(a, "account") {
        None => db::one(c, "SELECT id FROM accounts WHERE project = ?1 AND kind = 'own'", [p.id], |r| r.get(0))?.ok_or_else(store::gone),
        Some(v) => {
            let id = v.as_i64().ok_or_else(|| bad("account"))?;
            db::one(c, "SELECT id FROM accounts WHERE id = ?1 AND project = ?2", [id, p.id], |r| r.get(0))?.ok_or_else(store::gone)
        }
    }
}

fn reading(c: &Connection, env: &Env, a: &Value, p: &Project, account: i64) -> Out<Reading> {
    let (sheets, sheet) = table::pick(table::open(&a["file"], &env.data)?, a["sheet"].as_str(), |s| header(&s.rows).is_some())?;
    let head = match a["header"].as_i64() {
        Some(n) => usize::try_from(n).ok().filter(|n| *n < sheet.rows.len()),
        None => header(&sheet.rows),
    };
    let wide = sheet.rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    let mut titles = head.map(|n| sheet.rows[n].cells.clone()).unwrap_or_default();
    titles.resize(wide, String::new());

    let kept: Option<Vec<String>> = db::one(c, "SELECT roles FROM bank_columns WHERE header = ?1", [header_key(&titles)], |r| r.get::<_, String>(0))?
        .filter(|_| head.is_some())
        .and_then(|x| plugin_kit::serde_json::from_str(&x).ok());
    let sent: Option<Vec<String>> = a["roles"].as_array().map(|r| r.iter().map(|x| x.as_str().unwrap_or_default().to_string()).collect());
    let mut roles = sent.or(kept).unwrap_or_else(|| roles_of(&titles).into_iter().map(String::from).collect());
    roles.resize(wide, String::new());
    for n in 0..roles.len() {
        if !ROLES.contains(&roles[n].as_str()) || roles[..n].contains(&roles[n]) {
            roles[n].clear();
        }
    }

    let columns = Columns { roles: &roles };
    let enough = columns.enough();
    let (mut found, mut bad, mut year_set) = (vec![], vec![], None);
    if enough {
        let rows = &sheet.rows[head.map_or(0, |n| n + 1)..];
        if rows.len() > LINES {
            return Err(user("error.too_many"));
        }
        // A bank repeats its titles on every page.
        for r in rows.iter().filter(|r| head.is_none_or(|h| sheet.rows[h].cells != r.cells)) {
            match columns.row(r, p, &mut year_set) {
                Ok(x) => found.push(x),
                Err(why) => bad.push((r.at + 1, why, clip(&r.cells.iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · "), 80))),
            }
        }
    }
    let total = found.len();
    // Two equal rows in one file are two transactions; those already here are taken off by number.
    let mut here: HashMap<Key, usize> = HashMap::new();
    let key = |r: &plugin_kit::rusqlite::Row| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?));
    for k in db::all(c, "SELECT date, time, money_in, money_out, balance, memo FROM lines WHERE account = ?1", [account], key)? {
        *here.entry(k).or_default() += 1;
    }
    let new: Vec<Read> = in_order(found)
        .into_iter()
        .filter(|r| match here.get_mut(&r.key()) {
            Some(n) if *n > 0 => {
                *n -= 1;
                false
            }
            _ => true,
        })
        .collect();
    Ok(Reading { sheets, header: head, titles, same: total - new.len(), roles, enough, new, bad, year_set, sheet })
}

pub fn read(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let p = store::project(c, int(a, "project")?)?;
    let r = reading(c, env, a, &p, account(c, &p, a)?)?;
    let shown = SHOWN.max(r.header.map_or(0, |h| h + 3));
    let head: Vec<&Vec<String>> = r.sheet.rows.iter().take(shown).map(|x| &x.cells).collect();
    let bad: Vec<Value> = r.bad.iter().take(BAD_SHOWN).map(|(row, why, text)| json!({ "row": row, "why": why, "text": text })).collect();
    Ok(json!({ "ok": true, "sheets": r.sheets, "sheet": r.sheet.name, "header": r.header.map_or(-1, |h| h as i64), "head": head, "titles": r.titles, "roles": r.roles,
        "new": r.new.len(), "same": r.same, "bad": bad, "bad_n": r.bad.len(), "year_set": r.year_set }))
}

pub fn save(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let p = store::project(c, int(a, "project")?)?;
    let account = account(c, &p, a)?;
    let r = reading(c, env, a, &p, account)?;
    if !r.enough {
        return Err(refuse_at("roles", "error.need_columns", json!({})));
    }
    let mut keep = Keep::new(c, Some(p.id));
    let ids = insert(c, &mut keep, &p, account, &r.new)?;
    if r.header.is_some() {
        let put = "INSERT INTO bank_columns (header, roles) VALUES (?1, ?2) ON CONFLICT (header) DO UPDATE SET roles = excluded.roles";
        c.execute(put, (header_key(&r.titles), json!(r.roles).to_string()))?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "added": ids.len(), "same": r.same, "bad": r.bad.len(), "undo": keep.done()? }))
}

fn insert(c: &Connection, keep: &mut Keep, p: &Project, account: i64, rows: &[Read]) -> Out<Vec<i64>> {
    let first = new_id(c, "lines")?;
    let seq = db::count(c, "SELECT coalesce(max(seq), 0) FROM lines WHERE account = ?1", [account])?;
    let mut put = c.prepare_cached("INSERT INTO lines (id, account, date, time, memo, party, money_in, money_out, balance, seq, guess) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)")?;
    let mut ids = vec![];
    for (n, r) in rows.iter().enumerate() {
        let id = first + n as i64;
        let guess = guess(&format!("{} {}", r.memo, r.party), r.money_in, r.money_out, p.grant).map(|g| g.to_string());
        put.execute((id, account, &r.date, &r.time, &r.memo, &r.party, r.money_in, r.money_out, r.balance, seq + 1 + n as i64, guess))?;
        keep.added("lines", id);
        ids.push(id);
    }
    if p.escrow {
        guess_moves(c, p.id)?;
    }
    Ok(ids)
}

pub fn add(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let p = store::project(c, int(a, "project")?)?;
    let account = account(c, &p, a)?;
    let amount = won(&a["amount"], "amount")?;
    if amount == 0 {
        return Err(refuse_at("amount", "error.no_amount", json!({})));
    }
    let out = match a["side"].as_str() {
        Some("in") => false,
        Some("out") => true,
        _ => return Err(bad("side")),
    };
    let row = Read {
        date: date(a, "date")?,
        time: String::new(),
        memo: text(a, "memo", MEMO)?.unwrap_or_default(),
        party: text(a, "party", 200)?.unwrap_or_default(),
        money_in: if out { 0 } else { amount },
        money_out: if out { amount } else { 0 },
        balance: given(a, "balance").map(balance).transpose()?,
    };
    let mut keep = Keep::new(c, Some(p.id));
    let ids = insert(c, &mut keep, &p, account, &[row])?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "key": ids[0].to_string(), "undo": keep.done()? }))
}

/// A balance may be below zero.
fn balance(v: &Value) -> Out<i64> {
    v.as_i64().filter(|n| n.abs() <= MOST).ok_or_else(|| refuse_at("balance", "error.amount", json!({})))
}

pub fn set_balance(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let id = int(a, "id")?;
    let project = db::one(c, "SELECT project FROM accounts WHERE id = ?1", [id], |r| r.get::<_, i64>(0))?.ok_or_else(store::gone)?;
    let typed = given(a, "balance").map(balance).transpose()?;
    let on = if typed.is_some() && !s(a, "date").is_empty() { Some(date(a, "date")?) } else { None };
    let n = c.execute("UPDATE accounts SET balance = ?1, balance_date = ?2, rev = rev + 1 WHERE id = ?3 AND rev = ?4", (typed, on, id, a["rev"].as_i64()))?;
    if n == 0 {
        let book = store::Book::load(c, project)?;
        return Err(store::conflict(crate::project::accounts(&book).into_iter().find(|x| x["id"] == id).unwrap_or(Value::Null)));
    }
    db::bump(c)?;
    Ok(json!({ "ok": true }))
}

// ---------- what a line may be ----------

/// The kinds a line can have, by which way the money went.
pub fn fits(kind: &str, money_in: bool) -> bool {
    match kind {
        "none" | "interest" | "move" | "unrelated" => true,
        "grant" | "own" | "refund" | "vat" | "income" => money_in,
        "spend" | "giveback" => !money_in,
        _ => false,
    }
}

pub fn is_kind(kind: &str) -> bool {
    fits(kind, true) || fits(kind, false)
}

/// A suggestion by the words of a line and its amount. Spendings are left to the person and the model.
pub fn guess(words: &str, money_in: i64, money_out: i64, grant: [i64; 3]) -> Option<Value> {
    let find = |any: &[&'static str]| any.iter().find(|w| words.contains(**w)).copied();
    let by_word = |kind: &str, w: &str| Some(json!({ "kind": kind, "by": "rule", "why": "why.word", "word": w }));
    let by_amount = |kind: &str| Some(json!({ "kind": kind, "by": "rule", "why": "why.amount" }));
    let given_back = find(&["반납", "반환"]);
    if money_out > 0 {
        return if let Some(w) = find(&["이자"]).filter(|_| words.contains('세')) { by_word("interest", w) } else { by_word("giveback", given_back?) };
    }
    if let Some(w) = find(&["부가세", "부가가치세", "세무서"]).filter(|_| words.contains("환급")) {
        return by_word("vat", w);
    }
    // Before the grant and the own share: `보조금 이자` is not more grant.
    if let Some(w) = find(&["결산이자", "이자"]) {
        return by_word("interest", w);
    }
    if let Some(w) = find(&["보조금", "교부"]).filter(|_| given_back.is_none()) {
        return by_word("grant", w);
    }
    if [grant[0], grant[1], grant[0] + grant[1]].iter().any(|g| *g > 0 && *g == money_in) {
        return by_amount("grant");
    }
    if let Some(w) = find(&["자부담"]) {
        return by_word("own", w);
    }
    if grant[2] > 0 && grant[2] == money_in {
        return by_amount("own");
    }
    [("refund", &["취소", "환불", "환급"][..]), ("income", &["수강료", "참가비", "판매"])]
        .iter()
        .find_map(|(kind, any)| find(any).and_then(|w| by_word(kind, w)))
}

/// The same amount leaving one account and reaching the other on the same day.
fn guess_moves(c: &Connection, project: i64) -> Out<()> {
    let guess = json!({ "kind": "move", "by": "rule", "why": "why.move" }).to_string();
    let sql = "UPDATE lines SET guess = ?2 WHERE kind = 'none' AND guess IS NULL AND account IN (SELECT id FROM accounts WHERE project = ?1)
        AND EXISTS (SELECT 1 FROM lines o WHERE o.account IN (SELECT id FROM accounts WHERE project = ?1) AND o.account <> lines.account
            AND o.date = lines.date AND o.money_in = lines.money_out AND o.money_out = lines.money_in AND o.kind IN ('none', 'move'))";
    c.execute(sql, (project, guess))?;
    Ok(())
}

/// A sample line is told what it looks like in any language.
pub fn refund_guess(memo: &str) -> Value {
    guess(memo, 1, 0, [0; 3]).filter(|g| g["kind"] == "refund").unwrap_or_else(|| json!({ "kind": "refund", "by": "rule", "why": "why.word", "word": memo }))
}

/// Says no when a kind does not fit the way the money went.
pub fn must_fit(kind: &str, money_in: bool) -> Out<()> {
    if fits(kind, money_in) { Ok(()) } else { Err(refuse("error.wrong_side", json!({}))) }
}
