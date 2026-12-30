//! What is kept, and the rules of the register. A cooperative is small, so everything is read at once and worked out in memory.
use crate::db;
use crate::rpc::{Out, user};
use rusqlite::{Connection, Row as Line};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

pub const NAME_MAX: usize = 60;
pub const NO_MAX: usize = 20;
pub const NOTE_MAX: usize = 500;
pub const ALIASES_MAX: usize = 10;
pub const SHARES_TOP: i64 = 1_000_000;
pub const CURRENCIES: [&str; 6] = ["KRW", "USD", "JPY", "CNY", "EUR", "BRL"];

#[derive(Clone, Debug, PartialEq, Hash, Serialize, Deserialize)]
pub struct Setup {
    pub kind: String,
    pub unit: i64,
    pub currency: String,
    /// Set by the sample, so it goes away with it.
    #[serde(default)]
    pub sample: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Hash, Serialize, Deserialize)]
pub struct Member {
    pub id: i64,
    pub no: String,
    pub name: String,
    pub phone4: String,
    pub aliases: Vec<String>,
    pub due: Option<String>,
    pub note: String,
    pub sample: bool,
    pub ver: i64,
}

/// In the order they count on one day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Join,
    Add,
    Reduce,
    Leave,
}

impl Kind {
    pub fn of(s: &str) -> Option<Self> {
        Some(match s {
            "join" => Kind::Join,
            "add" => Kind::Add,
            "reduce" => Kind::Reduce,
            "leave" => Kind::Leave,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        ["join", "add", "reduce", "leave"][self as usize]
    }
}

#[derive(Clone, Debug, PartialEq, Hash, Serialize, Deserialize)]
pub struct Change {
    pub id: i64,
    pub member: i64,
    pub date: String,
    pub kind: Kind,
    pub shares: i64,
    pub sample: bool,
    pub ver: i64,
}

#[derive(Clone, Debug, PartialEq, Hash, Serialize, Deserialize)]
pub struct Part {
    pub kind: String,
    pub member: Option<i64>,
    pub amount: i64,
    pub note: String,
}

/// A payer name that linking a deposit added to the member's other names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Learned {
    pub member: i64,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Deposit {
    pub id: i64,
    pub date: String,
    pub time: String,
    pub name: String,
    pub amount: i64,
    pub memo: String,
    /// `auto` or `person`. None: on hold, no parts.
    pub by: Option<String>,
    pub returned: bool,
    pub returned_from: Option<i64>,
    /// Goes from the member again when the link is taken back.
    pub learned: Option<Learned>,
    pub hint: Option<Value>,
    pub batch: String,
    pub sample: bool,
    pub ver: i64,
    pub parts: Vec<Part>,
}

impl Deposit {
    pub fn held(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn auto(&self) -> bool {
        self.by.as_deref() == Some("auto")
    }

    pub fn state(&self) -> &'static str {
        if self.held() {
            "held"
        } else if self.parts.iter().any(|p| p.kind == "share") {
            "ok"
        } else {
            "out"
        }
    }

    /// Back on hold, with nothing decided.
    pub fn free(&mut self) {
        self.by = None;
        self.parts.clear();
    }

    pub fn first_member(&self) -> Option<i64> {
        self.parts.iter().filter(|p| p.kind == "share").chain(&self.parts).find_map(|p| p.member)
    }
}

#[derive(Clone, Debug, PartialEq, Hash, Serialize, Deserialize)]
pub struct Refund {
    pub id: i64,
    pub member: i64,
    pub date: String,
    pub paid: i64,
    pub closed: i64,
    pub note: String,
    pub batch: String,
    pub sample: bool,
    pub ver: i64,
}

#[derive(Clone, Debug, PartialEq, Hash, Serialize, Deserialize)]
pub struct Fee {
    pub id: i64,
    pub member: i64,
    pub date: String,
    pub kind: String,
    pub amount: i64,
    pub note: String,
    pub sample: bool,
    pub ver: i64,
}

/// A record of one table. `core` leaves out what no person decided: the version, the model's hint and links made by themselves.
pub trait Record: Clone + PartialEq + Serialize + DeserializeOwned {
    fn core(&self) -> Self;
    fn ver(&mut self) -> &mut i64;

    /// As it is put back by an undo: a link made by itself is looked for again.
    fn kept(&self) -> Self {
        self.clone()
    }

    fn same(&self, other: &Self) -> bool {
        self == other || self.core() == other.core()
    }
}

macro_rules! record {
    ($t:ty) => {
        impl Record for $t {
            fn core(&self) -> Self {
                Self { ver: 0, ..self.clone() }
            }
            fn ver(&mut self) -> &mut i64 {
                &mut self.ver
            }
        }
    };
}
record!(Member);
record!(Change);
record!(Refund);
record!(Fee);
impl Record for Deposit {
    fn core(&self) -> Self {
        let mut d = Deposit { ver: 0, hint: None, ..self.clone() };
        if d.auto() {
            d.free();
        }
        d
    }
    fn kept(&self) -> Self {
        Deposit { ver: self.ver, hint: self.hint.clone(), ..self.core() }
    }
    fn ver(&mut self) -> &mut i64 {
        &mut self.ver
    }
}

pub type Table<T> = BTreeMap<i64, T>;

/// Ids are never used twice: a screen or an undo may still hold the id of something deleted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Next {
    pub members: i64,
    pub changes: i64,
    pub deposits: i64,
    pub refunds: i64,
    pub fees: i64,
    pub undo: i64,
}

pub fn take(n: &mut i64) -> i64 {
    *n += 1;
    *n - 1
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data {
    pub setup: Option<Setup>,
    /// The person's own setup while the sample's is in use.
    pub own_setup: Option<Setup>,
    pub members: Table<Member>,
    pub changes: Table<Change>,
    pub deposits: Table<Deposit>,
    pub refunds: Table<Refund>,
    pub fees: Table<Fee>,
    pub next: Next,
}

fn table<T>(c: &Connection, sql: &str, f: impl Fn(&Line<'_>) -> rusqlite::Result<(i64, T)>) -> rusqlite::Result<Table<T>> {
    Ok(db::all(c, sql, [], f)?.into_iter().collect())
}

impl Data {
    pub fn load(c: &Connection) -> Out<Data> {
        let kept = |key: &str| db::setting(c, key);
        let mut d = Data {
            setup: serde_json::from_value(kept("setup")?).ok(),
            own_setup: serde_json::from_value(kept("own_setup")?).ok(),
            next: serde_json::from_value(kept("next")?).unwrap_or_default(),
            members: table(c, "SELECT id, no, name, phone4, aliases, due, note, sample, ver FROM members", |r| {
                let aliases: String = r.get(4)?;
                let id = r.get(0)?;
                Ok((id, Member { id, no: r.get(1)?, name: r.get(2)?, phone4: r.get(3)?, aliases: serde_json::from_str(&aliases).unwrap_or_default(), due: r.get(5)?, note: r.get(6)?, sample: r.get(7)?, ver: r.get(8)? }))
            })?,
            changes: table(c, "SELECT id, member_id, date, kind, shares, sample, ver FROM changes", |r| {
                let kind: String = r.get(3)?;
                let id = r.get(0)?;
                Ok((id, Change { id, member: r.get(1)?, date: r.get(2)?, kind: Kind::of(&kind).unwrap_or(Kind::Add), shares: r.get(4)?, sample: r.get(5)?, ver: r.get(6)? }))
            })?,
            deposits: table(c, "SELECT id, date, time, name, amount, memo, by, returned, returned_from, hint, batch, sample, ver, learned FROM deposits", |r| {
                let (hint, learned): (Option<String>, Option<String>) = (r.get(9)?, r.get(13)?);
                let id = r.get(0)?;
                let hint = hint.and_then(|h| serde_json::from_str(&h).ok());
                Ok((id, Deposit { id, date: r.get(1)?, time: r.get(2)?, name: r.get(3)?, amount: r.get(4)?, memo: r.get(5)?, by: r.get(6)?, returned: r.get(7)?, returned_from: r.get(8)?, learned: learned.and_then(|l| serde_json::from_str(&l).ok()), hint, batch: r.get(10)?, sample: r.get(11)?, ver: r.get(12)?, parts: vec![] }))
            })?,
            refunds: table(c, "SELECT id, member_id, date, paid, closed, note, batch, sample, ver FROM refunds", |r| {
                let id = r.get(0)?;
                Ok((id, Refund { id, member: r.get(1)?, date: r.get(2)?, paid: r.get(3)?, closed: r.get(4)?, note: r.get(5)?, batch: r.get(6)?, sample: r.get(7)?, ver: r.get(8)? }))
            })?,
            fees: table(c, "SELECT id, member_id, date, kind, amount, note, sample, ver FROM fees", |r| {
                let id = r.get(0)?;
                Ok((id, Fee { id, member: r.get(1)?, date: r.get(2)?, kind: r.get(3)?, amount: r.get(4)?, note: r.get(5)?, sample: r.get(6)?, ver: r.get(7)? }))
            })?,
        };
        let parts = db::all(c, "SELECT deposit_id, kind, member_id, amount, note FROM parts ORDER BY id", [], |r| {
            Ok((r.get::<_, i64>(0)?, Part { kind: r.get(1)?, member: r.get(2)?, amount: r.get(3)?, note: r.get(4)? }))
        })?;
        for (id, part) in parts {
            if let Some(dep) = d.deposits.get_mut(&id) {
                dep.parts.push(part);
            }
        }
        d.next = d.free_ids();
        Ok(d)
    }

    fn free_ids(&self) -> Next {
        let top = |last: Option<&i64>, kept: i64| last.map_or(1, |id| id + 1).max(kept);
        Next {
            members: top(self.members.keys().last(), self.next.members),
            changes: top(self.changes.keys().last(), self.next.changes),
            deposits: top(self.deposits.keys().last(), self.next.deposits),
            refunds: top(self.refunds.keys().last(), self.next.refunds),
            fees: top(self.fees.keys().last(), self.next.fees),
            undo: self.next.undo.max(1),
        }
    }

    pub fn unit(&self) -> i64 {
        self.setup.as_ref().map_or(0, |s| s.unit)
    }

    pub fn currency(&self) -> &str {
        self.setup.as_ref().map_or("KRW", |s| &s.currency)
    }

    pub fn digits(&self) -> u32 {
        digits(self.currency())
    }

    pub fn social(&self) -> bool {
        self.setup.as_ref().is_none_or(|s| s.kind == "social")
    }

    /// Amounts are kept already, so the currency's decimals are settled.
    pub fn has_money(&self) -> bool {
        !(self.deposits.is_empty() && self.refunds.is_empty() && self.fees.is_empty())
    }

    pub fn has_sample(&self) -> bool {
        self.setup.as_ref().is_some_and(|s| s.sample)
            || self.members.values().any(|m| m.sample)
            || self.deposits.values().any(|d| d.sample)
            || self.refunds.values().any(|r| r.sample)
    }

    pub fn can_sample(&self) -> bool {
        self.members.is_empty() && self.deposits.is_empty() && self.refunds.is_empty()
    }

    /// Everyone's changes in the order they count.
    pub fn histories(&self) -> HashMap<i64, Vec<&Change>> {
        let mut all: HashMap<i64, Vec<&Change>> = HashMap::new();
        for c in self.changes.values() {
            all.entry(c.member).or_default().push(c);
        }
        all.values_mut().for_each(|list| in_order(list));
        all
    }

    pub fn history(&self, member: i64) -> Vec<&Change> {
        let mut list: Vec<&Change> = self.changes.values().filter(|c| c.member == member).collect();
        in_order(&mut list);
        list
    }

    /// Members by their number: 2 before 10.
    pub fn ordered(&self) -> Vec<&Member> {
        let mut all: Vec<&Member> = self.members.values().collect();
        all.sort_by_cached_key(|m| (m.no.parse::<u64>().unwrap_or(u64::MAX), m.no.clone(), m.id));
        all
    }

    pub fn free_no(&self) -> String {
        let top = self.members.values().filter_map(|m| m.no.parse::<u64>().ok()).filter(|n| *n < 1_000_000_000_000).max();
        (top.unwrap_or(0) + 1).to_string()
    }

    pub fn no_taken(&self, no: &str, but: i64) -> bool {
        self.members.values().any(|m| m.id != but && m.no.eq_ignore_ascii_case(no))
    }
}

pub fn in_order(list: &mut [&Change]) {
    list.sort_by_key(|c| (&c.date, c.kind, c.id));
}

/// Counts one member's changes again from the first and says what cannot be.
pub fn check_history(list: &[&Change], unit: i64, digits: u32) -> Out<()> {
    let (mut is_in, mut joined, mut shares) = (false, false, 0i64);
    for c in list {
        match c.kind {
            Kind::Join if is_in => return Err(user("error.joined_already")),
            Kind::Join => (is_in, joined, shares) = (true, true, c.shares),
            _ if !joined => return Err(user("error.join_late")),
            _ if !is_in => return Err(user("error.left_already")),
            Kind::Add => shares += c.shares,
            Kind::Reduce => {
                shares -= c.shares;
                if shares < 0 {
                    return Err(user(format!("error.short_shares {}", json!({ "date": c.date }))));
                }
                if shares == 0 {
                    return Err(user("error.reduce_all"));
                }
            }
            Kind::Leave => (is_in, shares) = (false, 0),
        }
        if i128::from(shares) * i128::from(unit) > i128::from(amount_top(digits)) {
            return Err(user("error.amount_top"));
        }
    }
    if joined { Ok(()) } else { Err(user("error.first_join")) }
}

// ---------- money ----------
pub fn digits(currency: &str) -> u32 {
    if matches!(currency, "KRW" | "JPY") { 0 } else { 2 }
}

/// One trillion of the currency.
pub fn amount_top(digits: u32) -> i64 {
    1_000_000_000_000 * 10i64.pow(digits)
}

pub fn unit_top(digits: u32) -> i64 {
    100_000_000 * 10i64.pow(digits)
}

pub fn currency_of(lang: &str) -> &'static str {
    match lang {
        "ko" => "KRW",
        "ja" => "JPY",
        "zh-Hans" => "CNY",
        "es" | "fr" => "EUR",
        "pt-BR" => "BRL",
        _ => "USD",
    }
}

fn marks(lang: &str) -> (&'static str, &'static str) {
    match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    }
}

/// `100,000` or `1,000.00`, as written in `lang`.
pub fn plain(n: i64, digits: u32, lang: &str) -> String {
    let (group, point) = marks(lang);
    let scale = 10u64.pow(digits);
    let whole = (n.unsigned_abs() / scale).to_string();
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push_str(group);
        }
        out.push(c);
    }
    if digits > 0 {
        out.push_str(&format!("{point}{:0w$}", n.unsigned_abs() % scale, w = digits as usize));
    }
    if n < 0 { format!("−{out}") } else { out }
}

pub fn money(n: i64, currency: &str, lang: &str) -> String {
    let sign = if n < 0 { "−" } else { "" };
    let bare = plain(n.abs(), digits(currency), lang);
    let mark = match currency {
        "KRW" => "₩",
        "USD" => "$",
        "EUR" => "€",
        "BRL" => "R$",
        _ => "¥",
    };
    match (lang, currency) {
        ("ko", "KRW") => format!("{sign}{bare}원"),
        ("es" | "fr", _) => format!("{sign}{bare} {mark}"),
        ("pt-BR", _) => format!("{sign}{mark} {bare}"),
        _ => format!("{sign}{mark}{bare}"),
    }
}

// ---------- text ----------
pub fn clip(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

pub fn half(c: char) -> char {
    match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' => ' ',
        _ => c,
    }
}

/// A name for comparing: no spaces, half width, lower case.
pub fn norm(s: &str) -> String {
    s.chars().map(half).filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

fn digit(c: char) -> bool {
    half(c).is_ascii_digit()
}

/// Hides account and resident numbers: ten digits or more in a row, hyphens aside.
pub fn mask(s: &str) -> String {
    mask_with(s, |_| "•••".into())
}

/// The same for a register, where a telephone number keeps its last four digits.
pub fn mask_phones(s: &str) -> String {
    mask_with(s, |run| if (10..=11).contains(&run.len()) && run.starts_with('0') { format!("•••{}", &run[run.len() - 4..]) } else { "•••".into() })
}

fn mask_with(s: &str, hide: impl Fn(&str) -> String) -> String {
    let chars: Vec<char> = s.chars().collect();
    let hyphen = |c: char| matches!(c, '-' | '‐' | '‑' | '–' | '−' | '－');
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if !digit(chars[i]) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let mut end = i + 1;
        while end < chars.len() && (digit(chars[end]) || (hyphen(chars[end]) && chars.get(end + 1).is_some_and(|c| digit(*c)))) {
            end += 1;
        }
        let run: String = chars[i..end].iter().filter(|c| digit(**c)).map(|c| half(*c)).collect();
        if run.len() >= 10 { out.push_str(&hide(&run)) } else { out.extend(&chars[i..end]) }
        i = end;
    }
    out
}

/// A note as it is saved: masked, line ends kept.
pub fn note(s: &str) -> String {
    mask(s.trim()).chars().take(NOTE_MAX).collect()
}

pub fn phone4(s: &str) -> String {
    let all: Vec<char> = s.chars().map(half).filter(char::is_ascii_digit).collect();
    all[all.len().saturating_sub(4)..].iter().collect()
}

pub fn aliases(given: impl Iterator<Item = String>, name: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for a in given.map(|a| clip(&mask(&a), NAME_MAX)) {
        let n = norm(&a);
        if !n.is_empty() && n != norm(name) && !out.iter().any(|o| norm(o) == n) && out.len() < ALIASES_MAX {
            out.push(a);
        }
    }
    out
}
