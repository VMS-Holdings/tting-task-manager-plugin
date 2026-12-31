//! Reads a cargo enquiry, a ship's description, a port account or a report from the ship into rows to check. The model points at the
//! values; the code finds each quote in the text, reads the number or the time out of it again, and drops what is not there. Without
//! the model, simple rules read a pasted text. Nothing is saved here.
use crate::ask;
use crate::words::{num, numbers};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Utc};
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Map, Value, json};
use std::ops::Range;

const TEXT_TOP: usize = 40_000;
const FILE_TOP: usize = 10 * 1024 * 1024;
const ITEMS: usize = 300;
const NOTE_TOP: usize = 4000;
const CBF: f64 = 0.0283168;

// ---------- what can be read

#[derive(Clone, Copy, PartialEq)]
enum Of {
    Words,
    Port,
    Fuel,
    Currency,
    Unit,
    Time,
    /// The least and the most.
    Number(f64, f64),
    Percent,
    /// The quote itself is the value, and there can be several.
    Note,
    /// A line of a port account: amounts of one kind add up.
    Amount,
}
use Of::{Amount, Currency, Fuel, Note, Number, Percent, Port, Time, Unit, Words};

type Keys = &'static [(&'static str, Of)];
const MONEY: Of = Number(0.0, 1e12);
const DAY_USE: Of = Number(0.0, 999.0);
const SPEED: Of = Number(0.1, 40.0);

const CARGO: Keys = &[
    ("start", Port), ("account", Words), ("name", Words), ("load", Port), ("discharge", Port), ("qty", Number(0.0, 1e7)), ("unit", Unit), ("currency", Currency),
    ("rate", MONEY), ("total", MONEY), ("address", Percent), ("broker", Percent), ("tax", Percent), ("load_rate", Number(1.0, 1e6)), ("discharge_rate", Number(1.0, 1e6)),
    ("terms_text", Words), ("note", Note),
];
const VESSEL: Keys = &[
    ("name", Words), ("type", Words), ("dwt", Number(100.0, 1e6)), ("draft", Number(0.5, 40.0)), ("tpc", Number(0.5, 500.0)), ("built", Number(1900.0, 2100.0)),
    ("grain", Number(10.0, 1e8)), ("bale", Number(10.0, 1e8)), ("gt", Number(50.0, 1e6)), ("suez", Number(50.0, 1e6)), ("panama", Number(50.0, 1e6)),
    ("ballast", SPEED), ("laden", SPEED), ("main_fuel", Fuel), ("main_ballast", DAY_USE), ("main_laden", DAY_USE), ("main_idle", DAY_USE), ("main_work", DAY_USE),
    ("main_zone_fuel", Fuel), ("main_zone_ballast", DAY_USE), ("main_zone_laden", DAY_USE), ("main_zone_idle", DAY_USE), ("main_zone_work", DAY_USE),
    ("aux_fuel", Fuel), ("aux_sea", DAY_USE), ("aux_idle", DAY_USE), ("aux_work", DAY_USE),
    ("aux_zone_fuel", Fuel), ("aux_zone_sea", DAY_USE), ("aux_zone_idle", DAY_USE), ("aux_zone_work", DAY_USE),
];
/// Up to here the keys of `VESSEL` are of the ship, after it of one set of speeds.
const SHIP_KEYS: usize = 11;
const CHARGE: Keys = &[("pilot", Amount), ("tug", Amount), ("dues", Amount), ("agency", Amount), ("other", Amount), ("total", MONEY), ("agent", Words)];
const RECORD: Keys = &[
    ("port", Port), ("arrived", Time), ("sailed", Time), ("rob_in", Number(0.0, 1e5)), ("rob_out", Number(0.0, 1e5)), ("took_qty", Number(0.0, 1e5)), ("took_price", MONEY),
    ("miles", Number(0.0, 1e5)), ("zone_miles", Number(0.0, 1e5)), ("idle", DAY_USE),
];

fn keys_of(kind: &str) -> Out<Keys> {
    match kind {
        "cargo" => Ok(CARGO),
        "vessel" => Ok(VESSEL),
        "charge" => Ok(CHARGE),
        "record" => Ok(RECORD),
        _ => Err(user("error.failed")),
    }
}

fn of(keys: Keys, key: &str) -> Option<Of> {
    keys.iter().find(|k| k.0 == key).map(|k| k.1)
}

// ---------- one value found

struct Found {
    group: usize,
    key: String,
    value: Value,
    shown: String,
    at: Range<usize>,
    /// `fuel` of a record, `name` and `cur` of a line of a port account.
    more: Map<String, Value>,
    /// What can be meant otherwise is shown, but not picked.
    sure: bool,
}

struct Text {
    cs: Vec<char>,
    /// Without spaces, in small letters, each with its place in `cs`.
    plain: Vec<(char, usize)>,
    low: Vec<char>,
    nums: Vec<Num>,
    coins: Vec<(Range<usize>, &'static str)>,
    /// Units of room, true for cubic feet.
    rooms: Vec<(Range<usize>, bool)>,
    /// Whether some number has a decimal point, such as `31.50`.
    points: bool,
    /// Minutes from UTC when the text says it for all its times.
    zone: Option<i32>,
}

fn fold(c: char) -> char {
    match c {
        '‐' | '‑' | '–' | '—' | '−' => '-',
        '‘' | '’' | '′' => '\'',
        '“' | '”' | '″' => '"',
        c => c.to_lowercase().next().unwrap_or(c),
    }
}

fn squeezed(s: &str) -> Vec<char> {
    s.chars().filter(|c| !c.is_whitespace()).map(fold).collect()
}

/// Every place of `word` that is not a part of another one.
fn places_in(low: &[char], word: &str) -> Vec<usize> {
    let w: Vec<char> = word.chars().map(fold).collect();
    let latin = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    if w.is_empty() || w.len() > low.len() {
        return vec![];
    }
    (0..=low.len() - w.len()).filter(|i| low[*i..].starts_with(&w) && !(latin(w.first()) && *i > 0 && latin(low.get(i - 1))) && !(latin(w.last()) && latin(low.get(i + w.len())))).collect()
}

fn words_of(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).collect()
}

// ---------- numbers, money and units as they are written

const FOOT: f64 = 0.3048;

/// A number of the text with what belongs to it.
struct Num {
    start: usize,
    end: usize,
    /// Every way to read it, the likeliest first.
    x: Vec<f64>,
    /// What `k` or `mio` multiplies it by, already in `x`.
    scale: f64,
    /// `8.200` is eight or eight thousand.
    dots: bool,
    /// In metres, when it is written in feet.
    feet: Option<f64>,
}

impl Num {
    fn within(&self, r: &Range<f64>) -> Option<f64> {
        self.x.iter().copied().find(|x| r.contains(x))
    }

    /// Of what is counted in thousands `8.200` is the larger one.
    fn big(&self) -> f64 {
        if self.dots { self.x[1] } else { self.x[0] }
    }
}

/// The numbers of a text with their `k`, `mio`, feet and inches.
fn figures(low: &[char]) -> Vec<Num> {
    let mut out: Vec<Num> = vec![];
    for w in numbers(low).into_iter().filter(|w| !w.values.is_empty()) {
        let slice: String = low[w.start..w.end].iter().collect();
        let tail: String = low[w.end..low.len().min(w.end + 14)].iter().collect();
        let gap = tail.chars().take_while(|c| *c == ' ').count();
        let word: String = tail.chars().skip(gap).take_while(|c| c.is_alphabetic()).collect();
        let inches = tail.starts_with('"') || tail.starts_with("''") || ["in", "inch", "inches"].contains(&word.as_str());
        // The inches after the feet.
        if inches
            && let Some(f) = out.last_mut()
            && f.feet.is_some()
            && low[f.end..w.start].iter().all(|c| *c == ' ')
            && w.values[0].0 < 12.0
        {
            f.x = vec![f.x[0] + w.values[0].0 / 12.0];
            f.feet = Some(f.x[0] * FOOT);
            f.end = w.end;
            continue;
        }
        let mut n = Num { start: w.start, end: w.end, x: w.values.iter().map(|v| v.0).collect(), scale: 1.0, dots: false, feet: None };
        // 41'06 is 41 feet and 6 inches, 12'500 a Swiss number.
        if let Some((feet, inch)) = slice.split_once('\'').filter(|(_, i)| i.split('.').next().is_some_and(|i| i.len() <= 2))
            && let (Ok(feet), Ok(inch)) = (feet.parse::<f64>(), inch.parse::<f64>())
        {
            n.x = vec![feet + inch / 12.0];
            n.feet = Some(n.x[0] * FOOT);
            out.push(n);
            continue;
        }
        if tail.starts_with('k') {
            // The other half are the same numbers times a thousand.
            n.x.truncate(n.x.len().div_ceil(2));
        }
        n.scale = match word.as_str() {
            "k" | "kmt" | "kmts" if gap <= 1 => 1e3,
            "mio" | "mln" | "million" | "millions" if gap <= 1 => 1e6,
            _ => 1.0,
        };
        if n.scale > 1.0 {
            n.x.iter_mut().for_each(|x| *x *= n.scale);
            n.end += gap + if n.scale == 1e3 { 1 } else { word.chars().count() };
        }
        n.dots = n.scale == 1.0 && n.x.len() > 1 && slice.split_once('.').is_some_and(|(a, b)| a.len() <= 3 && b.len() == 3 && b.bytes().all(|c| c.is_ascii_digit()));
        let unit = if tail.starts_with('\'') && !tail.chars().nth(1).is_some_and(char::is_alphabetic) { Some(1) } else { ["ft", "feet", "foot"].contains(&word.as_str()).then(|| gap + word.len()) };
        if let Some(len) = unit {
            (n.feet, n.end) = (Some(n.x[0] * FOOT), w.end + len);
        }
        out.push(n);
    }
    out
}

const CODES: [&str; 37] = [
    "USD", "EUR", "KRW", "JPY", "CNY", "SGD", "GBP", "AUD", "IDR", "BRL", "INR", "HKD", "NOK", "SEK", "DKK", "CHF", "CAD", "NZD", "TWD", "THB", "VND", "MYR", "PHP", "AED", "ZAR", "PLN", "MXN", "CLP", "ARS", "EGP", "XOF", "KWD", "BHD", "OMR", "TND", "JOD", "SAR",
];
/// Written with three decimals.
const THREE: [&str; 5] = ["KWD", "BHD", "OMR", "TND", "JOD"];
/// A ton costs thousands of these.
const SMALL: [&str; 8] = ["KRW", "JPY", "IDR", "VND", "INR", "CLP", "ARS", "XOF"];
/// The yen and the yuan share a sign.
const EITHER: &str = "?";

/// Every currency named in the text.
fn coins(low: &[char]) -> Vec<(Range<usize>, &'static str)> {
    let mut out: Vec<(Range<usize>, &'static str)> = vec![];
    let letter = |i: Option<usize>| i.and_then(|i| low.get(i)).is_some_and(|c| c.is_ascii_alphabetic());
    let mut word = |w: &str, code: &'static str, counted: bool| {
        let w: Vec<char> = w.chars().collect();
        for at in 0..(low.len() + 1).saturating_sub(w.len()) {
            let end = at + w.len();
            let alone = !(w[0].is_ascii_alphabetic() && (letter(at.checked_sub(1)) || letter(Some(end))));
            let after = || low[..at].iter().rev().find(|c| **c != ' ').is_some_and(|c| c.is_ascii_digit() || ['만', '천', '억', '万', '千', '億', '亿'].contains(c));
            if low[at..].starts_with(&w) && alone && (!counted || after()) {
                out.push((at..end, code));
            }
        }
    };
    CODES.iter().for_each(|c| word(&c.to_lowercase(), c, false));
    for (w, code) in [("rmb", "CNY"), ("euro", "EUR"), ("euros", "EUR"), ("달러", "USD"), ("유로", "EUR"), ("€", "EUR"), ("£", "GBP"), ("₩", "KRW"), ("¥", EITHER), ("￥", EITHER)] {
        word(w, code, false);
    }
    for (w, code) in [("원", "KRW"), ("won", "KRW"), ("엔", "JPY"), ("円", "JPY"), ("元", "CNY")] {
        word(w, code, true);
    }
    for at in (0..low.len()).filter(|i| low[*i] == '$') {
        let from = low[..at].iter().rposition(|c| !c.is_ascii_alphabetic()).map_or(0, |i| i + 1);
        let of: String = low[from..at].iter().collect();
        let code = match of.as_str() { "" | "us" => "USD", "s" | "sg" => "SGD", "a" | "au" => "AUD", "hk" => "HKD", "c" | "ca" => "CAD", "nz" => "NZD", "nt" => "TWD", "r" => "BRL", _ => EITHER };
        out.push((from..at + 1, code));
    }
    out.sort_by_key(|c| c.0.start);
    let known: Vec<&str> = ["JPY", "CNY"].into_iter().filter(|k| out.iter().any(|c| c.1 == *k)).collect();
    if let [one] = known[..] {
        out.iter_mut().filter(|c| c.1 == EITHER && low[c.0.start] != '$').for_each(|c| c.1 = if one == "JPY" { "JPY" } else { "CNY" });
    }
    out
}

fn rooms(low: &[char]) -> Vec<(Range<usize>, bool)> {
    let feet = ["cbf", "cbft", "cuft", "cu ft", "cu.ft", "cu. ft", "cu.ft.", "cuf", "ft3", "ft³", "cft", "cubic feet", "cubic foot", "입방피트"];
    let metres = ["cbm", "m3", "m³", "㎥", "cu m", "cu.m", "cu. m", "cum", "cubic metres", "cubic meters", "cubic metre", "cubic meter", "세제곱미터", "입방미터"];
    let mut out = vec![];
    for (words, is) in [(&feet, true), (&metres, false)] {
        for w in words {
            let w: Vec<char> = w.chars().collect();
            let letter = |i: usize| low.get(i).is_some_and(|c| c.is_ascii_alphabetic());
            // `2,507,000cbft` too.
            out.extend((0..(low.len() + 1).saturating_sub(w.len())).filter(|i| low[*i..].starts_with(&w) && !(*i > 0 && letter(i - 1) && w[0].is_ascii()) && !letter(i + w.len())).map(|i| (i..i + w.len(), is)));
        }
    }
    out
}

impl Text {
    fn new(s: &str) -> Self {
        let cs: Vec<char> = s.chars().collect();
        let plain = cs.iter().enumerate().filter(|(_, c)| !c.is_whitespace()).map(|(i, c)| (fold(*c), i)).collect();
        let low: Vec<char> = cs.iter().map(|c| fold(*c)).collect();
        let rooms = rooms(&low);
        // The 3 of `m3` is no number.
        let nums: Vec<Num> = figures(&low).into_iter().filter(|n| !rooms.iter().any(|u| u.0.contains(&n.start))).collect();
        let zone = low.split(|c| *c == '\n').map(|l| l.iter().collect::<String>()).filter(|l| words_of(l).contains(&"times")).find_map(|l| match distance(&l) {
            (_, Some(z)) => z,
            _ => words_of(&l).iter().any(|w| UTC.contains(w)).then_some(0),
        });
        let points = nums.iter().map(|n| low[n.start..n.end].iter().collect::<String>()).any(|s| s.rsplit_once('.').is_some_and(|(a, b)| b.len() != 3 && !b.contains(',') && !a.contains('.')));
        Text { coins: coins(&low), cs, plain, low, nums, rooms, points, zone }
    }

    fn slice(&self, r: &Range<usize>) -> String {
        self.cs[r.clone()].iter().collect()
    }

    /// `5,000 MT` is also a part of `55,000 MT`: a quote always takes in the whole of its numbers.
    fn whole(&self, mut r: Range<usize>) -> Range<usize> {
        let digit = |i: usize| self.cs.get(i).is_some_and(char::is_ascii_digit);
        let mark = |i: usize| self.cs.get(i).is_some_and(|c| *c == '.' || *c == ',');
        while r.start > 0 && digit(r.start) && (digit(r.start - 1) || (r.start > 1 && mark(r.start - 1) && digit(r.start - 2))) {
            r.start -= 1;
        }
        while r.end > 0 && digit(r.end - 1) && (digit(r.end) || (mark(r.end) && digit(r.end + 1))) {
            r.end += 1;
        }
        r
    }

    /// The first place of the quote where `check` finds the value.
    fn find<T>(&self, quote: &str, check: impl Fn(&Range<usize>) -> Option<T>) -> Option<(Range<usize>, T)> {
        let q = squeezed(quote);
        if q.is_empty() || q.len() > self.plain.len() {
            return None;
        }
        (0..=self.plain.len() - q.len()).filter(|i| q.iter().zip(&self.plain[*i..]).all(|(a, b)| *a == b.0)).find_map(|i| {
            let r = self.whole(self.plain[i].1..self.plain[i + q.len() - 1].1 + 1);
            check(&r).map(|v| (r, v))
        })
    }

    /// Places for the screen, which counts as JavaScript does.
    fn place(&self, r: &Range<usize>) -> Value {
        let units = |n: usize| self.cs[..n].iter().map(|c| c.len_utf16()).sum::<usize>();
        json!([units(r.start), units(r.end)])
    }

    fn near(&self, r: Range<usize>) -> String {
        let end = r.end.min(self.low.len());
        self.low[r.start.min(end)..end].iter().collect()
    }

    fn after(&self, at: usize, n: usize) -> String {
        self.near(at..at + n)
    }

    fn before(&self, at: usize, n: usize) -> String {
        self.near(at.saturating_sub(n)..at)
    }

    /// The word right after a place, over one space.
    fn next_word(&self, at: usize) -> String {
        self.after(at, 24).trim_start().chars().take_while(|c| c.is_alphabetic()).collect()
    }

    fn places(&self, word: &str) -> Vec<usize> {
        places_in(&self.low, word)
    }

    fn line(&self, at: usize) -> Range<usize> {
        let end = self.low[at..].iter().position(|c| *c == '\n').map_or(self.low.len(), |i| at + i);
        self.low[..at].iter().rposition(|c| *c == '\n').map_or(0, |i| i + 1)..end
    }

    fn lines(&self) -> Vec<Range<usize>> {
        let mut out = vec![];
        let mut from = 0;
        for i in 0..=self.low.len() {
            if i == self.low.len() || self.low[i] == '\n' {
                out.push(from..i);
                from = i + 1;
            }
        }
        out
    }

    /// The end of the number before this one, or the start of its line.
    fn since(&self, i: usize) -> usize {
        let line = self.line(self.nums[i].start).start;
        if i > 0 { self.nums[i - 1].end.max(line) } else { line }
    }

    /// The currency written next to a number.
    fn coin(&self, n: &Num) -> Option<&(Range<usize>, &'static str)> {
        let near = |r: Range<usize>, marks: &[char]| r.start <= r.end && r.len() <= 3 && self.low[r].iter().all(|c| marks.contains(c));
        let before = self.coins.iter().rev().find(|c| c.0.end <= n.start && near(c.0.end..n.start, &[' ', '(', '-', ':', '.', '@', '=']));
        before.or_else(|| self.coins.iter().find(|c| c.0.start >= n.end && near(n.end..c.0.start, &[' '])))
    }

    /// The currency of an amount: beside it, else the only one of its line, else `first` when the text names it, else the first of the text.
    fn money(&self, n: &Num, meant: Option<String>) -> Option<String> {
        let known = |c: &(Range<usize>, &'static str)| (c.1 != EITHER).then(|| c.1.to_string());
        if let Some(c) = self.coin(n) {
            return known(c).or(meant);
        }
        let line = self.line(n.start);
        let mut own: Vec<&str> = self.coins.iter().filter(|c| line.contains(&c.0.start)).map(|c| c.1).collect();
        own.dedup();
        match own[..] {
            [one] if one != EITHER => Some(one.to_string()),
            _ => meant.or_else(|| self.coins.first().and_then(known)),
        }
    }

    /// Whether an amount is taken off, and whether the text says so without doubt.
    fn minus(&self, n: &Num) -> (bool, bool) {
        let coin = self.coin(n).filter(|c| c.0.end <= n.start).map(|c| c.0.clone());
        let at = |i: usize| i.checked_sub(1).map_or(' ', |i| self.low[i]);
        for from in [Some(n.start), coin.as_ref().map(|c| c.start)].into_iter().flatten() {
            if at(from) == '-' && !at(from - 1).is_alphanumeric() {
                return (true, true);
            }
            // `USD-500` can also be a dash.
            if at(from) == '-' && coin.as_ref().is_some_and(|c| c.end == from - 1) {
                return (true, false);
            }
        }
        let from = coin.map_or(n.start, |c| c.start);
        let line = self.line(n.start);
        let s = self.near(line.clone());
        let less = ["discount", "rebate", "refund", "credit note", "할인", "환급", "공제"].iter().any(|w| s.contains(w)) || words_of(&s).first() == Some(&"less");
        let closed = at(from) == '(' && self.after(n.end, 6).trim_start().starts_with(')');
        let credit = self.next_word(n.end) == "cr";
        (less || credit, credit || less == closed)
    }

    /// An amount of money, and whether it can only be meant so.
    fn amount(&self, i: usize) -> (f64, bool) {
        let n = &self.nums[i];
        let written = |n: &Num| self.near(n.start..n.end);
        if n.dots {
            if self.coin(n).is_some_and(|c| THREE.contains(&c.1)) {
                return (n.x[0], true);
            }
            // With a decimal point elsewhere, the dot here is no mark of thousands.
            return if self.points { (n.x[0], false) } else { (n.x[1], true) };
        }
        // `12 500.00`
        if i > 0
            && let p = &self.nums[i - 1]
            && p.end + 1 == n.start
            && self.low[p.end] == ' '
            && p.end - p.start <= 3
            && p.x[0].fract() == 0.0
            && written(n).chars().take_while(char::is_ascii_digit).count() == 3
        {
            return (p.x[0] * 1e3 + n.x[0], written(n).starts_with("000"));
        }
        (n.x[0], true)
    }

    // ---------- a ship

    fn ton_of_ship(&self) -> Option<f64> {
        self.labelled(DWT, |n| n.within(&(100.0..1e6)).is_some()).and_then(|(_, i, _)| self.nums[i].within(&(100.0..1e6)))
    }

    /// The room of the holds in cubic metres. Without a unit it is only sure when it fits the ship.
    fn room(&self, i: usize) -> (f64, bool) {
        let n = &self.nums[i];
        let (x, line) = (n.big(), self.line(n.start));
        let next = self.nums.get(i + 1).map_or(line.end, |m| m.start.min(line.end));
        let unit = |r: Range<usize>| self.rooms.iter().filter(|u| r.contains(&u.0.start)).min_by_key(|u| u.0.start).map(|u| u.1);
        let metres = |feet: bool| if feet { (x * CBF).round() } else { x };
        if let Some(feet) = unit(n.end..next).or_else(|| unit(self.since(i)..n.start)).or_else(|| unit(next..line.end)) {
            return (metres(feet), true);
        }
        let ship = self.ton_of_ship();
        let fits = |m: f64| m < 4e5 && ship.is_none_or(|t| (0.6..2.5).contains(&(m / t)));
        let mut said: Vec<bool> = self.rooms.iter().filter(|u| {
            let s = self.near(self.line(u.0.start));
            ["capacit", "grain", "bale", "hold", "hatch", "cubic", "용적"].iter().any(|w| s.contains(w))
        }).map(|u| u.1).collect();
        said.sort_unstable();
        said.dedup();
        match said[..] {
            [feet] if fits(metres(feet)) => (metres(feet), true),
            _ if ship.is_some() && fits(x) => (x, true),
            _ => (metres(!fits(x)), false),
        }
    }

    /// The draft in metres.
    fn draft(&self, i: usize) -> (f64, bool) {
        let n = &self.nums[i];
        let cm = |x: f64| (x * 100.0).round() / 100.0;
        let said = self.near(self.since(i)..n.start);
        match n.feet {
            Some(m) => (cm(m), true),
            None if words_of(&said).iter().any(|w| ["ft", "feet"].contains(w)) => (cm(n.x[0] * FOOT), true),
            None if n.x[0] > 25.0 => (cm(n.x[0] * FOOT), false),
            None => (n.x[0], true),
        }
    }

    /// Whether what stands between a label and a number leaves them together.
    fn leads(&self, gap: Range<usize>) -> bool {
        let s = self.near(gap);
        let (words, len) = (words_of(&s), s.chars().count());
        let known = |w: &&str| FILLERS.contains(w) || month(w).is_some();
        if s.contains(['\n', ';']) || words.iter().any(|w| LABELS.contains(w) || ["on", "at", "with", "and", "x"].contains(w)) {
            return false;
        }
        if words.is_empty() { len <= 14 } else { !s.contains(',') && (len <= 6 || len <= 28 && words.iter().all(known)) }
    }

    /// The number a label belongs to: the place of both, which one, and whether there was no other choice.
    fn labelled(&self, labels: &[&str], fits: impl Fn(&Num) -> bool) -> Option<(Range<usize>, usize, bool)> {
        labels.iter().flat_map(|l| self.places(l).into_iter().map(|at| (at, at + l.chars().count()))).find_map(|(a, b)| {
            let twin = self.twin(a, b);
            if let Some((i, sure)) = twin.filter(|t| fits(&self.nums[t.0])) {
                return Some((self.nums[i].start..self.nums[i].end, i, sure));
            }
            let after = self.nums.iter().position(|n| n.start >= b).filter(|i| fits(&self.nums[*i]) && self.leads(b..self.nums[*i].start));
            let before = self.nums.iter().rposition(|n| n.end <= a).filter(|i| {
                let s = self.near(self.nums[*i].end..a);
                fits(&self.nums[*i]) && s.chars().count() <= 6 && !s.contains(['\n', ',', ';', '/', ':', '|']) && words_of(&s).iter().all(|w| UNITS.contains(w))
            });
            // `draft 12.8 grain`: in a line that puts its labels first, the number before is another one's.
            let labelled = |i: usize| words_of(&self.near(self.since(i)..self.nums[i].start)).iter().any(|w| LABELS.contains(w));
            let leads = self.nums.iter().position(|n| n.start >= self.line(a).start).is_some_and(labelled);
            let before = before.filter(|i| !(leads && labelled(*i)));
            let sure = before.is_none() || after.is_none() || after.is_some_and(|i| self.near(b..self.nums[i].start).contains([':', '=']));
            // `58,000 dwt 190 loa` puts its numbers first.
            let after = after.filter(|_| sure || leads);
            after.map(|i| (a..self.nums[i].end, i, sure)).or_else(|| before.map(|i| (self.nums[i].start..b, i, sure)))
        })
    }

    /// The number of a label in `GRAIN/BALE 71,000/68,000`, two labels and then two numbers. With one number for both it is not sure.
    fn twin(&self, a: usize, b: usize) -> Option<(usize, bool)> {
        let line = self.line(a);
        let blank = |i: &usize| self.low[*i] == ' ';
        let (left, right) = ((line.start..a).rev().find(|i| !blank(i)), (b..line.end).find(|i| !blank(i)));
        let slash = |i: &usize| self.low[*i] == '/';
        let letter = |i: usize| self.low.get(i).is_some_and(|c| c.is_alphabetic());
        let (first, end) = if let Some(at) = right.filter(slash) {
            let from = (at + 1..line.end).find(|i| !blank(i)).filter(|i| letter(*i))?;
            (true, from + self.low[from..].iter().take_while(|c| c.is_alphabetic()).count())
        } else {
            let at = left.filter(slash)?;
            let to = (line.start..at).rev().find(|i| !blank(i)).filter(|i| letter(*i))?;
            // `58,000 dwt / draft 12.8` are two pairs.
            let from = self.low[line.start..to].iter().rposition(|c| !c.is_alphabetic()).map_or(line.start, |i| line.start + i + 1);
            if (line.start..from).rev().find(|i| !blank(i)).is_some_and(|i| self.low[i].is_ascii_digit()) {
                return None;
            }
            (false, b)
        };
        let i = self.nums.iter().position(|n| n.start >= end).filter(|i| self.leads(end..self.nums[*i].start))?;
        let gap = self.nums.get(i + 1).map(|m| self.near(self.nums[i].end..m.start));
        match gap.is_some_and(|g| g.contains('/') && words_of(&g).iter().all(|w| UNITS.contains(w)) && !g.contains('\n')) {
            true => Some((if first { i } else { i + 1 }, true)),
            false => (!first).then_some((i, false)),
        }
    }
}

const DWT: &[&str] = &["dwt", "sdwt", "deadweight", "재화중량"];
const LABELS: [&str; 34] = [
    "dwt", "sdwt", "dwcc", "deadweight", "재화중량", "draft", "draught", "흘수", "tpc", "built", "blt", "건조", "gt", "grt", "nt", "nrt", "총톤수", "grain", "bale", "scnt", "suez", "pcnt", "panama", "loa", "lbp", "beam", "breadth", "depth", "height", "hatches", "cranes", "speed", "ballast", "laden",
];
const FILLERS: [&str; 35] = [
    "holds", "capacity", "capacities", "cap", "cubic", "cub", "cu", "abt", "about", "approx", "around", "of", "is", "in", "summer", "max", "the", "year", "total", "net", "gross", "canal", "tonnage", "m", "mt", "mts", "tons", "metres", "meters", "ft", "feet", "cbm", "cbft", "cuft", "cft",
];
const UNITS: [&str; 16] = ["m", "mt", "mts", "t", "ton", "tons", "tonnes", "톤", "cbm", "cbf", "cbft", "cuft", "cft", "cu", "ft", "mtrs"];

fn holds(slice: &str, value: &str) -> bool {
    let (s, v) = (squeezed(slice), squeezed(value));
    !v.is_empty() && s.windows(v.len()).any(|w| w == v)
}

fn clip(s: &str, most: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

fn plain_number(x: f64) -> String {
    let s = num("en", x, 6);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// The names of the ship's own papers for the same fuel.
fn fuel_name(s: &str) -> Option<String> {
    let up: String = s.to_uppercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    Some(match up.as_str() {
        "" => return None,
        "LSFO" | "VLSFO" | "VLS" | "VLSF" => "VLSFO".into(),
        "HFO" | "HSFO" | "IFO" | "IFO380" | "HSFO380" | "IFO180" => "HSFO".into(),
        "MGO" | "LSMGO" | "MDO" | "GO" | "DO" | "LSGO" => "MGO".into(),
        "ULSFO" => "ULSFO".into(),
        "LNG" => "LNG".into(),
        _ if up.len() <= 12 => up,
        _ => return None,
    })
}

fn port_name(ports: &[String], s: &str) -> Option<String> {
    ports.iter().find(|p| squeezed(p) == squeezed(s)).cloned()
}

fn currency(s: &str) -> Option<String> {
    let code = match s.trim() {
        "$" | "US$" => "USD".into(),
        "€" => "EUR".into(),
        "₩" => "KRW".into(),
        s => s.to_uppercase(),
    };
    (code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase())).then_some(code)
}

fn unit_name(s: &str) -> String {
    let up = s.trim().trim_end_matches('.').to_uppercase();
    if ["MT", "MTS", "T", "TON", "TONS", "TONNE", "TONNES", "톤", "吨", "トン"].contains(&up.as_str()) { "MT".into() } else { clip(&up, 10) }
}

// ---------- days and times

#[derive(Default, Debug, PartialEq)]
struct When {
    day: Option<NaiveDate>,
    time: Option<(u32, u32)>,
    utc: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Bit {
    N(String),
    W(String),
    S(char),
}
use Bit::{N, S, W};

fn bits(s: &str) -> Vec<Bit> {
    let low = s.to_lowercase().replace("a.m.", "am").replace("p.m.", "pm");
    let mut out: Vec<Bit> = vec![];
    let mut joined = false;
    for c in low.chars() {
        let grown = joined && match out.last_mut() {
            Some(N(n)) if c.is_ascii_digit() => { n.push(c); true }
            Some(W(w)) if c.is_alphabetic() => { w.push(c); true }
            _ => false,
        };
        if !grown && !c.is_whitespace() {
            out.push(if c.is_ascii_digit() { N(c.to_string()) } else if c.is_alphabetic() { W(c.to_string()) } else { S(c) });
        }
        joined = !c.is_whitespace();
    }
    out
}

const MONTHS: [&[&str]; 12] = [
    &["january", "janvier", "janeiro", "enero"], &["february", "février", "fevrier", "fevereiro", "febrero"], &["march", "mars", "março", "marco", "marzo"], &["april", "avril", "abril"], &["may", "mai", "maio", "mayo"], &["june", "juin", "junho", "junio"],
    &["july", "juillet", "julho", "julio"], &["august", "août", "aout", "agosto"], &["september", "septembre", "setembro", "septiembre"], &["october", "octobre", "outubro", "octubre"], &["november", "novembre", "novembro", "noviembre"], &["december", "décembre", "decembre", "dezembro", "diciembre"],
];
/// Short forms that are also other words.
const NOT_MONTHS: [&str; 2] = ["set", "out"];

fn month(w: &str) -> Option<u32> {
    if w.chars().count() < 3 || NOT_MONTHS.contains(&w) {
        return None;
    }
    MONTHS.iter().position(|names| names.iter().any(|n| n.starts_with(w))).map(|i| i as u32 + 1)
}

const AFTER_TIME: [&str; 9] = ["lt", "hrs", "hr", "h", "z", "utc", "gmt", "local", "hours"];
const NOT_TIME: [&str; 14] = ["mt", "mts", "t", "ton", "tons", "tonnes", "톤", "nm", "miles", "mile", "마일", "rpm", "usd", "kt"];

const UTC: [&str; 3] = ["z", "utc", "gmt"];
const LOCAL: [&str; 2] = ["lt", "local"];
/// Zones whose short names mean nothing else.
const ZONES: [(&str, i32); 4] = [("kst", 540), ("jst", 540), ("sgt", 480), ("hkt", 480)];

/// Takes `UTC+9` out of a phrase: what is left, and the minutes. `Some(None)` when there is no such zone.
fn distance(s: &str) -> (String, Option<Option<i32>>) {
    let c: Vec<char> = s.chars().map(fold).collect();
    let digits = |at: usize| c[at.min(c.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    let spaces = |at: usize| c[at.min(c.len())..].iter().take_while(|c| **c == ' ').count();
    let value = |from: usize, to: usize| c[from..to].iter().collect::<String>().parse::<i32>().unwrap_or(999);
    let without = |from: usize, to: usize| {
        let closed = from > 0 && c[from - 1] == '(' && c.get(to) == Some(&')');
        let (from, to) = if closed { (from - 1, to + 1) } else { (from, to) };
        format!("{} {}", c[..from].iter().collect::<String>(), c[to..].iter().collect::<String>())
    };
    // The minutes of `9`, `0900`, `9:30` and `5.5`, and where they end.
    let read = |at: usize| -> (Option<i32>, usize) {
        let n = digits(at);
        let end = at + n;
        let (h, m, end) = match n {
            1 | 2 if c.get(end) == Some(&':') && digits(end + 1) == 2 => (value(at, end), value(end + 1, end + 3), end + 3),
            1 | 2 if c.get(end) == Some(&'.') && digits(end + 1) == 1 && c[end + 1] == '5' => (value(at, end), 30, end + 2),
            1 | 2 => (value(at, end), 0, end),
            3 | 4 => (value(at, end - 2), value(end - 2, end), end),
            _ => (99, 0, end),
        };
        ((h <= 14 && m < 60).then_some(h * 60 + m), end)
    };
    for (name, minutes) in ZONES {
        if let Some(at) = (0..c.len()).find(|i| c[*i..].iter().take(3).copied().eq(name.chars()) && !(*i > 0 && c[i - 1].is_alphabetic()) && !c.get(i + 3).is_some_and(|c| c.is_alphabetic())) {
            return (without(at, at + 3), Some(Some(minutes)));
        }
    }
    let has_day = |s: &str| read_when(s, NaiveDate::default()).0.day.is_some();
    for name in ["utc", "gmt", "lt"] {
        for at in (0..c.len()).filter(|i| c[*i..].iter().take(name.len()).copied().eq(name.chars()) && !(*i > 0 && c[i - 1].is_alphabetic())) {
            let sign = at + name.len() + spaces(at + name.len());
            let from = sign + 1 + spaces(sign + 1);
            if !matches!(c.get(sign), Some('+' | '-')) || digits(from) == 0 {
                continue;
            }
            let (minutes, end) = read(from);
            let (rest, minus) = (without(at, end), c[sign] == '-');
            if minus {
                // `UTC - 7 Jan`: the dash leads to the day.
                let tail: String = c[end..].iter().collect();
                let next = tail.trim_start_matches([' ', '-', '/', '.']);
                let dated = words_of(next).first().is_some_and(|w| next.starts_with(w) && (month(w).is_some() || w.starts_with(['월', '月']))) || tail.starts_with(['-', '/', '.']);
                if dated && (from > sign + 1 || !has_day(&rest)) {
                    continue;
                }
            }
            return (rest, Some(minutes.map(|m| if minus { -m } else { m })));
        }
    }
    // 06:00+09:00, and with a minus only after a T: 06:00-08:00 is a span.
    for at in (2..c.len()).filter(|i| c[*i] == ':' && digits(i - 2) == 2 && digits(i + 1) == 2) {
        let sign = if c.get(at + 3) == Some(&':') && digits(at + 4) == 2 { at + 6 } else { at + 3 };
        let minus = c.get(sign) == Some(&'-') && at > 2 && c[at - 3] == 't';
        if (minus || c.get(sign) == Some(&'+')) && [2, 4].contains(&digits(sign + 1)) {
            let (minutes, end) = read(sign + 1);
            return (without(sign, end), Some(minutes.map(|m| if minus { -m } else { m })));
        }
    }
    (c.into_iter().collect(), None)
}

/// The day and the time a phrase gives, in UTC when it tells how far its time is from it. `all` is what the text says for all its times.
fn when_in(s: &str, near: NaiveDate, all: Option<i32>) -> When {
    let (rest, zone) = distance(s);
    let (mut out, local) = read_when(&rest, near);
    let zone = if out.utc { None } else { zone.or(if local { None } else { all.map(Some) }) };
    match zone {
        Some(Some(minutes)) => {
            if let (Some(d), Some((h, m))) = (out.day, out.time)
                && let Some(t) = d.and_hms_opt(h, m, 0)
            {
                let t = t - chrono::Duration::minutes(minutes.into());
                out = When { day: Some(t.date()), time: Some((t.hour(), t.minute())), utc: true };
            }
        }
        Some(None) => out.time = None,
        None => {}
    }
    out
}

/// The day and the time as they stand, and whether the time is said to be local. What can be read two ways is left out: `05/06`, and `6시` without the half of the day.
/// A day without a year is the one nearest to `near`.
fn read_when(s: &str, near: NaiveDate) -> (When, bool) {
    let mut b = bits(s);
    let n = |b: &[Bit], i: usize| match b.get(i) { Some(N(x)) if x.len() <= 9 => x.parse::<u32>().ok(), _ => None };
    let size = |b: &[Bit], i: usize| match b.get(i) { Some(N(x)) => x.len(), _ => 0 };
    let word = |b: &[Bit], i: usize| match b.get(i) { Some(W(w)) => w.clone(), _ => String::new() };
    let sep = |b: &[Bit], i: usize| match b.get(i) { Some(S(c)) => Some(*c), _ => None };
    let close = |y: u32| (y as i32 - near.year()).abs() <= 3;
    let mut out = When::default();
    let mut day: Option<(Option<u32>, u32, u32, Range<usize>)> = None;
    let mut time: Option<(u32, u32)> = None;
    // The word after the time that says whose time it is.
    let mut said: Option<String> = None;

    for i in 0..b.len() {
        // The year after a day, when it is one and not the hour: `31 Dec 2026`, `31 Dec 2100LT`.
        let year = |at: usize| -> Option<(u32, usize)> {
            let marked = matches!(sep(&b, at), Some('-' | '/' | '\'' | ',' | '.'));
            let at = at + usize::from(marked);
            let y = n(&b, at)?;
            let y = if size(&b, at) == 4 { y } else if size(&b, at) == 2 && marked && sep(&b, at - 1) != Some(',') { 2000 + y } else { return None };
            (close(y) && !AFTER_TIME.contains(&word(&b, at + 1).as_str())).then_some((y, at + 1))
        };
        let skip = |at: usize| at + usize::from(matches!(sep(&b, at), Some('-' | '/' | ',' | '.')));
        if let (Some(y), 4, Some(c @ ('-' | '/' | '.')), Some(m), Some(d)) = (n(&b, i), size(&b, i), sep(&b, i + 1), n(&b, i + 2), n(&b, i + 4))
            && sep(&b, i + 3) == Some(c)
        {
            day = Some((Some(y), m, d, i..i + 5));
        } else if let (Some(m), Some('월' | '月'), Some(d), Some('일' | '日')) = (n(&b, i), word(&b, i + 1).chars().next(), n(&b, i + 2), word(&b, i + 3).chars().next()) {
            let y = if i >= 2 && matches!(word(&b, i - 1).chars().next(), Some('년' | '年')) { n(&b, i - 2) } else { None };
            // The word after the day can hold the half of the day, so it stays.
            day = Some((y, m, d, if y.is_some() { i - 2 } else { i }..i + 3));
        } else if let Some(d) = n(&b, i).filter(|_| size(&b, i) <= 2) {
            let at = skip(i + 1 + usize::from(["st", "nd", "rd", "th"].contains(&word(&b, i + 1).as_str())));
            if let Some(m) = month(&word(&b, at)) {
                let y = year(at + 1);
                day = Some((y.map(|y| y.0), m, d, i..y.map_or(at + 1, |y| y.1)));
            } else if let (Some(c @ ('/' | '-' | '.')), Some(e)) = (sep(&b, i + 1), n(&b, i + 2).filter(|_| size(&b, i + 2) <= 2)) {
                let y = if sep(&b, i + 3) == Some(c) { year(i + 3) } else { None };
                let (m, d) = if d > 12 { (e, d) } else { (d, e) };
                // Both can be the month: nothing is guessed.
                let sure = m <= 12 && d > 12 && (c == '/' || y.is_some());
                if sure {
                    day = Some((y.map(|y| y.0), m, d, i..y.map_or(i + 3, |y| y.1)));
                }
            }
        } else if size(&b, i) == 6 {
            // 310600LT Dec
            let at = skip(i + 1 + usize::from(AFTER_TIME.contains(&word(&b, i + 1).as_str())));
            if let (Some(m), Some(x)) = (month(&word(&b, at)), n(&b, i)) {
                let y = year(at + 1);
                time = Some((x / 100 % 100, x % 100));
                said = Some(word(&b, i + 1));
                day = Some((y.map(|y| y.0), m, x / 10000, i..y.map_or(at + 1, |y| y.1)));
            }
        } else if let Some(m) = month(&word(&b, i))
            && let Some(d) = n(&b, i + 1).filter(|_| size(&b, i + 1) <= 2)
        {
            let at = i + 2 + usize::from(["st", "nd", "rd", "th"].contains(&word(&b, i + 2).as_str()));
            let y = year(at);
            day = Some((y.map(|y| y.0), m, d, i..y.map_or(at, |y| y.1)));
        }
        if day.is_some() {
            break;
        }
    }
    if let Some((_, _, _, r)) = &day {
        b.splice(r.clone(), [S(' ')]);
    }

    for i in 0..b.len() {
        if time.is_some() {
            break;
        }
        let Some(h) = n(&b, i) else {
            if word(&b, i) == "noon" {
                time = Some((12, 0));
            }
            continue;
        };
        let half = |at: usize| match word(&b, at).as_str() { "am" => Some(false), "pm" => Some(true), _ => None };
        let of_day = |h: u32, m: u32, pm: Option<bool>| match pm {
            Some(pm) => (1..=12).contains(&h).then_some((h % 12 + if pm { 12 } else { 0 }, m)),
            None => Some((h, m)),
        };
        let before = if i > 0 { word(&b, i - 1) } else { String::new() };
        let east = if before.ends_with("오후") || before.ends_with("午後") || before.ends_with("下午") { Some(true) } else if before.ends_with("오전") || before.ends_with("午前") || before.ends_with("上午") { Some(false) } else { None };
        let next = word(&b, i + 1);
        if size(&b, i) <= 2 && sep(&b, i + 1) == Some(':') && size(&b, i + 2) == 2 {
            time = of_day(h, n(&b, i + 2).unwrap_or(99), half(i + 3).or(half(i + 5)).or(east));
        } else if size(&b, i) <= 2 && half(i + 1).is_some() {
            time = of_day(h, 0, half(i + 1));
        } else if size(&b, i) <= 2 && matches!(next.chars().next(), Some('시' | '時' | '点')) {
            let m = if matches!(word(&b, i + 3).chars().next(), Some('분' | '分')) { n(&b, i + 2).unwrap_or(0) } else { 0 };
            if east.is_some() || h > 12 || (size(&b, i) == 2 && h < 10) {
                time = of_day(h, m, east);
            }
        } else if size(&b, i) == 4 && !NOT_TIME.contains(&next.as_str()) && sep(&b, i + 1) != Some('%') {
            time = Some((h / 100, h % 100));
        } else if size(&b, i) == 2 && ["h", "hrs", "lt"].contains(&next.as_str()) {
            time = Some((h, 0));
        }
        time = time.filter(|t| (t.0 < 24 && t.1 < 60) || *t == (24, 0));
        if time.is_some() {
            let mut at = i + 1;
            loop {
                match b.get(at) {
                    Some(S(':')) => at += 2,
                    Some(S(_)) => at += 1,
                    Some(W(w)) if ["h", "hr", "hrs", "hours", "am", "pm"].contains(&w.as_str()) => at += 1,
                    _ => break,
                }
            }
            said = Some(word(&b, at));
        }
    }
    let any = |of: &[&str]| b.iter().any(|x| matches!(x, W(w) if of.contains(&w.as_str())));
    let own = said.unwrap_or_default();
    let local = !UTC.contains(&own.as_str()) && (LOCAL.contains(&own.as_str()) || any(&LOCAL));
    out.utc = !local && (UTC.contains(&own.as_str()) || any(&UTC));
    out.day = day.and_then(|(y, m, d, _)| match y {
        Some(y) => NaiveDate::from_ymd_opt(y as i32, m, d),
        None => (near.year() - 1..=near.year() + 1).filter_map(|y| NaiveDate::from_ymd_opt(y, m, d)).min_by_key(|x| (*x - near).num_days().abs()),
    });
    if time == Some((24, 0)) {
        time = Some((0, 0));
        out.day = out.day.and_then(|d| d.checked_add_days(Days::new(1)));
    }
    out.time = time;
    (out, local)
}

/// What the cell takes, null when the time or the day is missing and the person has to write it.
fn time_value(w: &When) -> (Value, String) {
    match (w.day, w.time) {
        (Some(d), Some((h, m))) => {
            let z = if w.utc { "Z" } else { "" };
            (json!(format!("{d}T{h:02}:{m:02}{z}")), format!("{d} {h:02}:{m:02}{}", if w.utc { " UTC" } else { "" }))
        }
        (Some(d), None) => (Value::Null, d.to_string()),
        _ => (Value::Null, String::new()),
    }
}

// ---------- checking one value against the text

struct Checked {
    /// As the sheet takes it.
    value: Value,
    shown: String,
    at: Range<usize>,
    sure: bool,
    /// The number of the text it was read from.
    num: Option<usize>,
}

/// Counted in thousands, so `8.200` is hardly eight.
const THOUSANDS: [&str; 10] = ["qty", "total", "dwt", "grain", "bale", "gt", "suez", "panama", "load_rate", "discharge_rate"];

/// One value of the model. `None` when the text does not bear it out.
fn checked(text: &Text, kind: Of, key: &str, value: &str, quote: &str, ports: &[String], near: NaiveDate) -> Option<Checked> {
    let value = value.trim();
    let sure = |value: Value, shown: String, at: Range<usize>| Some(Checked { value, shown, at, sure: true, num: None });
    match kind {
        Note => {
            let (r, v) = text.find(quote, |r| Some(clip(&text.slice(r), 300)))?;
            sure(json!(v), v, r)
        }
        Time => {
            let (r, w) = text.find(quote, |r| Some(when_in(&text.slice(r), near, text.zone)).filter(|w| w.day.is_some() || w.time.is_some()))?;
            let (v, shown) = time_value(&w);
            let shown = if shown.is_empty() { clip(&text.slice(&r), 60) } else { shown };
            sure(v, shown, r)
        }
        Number(..) | Percent | Amount => {
            let own = figures(&value.chars().map(fold).collect::<Vec<_>>());
            let meant = value.parse::<f64>().ok().or_else(|| own.first().map(|n| n.x[0]))?;
            let (low, high) = match kind { Number(a, b) => (a, b), Percent => (0.0, 99.999), _ => (-1e12, 1e12) };
            let is = |x: f64, y: f64| (x - y).abs() < 1e-9 * y.abs().max(1.0);
            let bears = |n: &Num| {
                // The model may give 25 of `25k`, and feet or metres of a draft.
                let whole = n.x.iter().copied().find(|x| is(*x, meant.abs())).or_else(|| n.x.iter().copied().find(|x| n.scale > 1.0 && is(*x, meant.abs() * n.scale)));
                whole.or_else(|| n.feet.filter(|m| key == "draft" && ((meant - m).abs() < 0.06 || (meant - n.x[0]).abs() < 0.06 || own.first().is_some_and(|o| is(o.x[0], n.x[0])))).map(|_| n.x[0]))
            };
            let (mut r, (i, x)) = text.find(quote, |r| text.nums.iter().enumerate().filter(|(_, n)| n.start < r.end && n.end > r.start).find_map(|(i, n)| bears(n).map(|x| (i, x))))?;
            let n = &text.nums[i];
            r.end = r.end.max(n.end);
            let (kept, sure) = match key {
                "grain" | "bale" if is(x, n.big()) => text.room(i),
                "draft" => text.draft(i),
                _ if kind == Amount => {
                    let (less, sure) = text.minus(n);
                    let less = (less && sure) || meant < 0.0;
                    (if less { -x } else { x }, !(n.dots && is(x, n.x[0])) || text.amount(i) == (x, true))
                }
                _ => (x, !(n.dots && is(x, n.x[0]) && THOUSANDS.contains(&key))),
            };
            if !(low..=high).contains(&kept) {
                return None;
            }
            let shown = format!("{}{}", plain_number(kept), if kind == Percent { "%" } else { "" });
            Some(Checked { value: json!(kept), shown, at: r, sure, num: Some(i) })
        }
        Port => {
            let (r, ()) = text.find(quote, |r| (holds(&text.slice(r), value) || port_name(ports, value).is_some()).then_some(()))?;
            let v = port_name(ports, value).unwrap_or_else(|| clip(value, 60));
            sure(json!(v), v, r)
        }
        Words | Fuel | Currency | Unit => {
            let (r, ()) = text.find(quote, |r| holds(&text.slice(r), value).then_some(()))?;
            let v = match kind {
                Fuel => fuel_name(value)?,
                Currency => currency(value)?,
                Unit => unit_name(value),
                _ => clip(value, 80),
            };
            sure(json!(v), v, r)
        }
    }
}

// ---------- the model

fn prompt(kind: &str) -> &'static str {
    match kind {
        "cargo" => "You read the enquiry of a charterer or broker for a tramp ship and point at the values an estimate needs.
Give one `group` number, from 1, for each cargo; cargoes with their own ports or quantity are separate.
Keys: start = the port where the ship is or opens. account = the charterer. name = the cargo. load, discharge = the ports. qty = the quantity without its tolerance. unit = its unit. currency = the currency of the freight. rate = freight for one ton. total = a lump sum freight instead of a rate. address = address commission in %, broker = brokerage in %, tax = freight tax in %. load_rate, discharge_rate = tons a day of loading and discharging. terms_text = who pays for loading and discharging, such as FIO. note = anything else worth keeping, one item for each: the tolerance such as 10% MOLOO, laytime terms such as SHEX, laycan, restrictions.",
        "vessel" => "You read the description of a ship and point at its particulars, speeds and daily fuel use.
Use `group` 0 for the ship itself: name, type, dwt, draft (metres), tpc, built (year), grain and bale (the room of the holds), gt, suez and panama (canal net tonnage).
Use `group` 1, 2 and so on for each set of speeds, such as full speed and eco speed, at most 5: ballast and laden = the speeds in knots. main_ballast, main_laden, main_idle, main_work = tons a day of the main fuel at sea in ballast, at sea laden, idle in port and working in port. main_fuel = its kind. aux_fuel, aux_sea, aux_idle, aux_work = the same for the second fuel, such as MGO of the generators. The keys with `zone` are only for figures the text gives for emission control areas.",
        "charge" => "You read the proforma or final port disbursement account of an agent and point at every amount.
Use `group` 1. Give one item for each line of the account that has its own amount. The key is the kind of the line: pilot = pilotage. tug = towage. dues = port, light, tonnage, canal and berth dues, wharfage and mooring. agency = agency fee and the agent's own expenses. other = everything else. `name` = the words of the line as printed, `currency` = the ISO code of its amount.
Give the grand total of the account with key total, never as a line, and leave out subtotals. agent = the name of the agent.",
        _ => "You read a message from a ship's master or an agent and point at what really happened at each port.
Give one `group` number, from 1, for each call at a port, with the key port for the port.
Keys: arrived = the time of arrival. sailed = the time of departure. rob_in, rob_out = fuel remaining on board at arrival and at departure. took_qty = fuel received there, took_price = its price for one ton. miles = the distance steamed to this port. zone_miles = the part of it inside emission control areas. idle = days waiting. For the keys rob_in, rob_out, took_qty and took_price put the kind of fuel in `fuel`.
Only what has happened: leave out ETA, ETD and other plans. For a time the quote must hold the day and the hour as they are written.",
    }
}

const HOW: &str = "\nFor each item: `value` is the value; numbers without grouping and with a point for decimals, names as they are written. `quote` is the shortest piece of the text, copied letter by letter, that holds the value and shows what it is. Never put a value that is not in its quote, never work anything out, and leave out what the text does not say. `known_ports` are names the sheet knows: when a port is clearly one of them written in another way, give the name of the list as the value.";
const FROM_FILE: &str = "\nThe text is a file. Put in `text` the lines of it that hold the values you give, copied letter by letter in their order, and take every quote from that `text`.";

fn schema(kind: &str, keys: Keys, file: bool) -> Value {
    let words = || json!({ "type": "string" });
    let mut item = json!({ "group": { "type": "integer" }, "key": { "type": "string", "enum": keys.iter().map(|k| k.0).collect::<Vec<_>>() }, "value": words(), "quote": words() });
    match kind {
        "charge" => (item["name"], item["currency"]) = (words(), words()),
        "record" => item["fuel"] = words(),
        _ => {}
    }
    let mut all = json!({ "items": { "type": "array", "items": ask::object(item) } });
    if file {
        all["text"] = words();
    }
    ask::object(all)
}

/// What of the answer the text bears out, and how much was dropped.
fn from_model(kind: &str, keys: Keys, text: &Text, answer: &Value, ports: &[String], near: &dyn Fn(Option<&str>) -> NaiveDate) -> (Vec<Found>, usize) {
    let mut out: Vec<Found> = vec![];
    let mut missed = 0;
    let items: Vec<&Value> = answer["items"].as_array().into_iter().flatten().take(ITEMS).collect();
    for it in &items {
        let (key, value, quote) = (it["key"].as_str().unwrap_or_default(), it["value"].as_str().unwrap_or_default(), it["quote"].as_str().unwrap_or_default());
        let group = it["group"].as_i64().unwrap_or(1).clamp(0, 20) as usize;
        let port = || items.iter().find(|p| p["key"] == "port" && p["group"] == it["group"]).and_then(|p| p["value"].as_str());
        let Some(what) = of(keys, key) else { missed += 1; continue };
        let Some(Checked { value: v, shown, at, sure, num }) = checked(text, what, key, value, quote, ports, near(if what == Time { port() } else { None })) else { missed += 1; continue };
        let mut more = Map::new();
        if kind == "charge" && what == Amount {
            let name = it["name"].as_str().filter(|n| holds(&text.cs.iter().collect::<String>(), n)).map(|n| clip(n, 60)).unwrap_or_default();
            more.insert("name".into(), json!(name));
        }
        if kind == "charge" && !matches!(what, Words) {
            let meant = currency(it["currency"].as_str().unwrap_or_default());
            more.insert("cur".into(), json!(num.map_or(meant.clone(), |n| text.money(&text.nums[n], meant.clone()))));
        }
        if ["rate", "total", "took_price"].contains(&key)
            && kind != "charge"
            && let Some(c) = num.and_then(|n| text.coin(&text.nums[n]))
        {
            more.insert("cur".into(), json!(c.1));
        }
        if FUELLED.contains(&key) {
            let Some(fuel) = fuel_name(it["fuel"].as_str().unwrap_or_default()) else { missed += 1; continue };
            more.insert("fuel".into(), json!(fuel));
        }
        missed += usize::from(!push(&mut out, what, Found { group, key: key.into(), value: v, shown, at, more, sure }));
    }
    (out, missed)
}

const FUELLED: [&str; 4] = ["rob_in", "rob_out", "took_qty", "took_price"];

/// Only the first of a kind counts, but for notes and amounts. False when another value of the same kind is dropped.
fn push(out: &mut Vec<Found>, what: Of, f: Found) -> bool {
    let first = out.iter().find(|o| o.group == f.group && o.key == f.key && o.more.get("fuel") == f.more.get("fuel"));
    match first {
        Some(o) if !matches!(what, Note | Amount) => o.value == f.value || ["name", "account", "agent", "terms_text", "port"].contains(&f.key.as_str()),
        _ => {
            out.push(f);
            true
        }
    }
}

// ---------- the rules without the model

struct Rules<'a> {
    text: &'a Text,
    out: Vec<Found>,
    missed: usize,
}

impl std::ops::Deref for Rules<'_> {
    type Target = Text;
    fn deref(&self) -> &Text {
        self.text
    }
}

const PER_DAY: [&str; 9] = ["pwwd", "per day", "/day", "a day", "pd ", "/d ", "per wwd", "pwwd", "daily"];
const PER_TON: [&str; 8] = ["pmt", "p/mt", "/mt", "per mt", "per ton", "/ton", "/t", "톤당"];

/// What a percentage is of, by the label nearest to it, and whether the label is a plain one.
fn share(s: &str, last: bool) -> Option<(&'static str, bool)> {
    let of = |all: &[(&'static str, &[&str])]| {
        let found = all.iter().flat_map(|(key, words)| words.iter().filter_map(|w| if last { s.rfind(w) } else { s.find(w) }).map(|at| (at, *key)));
        if last { found.max_by_key(|f| f.0) } else { found.min_by_key(|f| f.0) }.map(|f| f.1)
    };
    let plain = of(&[
        ("note", &["molo", "molco", "more or less", "chopt", "+/-", "과부족"]), ("address", &["adcom", "addcom", "add com", "add. com", "address", "주소"]), ("tax", &["tax", "운임세"]), ("broker", &["brok", "중개"]),
    ]);
    plain.map(|k| (k, true)).or_else(|| of(&[("broker", &["comm", "수수료"])]).map(|k| (k, false)))
}

impl<'a> Rules<'a> {
    fn new(text: &'a Text) -> Self {
        Rules { text, out: vec![], missed: 0 }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_as(&mut self, sure: bool, group: usize, key: &str, value: Value, shown: String, at: Range<usize>, more: Map<String, Value>) {
        let what = if ["note"].contains(&key) { Note } else if CHARGE[..5].iter().any(|k| k.0 == key) { Amount } else { Words };
        let kept = push(&mut self.out, what, Found { group, key: key.into(), value, shown, at, more, sure });
        self.missed += usize::from(!kept);
    }

    fn add(&mut self, group: usize, key: &str, value: Value, shown: String, at: Range<usize>, more: Map<String, Value>) {
        self.add_as(true, group, key, value, shown, at, more);
    }

    fn add_number(&mut self, sure: bool, group: usize, key: &str, x: f64, at: Range<usize>, more: Map<String, Value>) {
        self.add_as(sure, group, key, json!(x), plain_number(x), at, more);
    }

    fn add_note(&mut self, at: Range<usize>) {
        let s = clip(&self.text.slice(&at), 300);
        self.add(1, "note", json!(s), s, at, Map::new());
    }

    fn ports(&self, ports: &[String]) -> Vec<(usize, usize, String)> {
        let mut names: Vec<&String> = ports.iter().filter(|p| p.chars().count() > 2).collect();
        names.sort_by_key(|p| std::cmp::Reverse(p.chars().count()));
        let mut found: Vec<(usize, usize, String)> = vec![];
        for name in names {
            let n = name.chars().count();
            for at in self.places(name) {
                if !found.iter().any(|f| at < f.1 && f.0 < at + n) {
                    found.push((at, at + n, name.clone()));
                }
            }
        }
        found.sort_by_key(|f| f.0);
        found
    }

    /// A port the sheet does not know, before or after a `to`: shown, but not picked.
    fn stranger(&mut self, key: &str, from: usize, to: usize) {
        let name = self.text.slice(&(from..to));
        let stop = ["open", "trip", "delivery", "redelivery", "bound", "cargo", "bulk", "tons", "prompt", "max", "ready", "subject", "the", "charterers", "owners", "follow", "load", "discharge"];
        if name.chars().count() >= 3 && !stop.contains(&name.to_lowercase().as_str()) && !self.out.iter().any(|f| f.key == key) {
            self.add_as(false, 1, key, json!(name), name, from..to, Map::new());
        }
    }

    fn cargo_ports(&mut self, ports: &[String]) {
        let found = self.ports(ports);
        let mut guessed = None;
        for (i, (a, b, name)) in found.iter().enumerate() {
            let last = if i > 0 { found[i - 1].1 } else { 0 };
            let from = a.saturating_sub(24).max(self.line(*a).start).max(last);
            let (lead, tail) = (self.near(from..*a), self.after(*b, 24));
            let words = words_of(&lead);
            let starts = |w: &str, cues: &[&str]| cues.iter().any(|c| w.starts_with(c));
            const OPEN: &[&str] = &["open", "공선"];
            const LOAD: &[&str] = &["load", "pol", "적하", "선적"];
            const DISCHARGE: &[&str] = &["disch", "disport", "pod", "unload", "양하"];
            let has = |cues: &[&str]| words.iter().any(|w| starts(w, cues));
            let to = words.last() == Some(&"to") && lead.trim_end().ends_with("to") || lead.trim_end().ends_with(['→', '>']) || tail.starts_with("까지") || tail.starts_with("으로") || tail.starts_with('로');
            let dash = lead.trim_end().ends_with(['/', '-']);
            let strange = words.last().is_some_and(|w| w.chars().count() >= 3 && month(w).is_none() && !starts(w, &["port", "opt"]) && !starts(w, OPEN) && !starts(w, LOAD) && !starts(w, DISCHARGE));
            let loaded = self.out.iter().any(|f| f.key == "load");
            let named = !to && !has(OPEN) && !has(DISCHARGE) && has(LOAD);
            // A port taken for the first one gives way to the one that is called so.
            if named
                && let Some(f) = self.out.iter_mut().find(|f| f.key == "load" && Some(f.at.start) == guessed)
            {
                f.key = "discharge".into();
            }
            let loaded = loaded && !(named && guessed.take().is_some());
            let (key, sure) = match () {
                () if to => ("discharge", true),
                () if ["from", "ex"].iter().any(|w| words.last() == Some(w)) || tail.starts_with("에서") => ("load", true),
                () if dash && strange => ("discharge", loaded),
                () if has(OPEN) => ("start", true),
                () if has(DISCHARGE) => ("discharge", true),
                () if has(LOAD) => ("load", true),
                () if self.out.iter().any(|f| ["load", "discharge"].contains(&f.key.as_str()) && f.value == name.as_str()) => continue,
                () if !loaded => ("load", true),
                () => ("discharge", true),
            };
            if to && let Some(end) = lead.trim_end().strip_suffix("to").map(|l| from + l.trim_end().chars().count()).filter(|_| words.len() > 1) {
                let first = self.low[..end].iter().rposition(|c| !c.is_alphabetic()).map_or(0, |i| i + 1);
                self.stranger("load", first, end);
            }
            if key == "load" && !loaded && !has(LOAD) && words.last() != Some(&"from") {
                guessed = Some(*a);
            }
            self.add_as(sure, 1, key, json!(name), name.clone(), *a..*b, Map::new());
            // `Taboneo to` a port that is not known.
            if tail.starts_with(" to ") && found.get(i + 1).is_none_or(|n| n.0 != b + 4) {
                let end = b + 4 + self.low[b + 4..].iter().take_while(|c| c.is_alphabetic()).count();
                self.stranger("discharge", b + 4, end);
            }
        }
        // One port alone can be either.
        if !self.out.iter().any(|f| f.key == "discharge" && f.sure)
            && let Some(f) = self.out.iter_mut().find(|f| f.key == "load" && Some(f.at.start) == guessed)
        {
            f.sure = false;
        }
    }

    fn shares(&mut self) {
        let is = |t: &Text, n: &Num| t.after(n.end, 3).trim_start().starts_with('%');
        let marks = [',', ';', '+', '/'];
        for line in self.lines() {
            let mut first = None;
            for i in 0..self.nums.len() {
                let n = &self.nums[i];
                if !line.contains(&n.start) || !is(self.text, n) {
                    continue;
                }
                let end = n.end + self.after(n.end, 3).chars().position(|c| c == '%').unwrap_or(0) + 1;
                let lead = self.near(self.since(i)..n.start);
                // The sign of `+/- 10%` parts nothing.
                let from = if lead.trim_end().ends_with("+/-") { 0 } else { lead.rfind(marks).map_or(0, |at| at + 1) };
                let lead = &lead[from..];
                let follow: String = self.near(end..line.end).chars().take_while(|c| !c.is_ascii_digit() && !marks.contains(c)).collect();
                let (before, after) = (share(lead, true), share(&follow, false));
                // `adcom 3.75%` or `3.75% adcom`: the first of the line shows which way it is written.
                let leads = *first.get_or_insert(before.is_some_and(|b| b.1) || after.is_none() && before.is_some());
                let (one, other) = if leads { (before, after) } else { (after, before) };
                let Some((key, plain)) = one.filter(|k| k.1).or(other.filter(|k| k.1)).or(one).or(other) else { continue };
                let (x, a) = (n.within(&(0.0..100.0)), n.start);
                if key == "note" {
                    let led = one == before && before.is_some();
                    let from = if let Some(at) = lead.rfind("+/-") { a - lead[at..].chars().count() } else if led { a - lead.trim_start_matches('%').trim_start().chars().count() } else { a };
                    self.add_note(from..if led { end } else { end + follow.trim_end().chars().count() });
                    continue;
                }
                let Some(x) = x else { self.missed += 1; continue };
                // A total of all commissions belongs to no one key.
                let all = !plain && [lead, follow.as_str()].iter().any(|s| ["total", "ttl", "총"].iter().any(|w| s.contains(w)));
                self.add_as(!all, 1, key, json!(x), format!("{}%", plain_number(x)), a..end, Map::new());
            }
        }
    }

    fn cargo(&mut self, ports: &[String]) {
        self.cargo_ports(ports);
        let mut rates = vec![];
        if let Some(at) = ["l/d", "load/disch"].iter().find_map(|w| self.places(w).first().copied()) {
            rates = self.nums.iter().filter(|n| n.start > at && n.start < at + 60).filter_map(|n| Some((n.start, n.end, n.within(&(100.0..1e6))?))).take(2).collect();
            if let [(a, b, x), (c, d, y)] = rates[..] {
                self.add_number(true, 1, "load_rate", x, a..b, Map::new());
                self.add_number(true, 1, "discharge_rate", y, c..d, Map::new());
            }
        }
        self.shares();
        let text = self.text;
        for n in &text.nums {
            let (tail, word) = (self.after(n.end, 26), self.next_word(n.end));
            if tail.trim_start().starts_with('%') {
                continue;
            }
            let coin = text.coin(n);
            let (from, to) = coin.map_or((n.start, n.end), |c| (n.start.min(c.0.start), n.end.max(c.0.end)));
            let rest = self.after(to, 26);
            let rest = rest.trim_start();
            let lead = self.before(from, 24);
            let each = PER_TON.iter().any(|w| rest.starts_with(w)) || self.before(from, 6).contains("톤당");
            if coin.is_some() || each {
                let lump = rest.starts_with("lump") || rest.starts_with("lsum") || self.before(from, 16).contains("lump");
                if !each && !lump && (PER_DAY.iter().any(|w| format!("{rest} ").contains(w)) || ["dem", "des", "hire"].iter().any(|w| words_of(&lead).iter().any(|l| l.starts_with(w)))) {
                    continue;
                }
                let code = coin.map(|c| c.1).filter(|c| *c != EITHER);
                let most = if coin.is_some_and(|c| c.1 == EITHER || SMALL.contains(&c.1)) { 1e8 } else { 2000.0 };
                let x = if lump { Some(n.big()) } else { n.within(&(f64::MIN_POSITIVE..most)) };
                // `USD 1.2M` is not written out.
                let Some(x) = x.filter(|_| word != "m") else {
                    self.missed += usize::from(each || lump || word == "m");
                    continue;
                };
                let told = each || lump || ["freight", "frt", "rate", "idea", "운임"].iter().any(|w| lead.contains(w));
                let mut more = Map::new();
                more.extend(code.map(|c| ("cur".to_string(), json!(c))));
                let had = self.out.len();
                // `2,500` read as 2.5 only because it would be too dear.
                let plain = n.dots || x == n.x[0];
                self.add_number(told && plain && coin.is_none_or(|c| c.1 != EITHER), 1, if lump { "total" } else { "rate" }, x, from..to, more);
                if let Some(cur) = code.filter(|_| self.out.len() > had) {
                    self.add_as(told, 1, "currency", json!(cur), cur.into(), from..to, Map::new());
                }
                continue;
            }
            let ton = ["mt", "mts", "t", "ton", "tons", "tonnes", "톤", "吨", "トン"].contains(&word.as_str());
            if ton
                && let Some(x) = n.within(&(500.0..1e8))
                && !PER_DAY.iter().any(|w| tail.contains(w))
                && !rates.iter().any(|r| r.0 == n.start)
            {
                let end = n.end + tail.find(&word).map_or(0, |i| tail[..i].chars().count()) + word.chars().count();
                // `25,000/30,000 mt` gives the least and the most.
                let lead: Vec<char> = lead.trim_end().chars().rev().collect();
                let span = matches!(lead.first(), Some('/' | '-' | '~')) && lead.iter().skip(1).find(|c| **c != ' ').is_some_and(|c| c.is_ascii_digit() || *c == 'k');
                self.add_number(!span, 1, "qty", x, n.start..end, Map::new());
            }
        }
        for w in ["shinc", "shex", "fhex", "fhinc", "sshex", "sshinc"] {
            if let Some(at) = self.places(w).first() {
                self.add_note(*at..at + w.len());
            }
        }
    }

    fn vessel(&mut self) {
        let of_ship: [(&str, &[&str], Range<f64>); 9] = [
            ("dwt", DWT, 100.0..1e6), ("draft", &["draft", "draught", "흘수"], 0.5..90.0), ("tpc", &["tpc"], 0.5..500.0), ("built", &["built", "blt", "건조"], 1900.0..2100.0),
            ("gt", &["gt", "grt", "총톤수"], 50.0..1e6), ("grain", &["grain"], 500.0..1e8), ("bale", &["bale"], 500.0..1e8), ("suez", &["scnt", "suez"], 50.0..1e6), ("panama", &["pcnt", "panama"], 50.0..1e6),
        ];
        let text = self.text;
        for (key, labels, range) in of_ship {
            let fits = |n: &Num| n.within(&range).is_some() && (key == "draft" || n.feet.is_none());
            let Some((at, i, sure)) = text.labelled(labels, fits) else { continue };
            let (x, clear) = match key {
                "draft" => text.draft(i),
                "grain" | "bale" => text.room(i),
                _ => text.nums[i].within(&range).map(|x| (x, text.nums[i].dots || x == text.nums[i].x[0])).unwrap_or_default(),
            };
            self.add_number(sure && clear, 0, key, x, at, Map::new());
        }
        for line in self.lines() {
            let nums: Vec<(usize, usize, f64)> = self.nums.iter().filter(|n| line.contains(&n.start)).map(|n| (n.start, n.end, n.x[0])).collect();
            let fast: Vec<usize> = (0..nums.len()).filter(|i| ["kn", "kts", "kt", "knots", "knot", "노트"].contains(&self.next_word(nums[*i].1).as_str()) && nums[*i].2 <= 40.0).collect();
            let kind = |s: &str| {
                let last = |words: [&str; 3]| words.iter().filter_map(|w| s.rfind(w)).max();
                match (last(["ballast", "공선", "(b)"]), last(["laden", "만선", "(l)"])) {
                    (None, None) => None,
                    (b, l) => Some(if b > l { ("ballast", "main_ballast") } else { ("laden", "main_laden") }),
                }
            };
            // `Laden 12.5 kn` or `12.5 kn laden`: the first speed of the line shows which way it is written.
            let leads = fast.first().is_some_and(|i| kind(&self.near(line.start..nums[*i].0)).is_some());
            for (k, i) in fast.iter().enumerate() {
                let stop = fast.get(k + 1).map_or(line.end, |j| nums[*j].0);
                let from = if k == 0 { line.start } else { nums[fast[k - 1]].0 };
                let Some((speed, burnt)) = kind(&self.near(if leads { from..nums[*i].0 } else { nums[*i].0..stop })) else { continue };
                self.add_number(true, 1, speed, nums[*i].2, nums[*i].0..nums[*i].1, Map::new());
                let day_use = nums.iter().skip(i + 1).find(|n| n.0 < stop && ["mt", "mts", "t", "tons", "톤"].contains(&self.next_word(n.1).as_str()) && n.2 < 999.0).copied();
                if let Some((a, b, x)) = day_use {
                    self.add_number(true, 1, burnt, x, a..b, Map::new());
                }
            }
        }
    }

    fn charge(&mut self) {
        let text = self.text;
        for line in self.lines() {
            let s = self.near(line.clone());
            // A percentage is no amount, and neither is 12.03.2026.
            let date = |n: &Num| {
                let s = self.near(n.start..n.end);
                s.matches('.').count() > 1 && s.split('.').skip(1).any(|p| p.chars().take_while(char::is_ascii_digit).count() != 3)
            };
            let Some(i) = (0..text.nums.len()).rev().find(|i| line.contains(&text.nums[*i].start) && !date(&text.nums[*i]) && !self.after(text.nums[*i].end, 3).trim_start().starts_with('%')) else { continue };
            let n = &text.nums[i];
            let first = text.nums.iter().find(|n| line.contains(&n.start)).unwrap_or(n);
            let start = text.coin(first).map_or(first.start, |c| if c.0.start > line.start { c.0.start.min(first.start) } else { first.start });
            let label = self.text.slice(&(line.start..start));
            let mut label = label.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
            for c in CODES {
                label = label.strip_suffix(c).map_or(label.clone(), |l| l.trim_end_matches(|c: char| !c.is_alphanumeric()).to_string());
            }
            let has = |words: &[&str]| words.iter().any(|w| s.contains(w));
            if s.contains("sub") || label.chars().filter(|c| c.is_alphabetic()).count() < 2 {
                continue;
            }
            let written = self.text.slice(&(n.start..n.end));
            let key = match () {
                () if has(&["total", "합계", "총액", "合計", "合计"]) => "total",
                () if has(&["pilot", "도선"]) => "pilot",
                () if has(&["tug", "towage", "예선"]) => "tug",
                () if has(&["agency", "agent", "대리점"]) => "agency",
                () if has(&["dues", "wharf", "berth", "mooring", "port charge", "항만", "입항료", "접안"]) => "dues",
                // Any line can end in a number: only what is written as an amount counts.
                () if written.contains(',') || written.contains('.') || text.coin(n).is_some() => "other",
                () => continue,
            };
            let (x, clear) = text.amount(i);
            let (less, sure) = if key == "total" { (false, true) } else { text.minus(n) };
            let cur = text.money(n, None);
            let named = cur.is_some() || text.coins.is_empty();
            let mut more = Map::new();
            more.insert("name".into(), json!(clip(&label, 60)));
            more.insert("cur".into(), json!(cur));
            self.add_number(clear && sure && named, 1, key, if less { -x } else { x }, line.start..n.end, more);
        }
    }

    fn record(&mut self, ports: &[String], near: &dyn Fn(Option<&str>) -> NaiveDate) {
        let text = self.text;
        let names = self.ports(ports);
        let mut group = 0;
        let mut port: Option<String> = None;
        let mut key = "rob_in";
        for line in self.lines() {
            let s = self.near(line.clone());
            if let Some((a, b, name)) = names.iter().find(|p| line.contains(&p.0))
                && port.as_ref() != Some(name)
            {
                group += 1;
                port = Some(name.clone());
                self.add(group, "port", json!(name), name.clone(), *a..*b, Map::new());
            }
            let g = group.max(1);
            let place = |words: &[&str]| words.iter().filter_map(|w| s.find(w)).min().map(|i| line.start + s[..i].chars().count());
            let planned = |me: &Self, at: usize| ["eta", "etd", "etb", "예정"].iter().any(|w| me.near(line.start..at + 12).contains(w));
            let came = place(&["arrived", "arrival", "ata ", "eosp", "도착", "입항"]);
            let left = place(&["sailed", "departed", "departure", "atd ", "cosp", "출항"]);
            for (what, at, other) in [("arrived", came, left), ("sailed", left, came)] {
                let Some(at) = at.filter(|at| !planned(self, *at)) else { continue };
                let to = other.filter(|o| *o > at).unwrap_or(line.end);
                // In Korean the time comes before the word.
                let from = if other.is_none_or(|o| o > at) { line.start } else { at };
                let w = when_in(&self.text.slice(&(from..to)), near(port.as_deref()), text.zone);
                if w.day.is_some() {
                    let (v, shown) = time_value(&w);
                    self.add(g, what, v, shown, from..to, Map::new());
                }
                key = if what == "arrived" { "rob_in" } else { "rob_out" };
            }
            if came.is_some() && left.is_some() {
                key = "rob_in";
            }
            let took = ["received", "bunkered", "supplied", "stemmed", "수급", "보급", "받은"].iter().any(|w| s.contains(w));
            if took || s.contains("rob") || s.contains("재고") || s.contains("remaining") {
                // The rules do not read prices, and a price is no quantity.
                self.missed += text.nums.iter().filter(|n| line.contains(&n.start) && text.coin(n).is_some()).count();
                for fuel in ["vlsfo", "lsfo", "hsfo", "ifo", "ulsfo", "lsmgo", "mgo", "mdo", "lng"] {
                    for at in self.places(fuel).into_iter().filter(|at| line.contains(at)) {
                        let end = at + fuel.len();
                        let tons = |n: &&Num| text.coin(n).is_none();
                        let after = text.nums.iter().find(|n| n.start >= end && n.start <= end + 4).filter(tons);
                        let before = text.nums.iter().rev().find(|n| n.end <= at && at - n.end <= 5).filter(tons);
                        if let Some((r, n)) = after.map(|n| (at..n.end, n)).or(before.map(|n| (n.start..end, n))) {
                            let more = Map::from_iter([("fuel".to_string(), json!(fuel_name(fuel)))]);
                            // Tons are written with three decimals too: `640.500` can only be 640.5, `1.234` can be both.
                            let sure = !n.dots || n.x[1] > 2e4;
                            self.add_number(sure, g, if took { "took_qty" } else { key }, n.x[0], r, more);
                        }
                    }
                }
            }
            let run = text.nums.iter().find(|n| line.contains(&n.start) && ["nm", "miles", "마일"].contains(&self.next_word(n.end).as_str())).map(|n| (n.start..n.end, n.big()));
            if let Some((r, x)) = run {
                self.add_number(true, g, "miles", x, r, Map::new());
            }
        }
    }
}

// ---------- reading

enum Given {
    Text(String),
    File(Vec<u8>, &'static str),
}

fn given(args: &Value) -> Out<Given> {
    let words = |s: &str| {
        let s = s.replace("\r\n", "\n").replace('\r', "\n").trim().to_string();
        match s.chars().count() {
            0 => Err(user("error.nothing")),
            n if n > TEXT_TOP => Err(user("error.too_long")),
            _ => Ok(Given::Text(s)),
        }
    };
    let Some(data) = args["file"]["data"].as_str() else { return words(args["text"].as_str().unwrap_or_default()) };
    let data = data.rsplit(',').next().unwrap_or_default().trim();
    if data.len() / 4 * 3 > FILE_TOP + 3 {
        return Err(user("error.too_big"));
    }
    let bytes = BASE64_STANDARD.decode(data).map_err(|_| user("error.file_kind"))?;
    if bytes.len() > FILE_TOP {
        return Err(user("error.too_big"));
    }
    let head = &bytes[..bytes.len().min(1024)];
    if head.windows(5).any(|w| w == b"%PDF-") {
        return Ok(Given::File(bytes, "application/pdf"));
    }
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(Given::File(bytes, "image/png"));
    }
    if head.starts_with(&[0xff, 0xd8, 0xff]) {
        return Ok(Given::File(bytes, "image/jpeg"));
    }
    let wide = |two: fn([u8; 2]) -> u16| String::from_utf16(&bytes[2..].as_chunks::<2>().0.iter().map(|c| two(*c)).collect::<Vec<_>>()).ok();
    let text = match head {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => String::from_utf8(bytes).ok(),
    };
    let text = text.filter(|t| !t.contains('\0')).ok_or_else(|| user("error.file_kind"))?;
    words(text.trim_start_matches('\u{feff}'))
}

fn legs(view: Option<&Value>) -> Vec<&Value> {
    view.and_then(|v| v["body"]["legs"].as_array()).into_iter().flatten().collect()
}

/// The last time written down before this port, else the start of the voyage, else today.
fn near_day(view: Option<&Value>, port: Option<&str>) -> NaiveDate {
    let day = |ms: i64| DateTime::from_timestamp_millis(ms).unwrap_or_default().date_naive();
    let mut last = None;
    for l in legs(view) {
        if port.is_some_and(|p| l["port"].as_str().is_some_and(|q| squeezed(p) == squeezed(q))) && last.is_some() {
            break;
        }
        last = ["sailed", "arrived"].iter().find_map(|k| l["record"][k].as_i64()).or(last);
    }
    last.or(view.and_then(|v| v["body"]["start"].as_i64())).map_or_else(|| Utc::now().date_naive(), day)
}

/// The row of the voyage a call belongs to: the first of that port that still misses what was read, else the last of that port.
fn leg_of<'a>(view: Option<&'a Value>, port: &str, keys: &[&str]) -> Option<&'a Value> {
    let same: Vec<&Value> = legs(view).into_iter().filter(|l| l["port"].as_str().is_some_and(|p| squeezed(p) == squeezed(port))).collect();
    let time = keys.iter().find(|k| ["arrived", "sailed"].contains(k)).copied().unwrap_or("arrived");
    same.iter().find(|l| l["record"][time].is_null()).or(same.last()).copied()
}

fn old_of(kind: &str, f: &Found, view: Option<&Value>, leg: Option<&Value>) -> Value {
    match (kind, leg, view) {
        ("record", Some(l), _) => {
            let fuel = f.more.get("fuel").and_then(Value::as_str).unwrap_or_default();
            match f.key.as_str() {
                "took_qty" => l["record"]["took"][fuel]["qty"].clone(),
                "took_price" => l["record"]["took"][fuel]["price"].clone(),
                "rob_in" | "rob_out" => l["record"][&f.key][fuel].clone(),
                key => l["record"][key].clone(),
            }
        }
        ("vessel", _, Some(v)) if f.group == 0 => v["body"]["vessel"][&f.key].clone(),
        ("vessel", _, Some(v)) => {
            let set = &v["body"]["vessel"]["sets"][f.group - 1];
            set_place(&f.key).map_or(Value::Null, |(part, key)| if part.is_empty() { set[key].clone() } else { set[part][key].clone() })
        }
        _ => Value::Null,
    }
}

/// `main_zone_ballast` is `ballast` of `main_zone`.
fn set_place(key: &str) -> Option<(&'static str, &str)> {
    if ["ballast", "laden"].contains(&key) {
        return Some(("", key));
    }
    ["main_zone", "aux_zone", "main", "aux"].iter().find_map(|p| Some((*p, key.strip_prefix(p)?.strip_prefix('_')?)))
}

/// `args`: `{kind, text}` or `{kind, file: {name, data}}`. `view`: the sheet that is open. `ports`: the names of all ports.
pub fn read(app: &App, args: &Value, view: Option<&Value>, ports: &[String]) -> Rpc {
    let kind = args["kind"].as_str().unwrap_or_default();
    let keys = keys_of(kind)?;
    let near = |port: Option<&str>| near_day(view, port);
    let mut input = json!({ "known_ports": ports });
    if kind == "record" {
        input["ports_of_the_voyage"] = json!(legs(view).iter().map(|l| &l["port"]).collect::<Vec<_>>());
    }
    let (text, answer) = match given(args)? {
        Given::Text(s) => {
            input["text"] = json!(s);
            let answer = ask::words(app, &format!("{}{HOW}", prompt(kind)), &input, &schema(kind, keys, false)).map_err(|e| eprintln!("model: {e}")).ok();
            (s, answer)
        }
        Given::File(bytes, mime) => {
            let answer = ask::file(app, &format!("{}{HOW}{FROM_FILE}", prompt(kind)), &input, &bytes, mime, &schema(kind, keys, true)).map_err(|e| {
                eprintln!("model: {e}");
                user("error.ai")
            })?;
            let s: String = answer["text"].as_str().unwrap_or_default().chars().take(TEXT_TOP).collect();
            if s.trim().is_empty() {
                return Err(user("error.nothing_found"));
            }
            (s, Some(answer))
        }
    };
    let t = Text::new(&text);
    let (by, (found, missed)) = match &answer {
        Some(a) => ("ai", from_model(kind, keys, &t, a, ports, &near)),
        None => {
            let mut r = Rules::new(&t);
            match kind {
                "cargo" => r.cargo(ports),
                "vessel" => r.vessel(),
                "charge" => r.charge(),
                _ => r.record(ports, &near),
            }
            ("rule", (r.out, r.missed))
        }
    };
    let mut found = found;
    let missed = missed + settle(kind, &mut found, view);
    Ok(report(app, kind, view, &t, &text, by, found, missed))
}

/// An amount in the money of the voyage, `None` without a rate for it.
fn in_money(x: f64, cur: Option<&str>, view: Option<&Value>) -> Option<f64> {
    let body = &view?["body"];
    match cur {
        Some(c) if body["currency"] != c => body["rates"][c]["rate"].as_f64().filter(|r| *r > 0.0).map(|r| cents(x * r)),
        _ => Some(x),
    }
}

/// Leaves off what the sheet has no place for, and counts it as missed: prices in other money, and a second rate of work at one port.
fn settle(kind: &str, found: &mut Vec<Found>, view: Option<&Value>) -> usize {
    let mut missed = 0;
    if kind == "record" {
        found.retain_mut(|f| {
            let Some(cur) = f.more.get("cur").and_then(Value::as_str).map(String::from) else { return true };
            if view.is_none() || cur == EITHER {
                f.sure = false;
                return true;
            }
            let Some(x) = f.value.as_f64().and_then(|x| in_money(x, Some(&cur), view)) else { missed += 1; return false };
            (f.value, f.shown) = (json!(x), plain_number(x));
            f.more.remove("cur");
            true
        });
    }
    if kind == "cargo" {
        let price = |f: &Found| ["rate", "total"].contains(&f.key.as_str());
        let of = |found: &[Found], g: usize| {
            let get = |ok: &dyn Fn(&Found) -> bool| found.iter().find(|f| f.group == g && ok(f));
            get(&price).map(|p| p.more.get("cur").and_then(Value::as_str).filter(|c| *c != EITHER).or_else(|| get(&|f| f.key == "currency")?.value.as_str()).map(String::from))
        };
        let mut groups: Vec<usize> = found.iter().map(|f| f.group).collect();
        groups.sort_unstable();
        groups.dedup();
        let mut base: Option<Option<String>> = None;
        let mut rates: Vec<(&str, Value, Value)> = vec![];
        for g in groups {
            if let Some(cur) = of(found, g) {
                let base = base.get_or_insert_with(|| cur.clone());
                if cur.is_some() && cur != *base {
                    for f in found.iter_mut().filter(|f| f.group == g && (price(f) || f.key == "currency")) {
                        f.sure = false;
                        missed += usize::from(price(f));
                    }
                }
            }
            for (at, key) in [("load", "load_rate"), ("discharge", "discharge_rate")] {
                let get = |key: &str| found.iter().find(|f| f.group == g && f.key == key).map(|f| f.value.clone());
                let (Some(port), Some(rate)) = (get(at), get(key)) else { continue };
                match rates.iter().find(|r| r.0 == at && r.1 == port) {
                    Some(r) if r.2 != rate => {
                        found.iter_mut().filter(|f| f.group == g && f.key == key).for_each(|f| f.sure = false);
                        missed += 1;
                    }
                    Some(_) => {}
                    None => rates.push((at, port, rate)),
                }
            }
        }
    }
    missed
}

/// `field.start` is the time the voyage starts, not its port.
fn label(key: &str) -> String {
    format!("field.{}", if key == "start" { "open_port" } else { key })
}

#[allow(clippy::too_many_arguments)]
fn report(app: &App, kind: &str, view: Option<&Value>, t: &Text, text: &str, by: &str, found: Vec<Found>, missed: usize) -> Value {
    let id = |g: usize| if kind == "vessel" { if g == 0 { "v".into() } else { format!("s{g}") } } else { format!("g{}", g.max(1)) };
    let mut order: Vec<usize> = found.iter().map(|f| f.group).collect();
    order.sort_unstable();
    order.dedup();
    let (mut groups, mut items) = (vec![], vec![]);
    for g in order {
        let own: Vec<&Found> = found.iter().filter(|f| f.group == g).collect();
        let get = |key: &str| own.iter().find(|f| f.key == key).map(|f| f.shown.clone()).unwrap_or_default();
        let name = match kind {
            "cargo" => format!("{} {}", get("name"), get("qty")),
            "vessel" if g == 0 => get("name"),
            "vessel" => [get("ballast"), get("laden")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" / "),
            "charge" => get("agent"),
            _ => get("port"),
        };
        groups.push(json!({ "id": id(g), "name": name.trim() }));
        let seen: Vec<&str> = own.iter().map(|f| f.key.as_str()).collect();
        let leg = if kind == "record" { leg_of(view, &get("port"), &seen) } else { None };
        for f in own {
            if kind == "charge" && f.key == "total" || kind == "record" && f.key == "port" {
                continue;
            }
            let fuel = f.more.get("fuel").and_then(Value::as_str);
            let mut it = json!({
                "group": id(g), "key": fuel.map_or(f.key.clone(), |fuel| format!("{}/{fuel}", f.key)), "label_key": label(&f.key), "value": f.value, "shown": f.shown,
                "old": old_of(kind, f, view, leg), "quote": t.slice(&f.at), "at": t.place(&f.at), "on": f.sure && !f.value.is_null(),
            });
            f.more.iter().for_each(|(k, v)| it[k] = v.clone());
            if kind == "record" {
                it["leg"] = leg.map_or(Value::Null, |l| l["id"].clone());
            }
            if kind == "charge" && CHARGE[..5].iter().any(|k| k.0 == f.key) {
                // Lines of one kind become one line of the account; what fits no kind keeps its own name.
                it["line"] = if f.key == "other" && f.more["name"] != "" { f.more["name"].clone() } else { json!(app.t(&format!("field.{}", f.key), &[])) };
            }
            items.push(it);
        }
    }
    let mut out = json!({ "by": by, "missed": missed, "items": items, "groups": groups, "text": text });
    if kind == "charge" {
        let lines: Vec<&Found> = found.iter().filter(|f| CHARGE[..5].iter().any(|k| k.0 == f.key)).collect();
        let one = lines.windows(2).all(|w| w[0].more["cur"] == w[1].more["cur"]);
        let sum = if one && !lines.is_empty() { Some(cents(lines.iter().filter_map(|f| f.value.as_f64()).sum())) } else { None };
        let written = found.iter().find(|f| f.key == "total").and_then(|f| f.value.as_f64());
        // Without a total, or in other money, there is nothing to compare.
        let money = |f: Option<&Found>| f.map(|f| f.more["cur"].clone()).filter(|c| !c.is_null());
        let apart = money(lines.first().copied()).zip(money(found.iter().find(|f| f.key == "total"))).is_some_and(|(a, b)| a != b);
        out["total"] = sum.zip(written).filter(|_| !apart).map_or(Value::Null, |(a, b)| json!({ "sum": a, "written": b, "same": (a - b).abs() < 0.005 }));
    }
    out
}

/// Sums of written amounts without the dust of binary fractions.
fn cents(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

// ---------- taking what was read

fn blank_leg(id: String, kind: &str, port: &str) -> Value {
    json!({
        "id": id, "type": kind, "port": port, "tz": "", "zone_port": false, "miles": null, "zone_miles": null, "by": null, "via": [], "weather": 0, "set": null, "speed": null, "rate": null,
        "idle": 0, "work": null, "group": null, "dem": null, "des": null, "charge": { "mode": "one", "one": null, "items": [], "agent": "", "note": "", "toll": null },
        "supply_in": {}, "supply_out": {}, "laytime": [], "record": null
    })
}

/// The currency of a cargo that has a price: beside the price, else the one read for the cargo.
fn price_cur(items: &[&Value], group: &str) -> Option<Option<String>> {
    let get = |keys: &[&str]| items.iter().find(|i| i["group"].as_str().unwrap_or("g1") == group && i["key"].as_str().is_some_and(|k| keys.contains(&k)));
    let price = get(&["rate", "total"])?;
    Some(price["cur"].as_str().or_else(|| get(&["currency"])?["value"].as_str()).and_then(currency))
}

fn cargo_body(items: &[&Value]) -> Value {
    let mut order: Vec<&str> = vec![];
    for it in items {
        let g = it["group"].as_str().unwrap_or("g1");
        if !order.contains(&g) {
            order.push(g);
        }
    }
    let first = |key: &str| items.iter().find(|i| i["key"] == key).map(|i| i["value"].clone());
    let start = first("start").and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    let base = order.iter().find_map(|g| price_cur(items, g)).flatten();
    let mut left: Vec<String> = vec![];
    let (mut cargo, mut loads, mut discharges): (Vec<Value>, Vec<Value>, Vec<Value>) = (vec![], vec![], vec![]);
    for g in order {
        let get = |key: &str| items.iter().find(|i| i["group"].as_str().unwrap_or("g1") == g && i["key"] == key).map_or(Value::Null, |i| i["value"].clone());
        let words = |key: &str| get(key).as_str().map(|s| clip(s, 80)).unwrap_or_default();
        let number = |key: &str| get(key).as_f64().filter(|x| x.is_finite() && *x >= 0.0);
        let has = CARGO.iter().any(|(k, _)| !["start", "note", "currency"].contains(k) && !get(k).is_null());
        if !has {
            continue;
        }
        // What has no cell of its own is kept in the note.
        let item = |key: &str| items.iter().find(|i| i["group"].as_str().unwrap_or("g1") == g && i["key"] == key);
        let told = |i: &&Value| {
            let said = i["quote"].as_str().map(String::from).unwrap_or_else(|| format!("{} {}", i["value"], i["cur"].as_str().unwrap_or_default()));
            clip(&format!("{}: {said}", words("name")), 200)
        };
        let foreign = price_cur(items, g).flatten().is_some_and(|c| Some(&c) != base.as_ref());
        if foreign {
            left.extend(["rate", "total"].iter().filter_map(|k| item(k)).map(&told));
        }
        let price = |key: &str| if foreign { None } else { number(key) };
        // Two cargoes at one port share its row.
        let mut row = |rows: &mut Vec<Value>, kind: &str, port: &str, rate: Option<f64>| -> Value {
            if port.is_empty() {
                return Value::Null;
            }
            let at = rows.iter().position(|r| r["port"] == port).unwrap_or_else(|| {
                rows.push(blank_leg(format!("{}{}", if kind == "load" { "a" } else { "b" }, rows.len() + 1), kind, port));
                rows.len() - 1
            });
            if rows[at]["rate"].is_null() {
                rows[at]["rate"] = json!(rate);
            } else if rate.is_some_and(|r| rows[at]["rate"] != r) {
                left.extend(item(if kind == "load" { "load_rate" } else { "discharge_rate" }).map(told));
            }
            rows[at]["id"].clone()
        };
        let (load, discharge) = (words("load"), words("discharge"));
        let leg_load = row(&mut loads, "load", &load, number("load_rate"));
        let leg_discharge = row(&mut discharges, "discharge", &discharge, number("discharge_rate"));
        let pct = |key: &str| number(key).filter(|x| *x < 100.0).unwrap_or(0.0);
        let unit = words("unit");
        cargo.push(json!({
            "id": format!("c{}", cargo.len() + 1), "account": words("account"), "name": words("name"), "load": load, "discharge": discharge, "qty": number("qty"), "unit": if unit.is_empty() { "MT".into() } else { unit },
            "terms_text": words("terms_text"), "rate": price("rate"), "total": price("total"), "address": pct("address"), "broker": pct("broker"), "tax": pct("tax"), "liner": null, "liner_by": "sum", "dem": null, "des": null,
            "leg_load": leg_load, "leg_discharge": leg_discharge, "splits": [], "fixed": false, "out": null
        }));
    }
    let mut legs = vec![blank_leg("l1".into(), "start", &start)];
    legs.extend(loads);
    legs.extend(discharges);
    // The rows get their ids in the order of the route.
    for (i, leg) in legs.iter_mut().enumerate() {
        let new = json!(format!("l{}", i + 1));
        let old = leg["id"].take();
        cargo.iter_mut().for_each(|c| {
            for k in ["leg_load", "leg_discharge"] {
                if i > 0 && c[k] == old {
                    c[k] = new.clone();
                }
            }
        });
        leg["id"] = new;
    }
    let note: String = items.iter().filter(|i| i["key"] == "note").filter_map(|i| i["value"].as_str().map(String::from)).chain(left).collect::<Vec<_>>().join("\n").chars().take(NOTE_TOP).collect();
    let mut body = json!({ "cargo": cargo, "legs": legs, "note": note });
    let named = items.iter().filter(|i| i["key"] == "currency").filter_map(|i| currency(i["value"].as_str()?)).find(|c| base.as_ref().is_none_or(|b| b == c));
    if let Some(c) = named {
        body["currency"] = json!(c);
    }
    body
}

fn vessel_of(items: &[&Value], view: Option<&Value>) -> Value {
    let mut out = view.map_or_else(|| json!({}), |v| v["body"]["vessel"].clone());
    let mut sets: Vec<Value> = out["sets"].as_array().cloned().unwrap_or_default();
    let had = sets.len();
    let mut read = false;
    for it in items {
        let key = it["key"].as_str().unwrap_or_default();
        let Some(nth) = it["group"].as_str().and_then(|g| g.strip_prefix('s')?.parse::<usize>().ok()).filter(|n| (1..=5).contains(n)) else {
            if VESSEL[..SHIP_KEYS].iter().any(|k| k.0 == key) {
                out[key] = it["value"].clone();
            }
            continue;
        };
        let Some((part, key)) = set_place(key) else { continue };
        while sets.len() < nth {
            let id = (1..).map(|n| format!("s{n}")).find(|id| !sets.iter().any(|s| s["id"] == id.as_str())).unwrap_or_default();
            let main = json!({ "fuel": "VLSFO", "ballast": 0, "laden": 0, "idle": 0, "work": 0 });
            let aux = json!({ "fuel": "MGO", "sea": 0, "idle": 0, "work": 0 });
            sets.push(json!({ "id": id, "name": "", "ballast": null, "laden": null, "main": main, "main_zone": { "fuel": null }, "aux": aux, "aux_zone": {} }));
        }
        read = true;
        let set = &mut sets[nth - 1];
        if part.is_empty() { set[key] = it["value"].clone() } else { set[part][key] = it["value"].clone() }
    }
    for set in sets.iter_mut().skip(had) {
        // One speed given stands for both, and what is not given for emission control areas is as elsewhere.
        for (a, b) in [("ballast", "laden"), ("laden", "ballast")] {
            if set[a].is_null() {
                set[a] = set[b].clone();
            }
        }
        for (zone, part) in [("main_zone", "main"), ("aux_zone", "aux")] {
            let all = set[part].clone();
            for (k, v) in all.as_object().into_iter().flatten() {
                if set[zone][k].is_null() && !(zone == "main_zone" && k == "fuel") {
                    set[zone][k] = v.clone();
                }
            }
        }
        let speed = |k: &str| set[k].as_f64().map(plain_number).unwrap_or_default();
        set["name"] = json!(format!("{}/{}", speed("ballast"), speed("laden")));
    }
    if read {
        out["sets"] = json!(sets);
    }
    out
}

fn charge_of(items: &[&Value], view: Option<&Value>) -> Value {
    let mine = view.map_or(Value::Null, |v| v["body"]["currency"].clone());
    let mut lines: Vec<Value> = vec![];
    for it in items.iter().filter(|i| CHARGE[..5].iter().any(|k| i["key"] == k.0)) {
        let Some(x) = it["value"].as_f64() else { continue };
        let cur = if it["cur"] == mine { Value::Null } else { it["cur"].clone() };
        match lines.iter_mut().find(|l| l["name"] == it["line"] && l["amount"]["cur"] == cur) {
            Some(l) => l["amount"]["v"] = json!(cents(l["amount"]["v"].as_f64().unwrap_or(0.0) + x)),
            None => {
                let id = format!("i{}", lines.len() + 1);
                lines.push(json!({ "id": id, "name": it["line"], "amount": { "v": x, "cur": cur } }));
            }
        }
    }
    let agent = items.iter().find(|i| i["key"] == "agent").and_then(|i| i["value"].as_str()).unwrap_or_default();
    json!({ "mode": "items", "one": null, "items": lines, "agent": agent, "note": "", "toll": null })
}

fn good_time(v: &str) -> bool {
    NaiveDateTime::parse_from_str(v.trim_end_matches('Z'), "%Y-%m-%dT%H:%M").is_ok_and(|t| t.time() <= NaiveTime::from_hms_opt(23, 59, 59).unwrap_or_default())
}

fn record_sets(items: &[&Value], view: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for it in items {
        let Some(leg) = it["leg"].as_str().filter(|id| legs(view).iter().any(|l| l["id"] == *id)) else { continue };
        let whole = it["key"].as_str().unwrap_or_default();
        let (key, fuel) = whole.split_once('/').unwrap_or((whole, ""));
        let value = &it["value"];
        let right = match key {
            "arrived" | "sailed" => value.as_str().is_some_and(good_time),
            _ => value.as_f64().is_some_and(|x| x >= 0.0),
        };
        if !right || of(RECORD, key).is_none() || FUELLED.contains(&key) == fuel.is_empty() {
            continue;
        }
        let at = format!("legs/{leg}/record");
        if let Some(part) = key.strip_prefix("took_") {
            // Fuel on board is priced in the money of the voyage.
            let Some(value) = (if part == "price" { value.as_f64().and_then(|x| in_money(x, it["cur"].as_str(), view)) } else { value.as_f64() }) else { continue };
            let path = format!("{at}/took/{fuel}");
            let old = legs(view).iter().find(|l| l["id"] == leg).map_or(Value::Null, |l| l["record"]["took"][fuel].clone());
            match out.iter_mut().find(|s| s["path"] == path.as_str()) {
                Some(s) => s["new"][part] = json!(value),
                None => {
                    let mut new = if old.is_object() { old.clone() } else { json!({ "qty": null, "price": null }) };
                    new[part] = json!(value);
                    out.push(json!({ "path": path, "old": old, "new": new }));
                }
            }
            continue;
        }
        let path = if fuel.is_empty() { format!("{at}/{key}") } else { format!("{at}/{key}/{fuel}") };
        out.push(json!({ "path": path, "old": it["old"], "new": value }));
    }
    out
}

/// What the picked items become: cargo `{name, body}`, vessel `{vessel}`, charge `{charge}`, record `{sets}`. Nothing is saved here.
pub fn apply(kind: &str, items: &[Value], view: Option<&Value>) -> Out<Value> {
    let keys = keys_of(kind)?;
    let known = |i: &&Value| i["on"] != false && !i["value"].is_null() && of(keys, i["key"].as_str().unwrap_or_default().split('/').next().unwrap_or_default()).is_some();
    let picked: Vec<&Value> = items.iter().filter(known).take(ITEMS).collect();
    let out = match kind {
        "cargo" => {
            let body = cargo_body(&picked);
            let c = &body["cargo"][0];
            let name = [c["name"].as_str().unwrap_or_default().to_string(), c["qty"].as_f64().map(plain_number).unwrap_or_default()].join(" ").trim().to_string();
            json!({ "name": clip(&name, 80), "body": body })
        }
        "vessel" => json!({ "vessel": vessel_of(&picked, view) }),
        "charge" => json!({ "charge": charge_of(&picked, view) }),
        _ => json!({ "sets": record_sets(&picked, view) }),
    };
    let empty = picked.is_empty() || out["sets"].as_array().is_some_and(Vec::is_empty);
    if empty { Err(user("error.nothing_found")) } else { Ok(out) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::tests::view;
    use std::sync::Arc;

    const MAIL: &str = "MV open Singapore 7 Jan.\r\n55,000 MT 10% MOLOO coal in bulk, Taboneo / Gwangyang. L/D 10,000 / 20,000 PWWD SHINC.\nFreight USD 14.50 PMT FIO. 3.75% adcom + 1.25% brokerage.";

    fn app() -> Arc<App> {
        App::test(crate::app::This, env!("CARGO_MANIFEST_DIR"), "ko")
    }

    fn ports() -> Vec<String> {
        ["Singapore", "Taboneo", "Gwangyang", "Port Hedland"].map(String::from).to_vec()
    }

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    /// Items as `[group, key, value, quote]`.
    fn answers(app: &App, items: &[(i64, &str, &str, &str)]) {
        let items: Vec<Value> = items.iter().map(|(g, k, v, q)| json!({ "group": g, "key": k, "value": v, "quote": q, "fuel": "VLSFO", "name": q, "currency": "USD" })).collect();
        app.host.stand_in(move |_, _| Ok(json!({ "value": { "items": items } })));
    }

    fn get<'a>(got: &'a Value, key: &str) -> &'a Value {
        got["items"].as_array().unwrap().iter().find(|i| i["key"] == key).unwrap_or(&Value::Null)
    }

    #[test]
    fn reads_days_and_times() {
        let near = day("2026-12-30");
        let at = |s: &str| {
            let w = when_in(s, near, None);
            time_value(&w).0.as_str().map(String::from)
        };
        for (s, want) in [
            ("31 Dec 0600", "2026-12-31T06:00"), ("31/Dec/2026 06:00LT", "2026-12-31T06:00"), ("Dec 31, 2026 at 6PM", "2026-12-31T18:00"), ("Jan 2nd 6:30 p.m.", "2027-01-02T18:30"),
            ("2026-12-31T06:00Z", "2026-12-31T06:00Z"), ("310600LT DEC", "2026-12-31T06:00"), ("0600 hrs UTC 31st December", "2026-12-31T06:00Z"), ("31 Dec 2400", "2027-01-01T00:00"),
            ("31 Dec 2100LT", "2026-12-31T21:00"), ("31/12 0830", "2026-12-31T08:30"), ("12/31/2026 08:30", "2026-12-31T08:30"), ("12월 31일 오후 6시 30분", "2026-12-31T18:30"),
            ("2026년 12월 31일 18시", "2026-12-31T18:00"), ("1월 2일오전 6시", "2027-01-02T06:00"), ("12月31日 午後6時", "2026-12-31T18:00"), ("12 AM 31 Dec", "2026-12-31T00:00"), ("31-Dec-26 0600", "2026-12-31T06:00"),
            ("31 déc 2026 06:00", "2026-12-31T06:00"),
        ] {
            assert_eq!(at(s).as_deref(), Some(want), "{s}");
        }
        for s in ["31 Dec", "12월 31일 6시", "05/06 0600", "0600", "31 Feb 0600", "31 Dec 2575", "31 Dec 1200 MT"] {
            assert_eq!(at(s), None, "{s}");
        }
        assert_eq!(when_in("31 Dec", near, None).day, Some(day("2026-12-31")));
        assert_eq!(when_in("2 Jan 0600", day("2027-01-01"), None).day, Some(day("2027-01-02")));
        assert_eq!(when_in("29 Feb 0600", day("2027-12-01"), None).day, Some(day("2028-02-29")));
    }

    #[test]
    fn keeps_only_what_the_text_bears_out() {
        let app = app();
        answers(&app, &[
            (1, "qty", "55000", "55,000 MT"), (1, "load", "Taboneo", "Taboneo"), (1, "discharge", "Gwangyang", "taboneo /  gwangyang"), (1, "start", "Singapore", "open Singapore"), (1, "rate", "14.5", "USD 14.5"),
            (1, "address", "3.75", "3.75% adcom"), (1, "broker", "2.5", "1.25% brokerage"), (1, "load_rate", "5000", "5,000 MT"), (1, "name", "iron ore", "coal in bulk"), (1, "account", "Ghost", "Ghost Shipping"),
            (1, "note", "", "10% MOLOO"), (1, "note", "", "PWWD SHINC"), (1, "name", "coal", "coal in bulk"), (1, "nothing", "1", "coal"),
        ]);
        let got = read(&app, &json!({ "kind": "cargo", "text": MAIL }), None, &ports()).unwrap();
        assert_eq!((&got["by"], &got["missed"]), (&json!("ai"), &json!(5)));
        assert_eq!((&get(&got, "qty")["value"], &get(&got, "rate")["quote"], &get(&got, "name")["value"]), (&json!(55000.0), &json!("USD 14.50"), &json!("coal")));
        let (at, text) = (&get(&got, "qty")["at"], got["text"].as_str().unwrap());
        assert_eq!(&text[at[0].as_u64().unwrap() as usize..at[1].as_u64().unwrap() as usize], "55,000 MT");
        assert_eq!(got["groups"], json!([{ "id": "g1", "name": "coal 55,000" }]));

        let made = apply("cargo", got["items"].as_array().unwrap(), None).unwrap();
        let body = &made["body"];
        assert_eq!((&made["name"], &body["note"]), (&json!("coal 55,000"), &json!("10% MOLOO\nPWWD SHINC")));
        assert_eq!((&body["legs"][0]["port"], &body["legs"][1]["type"], &body["legs"][2]["port"]), (&json!("Singapore"), &json!("load"), &json!("Gwangyang")));
        let c = &body["cargo"][0];
        assert_eq!((&c["leg_load"], &c["leg_discharge"], &c["address"], &c["unit"]), (&json!("l2"), &json!("l3"), &json!(3.75), &json!("MT")));
        assert!(apply("cargo", &[], None).is_err());
    }

    #[test]
    fn the_place_counts_as_the_screen_does() {
        let app = app();
        answers(&app, &[(1, "qty", "55000", "5만 5천 톤")]);
        let got = read(&app, &json!({ "kind": "cargo", "text": "🚢 석탄 5만 5천 톤" }), None, &ports()).unwrap();
        assert_eq!((&get(&got, "qty")["at"], &get(&got, "qty")["value"]), (&json!([6, 13]), &json!(55000.0)));
    }

    #[test]
    fn two_cargoes_at_one_port_share_its_row() {
        let it = |g: &str, k: &str, v: Value| json!({ "group": g, "key": k, "value": v, "on": true });
        let items = [
            it("g1", "qty", json!(30000)), it("g1", "load", json!("A")), it("g1", "discharge", json!("B")), it("g2", "qty", json!(20000)), it("g2", "load", json!("A")), it("g2", "discharge", json!("C")), it("g2", "rate", json!(20)),
            json!({ "group": "g2", "key": "address", "value": 5, "on": false }),
        ];
        let b = apply("cargo", &items, None).unwrap()["body"].take();
        let of = |k: &str| b["legs"].as_array().unwrap().iter().map(|l| l[k].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!((of("id"), of("port")), (vec!["l1".into(), "l2".into(), "l3".into(), "l4".into()], vec!["".into(), "A".into(), "B".into(), "C".into()] as Vec<String>));
        assert_eq!((&b["cargo"][1]["leg_load"], &b["cargo"][1]["leg_discharge"], &b["cargo"][1]["address"]), (&json!("l2"), &json!("l4"), &json!(0.0)));
    }

    #[test]
    fn rules_read_a_cargo_when_the_model_does_not() {
        let app = app();
        app.host.stand_in(|_, _| Err("no model".into()));
        let got = read(&app, &json!({ "kind": "cargo", "text": MAIL }), None, &ports()).unwrap();
        assert_eq!(got["by"], "rule");
        for (key, want) in [("qty", json!(55000.0)), ("start", json!("Singapore")), ("load", json!("Taboneo")), ("discharge", json!("Gwangyang")), ("rate", json!(14.5)), ("currency", json!("USD")), ("address", json!(3.75)), ("broker", json!(1.25)), ("load_rate", json!(10000.0)), ("discharge_rate", json!(20000.0))] {
            assert_eq!(get(&got, key)["value"], want, "{key}");
        }
        assert!(get(&got, "note")["value"].as_str().unwrap().contains("MOLOO"));
        let none = read(&app, &json!({ "kind": "cargo", "text": "good morning" }), None, &ports()).unwrap();
        assert_eq!((&none["items"], &none["text"]), (&json!([]), &json!("good morning")));
    }

    #[test]
    fn reads_a_ship() {
        let app = app();
        let text = "M/V Hanbit, 58,000 DWT on 12.8m draft, TPC 56, built 2014, grain 2,507,000 cbft\nBallast 13 kn on 24 mt VLSFO, laden 12.5 kn on 27 mt VLSFO\nEco: 11.5 kn / 16.5 mt";
        answers(&app, &[
            (0, "dwt", "58000", "58,000 DWT"), (0, "grain", "2507000", "grain 2,507,000 cbft"), (0, "built", "2014", "built 2014"), (1, "ballast", "13", "13 kn"), (1, "main_ballast", "24", "24 mt VLSFO"), (1, "main_fuel", "VLSFO", "24 mt VLSFO"),
            (1, "laden", "12.5", "12.5 kn"), (2, "ballast", "11.5", "11.5 kn"), (2, "main_ballast", "16.5", "16.5 mt"), (2, "laden", "50", "50 kn"),
        ]);
        let got = read(&app, &json!({ "kind": "vessel", "text": text }), None, &ports()).unwrap();
        assert_eq!((&got["missed"], &get(&got, "grain")["value"]), (&json!(1), &json!(70990.0)));
        let v = apply("vessel", got["items"].as_array().unwrap(), None).unwrap()["vessel"].take();
        assert_eq!((&v["dwt"], &v["sets"][0]["laden"], &v["sets"][0]["main_zone"]), (&json!(58000.0), &json!(12.5), &json!({ "fuel": null, "ballast": 24.0, "laden": 0, "idle": 0, "work": 0 })));
        assert_eq!((&v["sets"][1]["id"], &v["sets"][1]["laden"], &v["sets"][1]["name"]), (&json!("s2"), &json!(11.5), &json!("11.5/11.5")));
        assert!(v.get("tpc").is_none(), "what was not read is not emptied");

        let open = view("option:11");
        let kept = apply("vessel", got["items"].as_array().unwrap(), Some(&open)).unwrap()["vessel"].take();
        assert_eq!((&kept["tpc"], &kept["sets"][0]["name"], &kept["sets"][1]["ballast"]), (&json!(56), &json!("보통"), &json!(11.5)));

        app.host.stand_in(|_, _| Err("no model".into()));
        let got = read(&app, &json!({ "kind": "vessel", "text": text }), Some(&open), &ports()).unwrap();
        for (key, want) in [("dwt", 58000.0), ("draft", 12.8), ("tpc", 56.0), ("built", 2014.0), ("ballast", 13.0), ("main_ballast", 24.0), ("laden", 12.5), ("main_laden", 27.0)] {
            assert_eq!(get(&got, key)["value"], want, "{key}");
        }
        assert_eq!((&get(&got, "dwt")["old"], &get(&got, "main_laden")["old"]), (&json!(58000), &json!(27)));
    }

    #[test]
    fn adds_up_a_port_account_and_compares_it_with_the_total() {
        let app = app();
        let text = "Pilotage in 4,000.00\nPilotage out 4,100.50\nTowage 12,000.00\nBank charge 35.00\nGrand total USD 20,135.50";
        answers(&app, &[(1, "pilot", "4000", "Pilotage in 4,000.00"), (1, "pilot", "4100.5", "Pilotage out 4,100.50"), (1, "tug", "12000", "Towage 12,000.00"), (1, "other", "35", "Bank charge 35.00"), (1, "total", "20135.5", "USD 20,135.50")]);
        let args = json!({ "kind": "charge", "text": text });
        let open = view("option:11");
        let got = read(&app, &args, Some(&open), &[]).unwrap();
        assert_eq!(got["total"], json!({ "sum": 20135.5, "written": 20135.5, "same": true }));
        let c = apply("charge", got["items"].as_array().unwrap(), Some(&open)).unwrap()["charge"].take();
        assert_eq!(c["items"].as_array().unwrap().len(), 3);
        assert_eq!((&c["items"][0]["amount"], &c["items"][2]["name"]), (&json!({ "v": 8100.5, "cur": null }), &json!("Bank charge 35.00")));

        app.host.stand_in(|_, _| Err("no model".into()));
        let got = read(&app, &args, Some(&open), &[]).unwrap();
        assert_eq!((&got["by"], &got["total"]["same"], got["items"].as_array().unwrap().len()), (&json!("rule"), &json!(true), 4));
        let short = read(&app, &json!({ "kind": "charge", "text": text.replace("20,135.50", "20,000.00") }), None, &[]).unwrap();
        assert_eq!(short["total"]["same"], false);
    }

    #[test]
    fn puts_a_report_on_the_row_of_its_port() {
        let (app, open) = (app(), view("voyage:1"));
        let year = near_day(Some(&open), Some("Gwangyang")).year();
        let text = "Arrived Gwangyang 31 Dec 0600LT, ROB VLSFO 640.5 MT\nSailed 2 Jan\nDistance 2,531 nm";
        answers(&app, &[(1, "port", "Gwangyang", "Gwangyang"), (1, "arrived", "", "31 Dec 0600LT"), (1, "sailed", "", "Sailed 2 Jan"), (1, "rob_in", "640.5", "VLSFO 640.5 MT"), (1, "took_qty", "640.5", "VLSFO 640.5 MT"), (1, "miles", "2531", "2,531 nm")]);
        let args = json!({ "kind": "record", "text": text });
        let got = read(&app, &args, Some(&open), &ports()).unwrap();
        assert_eq!((&get(&got, "arrived")["leg"], &get(&got, "sailed")["value"], &get(&got, "sailed")["on"]), (&json!("l3"), &Value::Null, &json!(false)));
        assert!(get(&got, "arrived")["value"].as_str().unwrap().ends_with("-12-31T06:00") && (2026..=2027).contains(&year));
        let sets = apply("record", got["items"].as_array().unwrap(), Some(&open)).unwrap()["sets"].take();
        let paths: Vec<&str> = sets.as_array().unwrap().iter().map(|s| s["path"].as_str().unwrap()).collect();
        assert_eq!(paths, ["legs/l3/record/arrived", "legs/l3/record/rob_in/VLSFO", "legs/l3/record/took/VLSFO", "legs/l3/record/miles"]);
        assert_eq!(sets[2]["new"], json!({ "qty": 640.5, "price": null }));

        app.host.stand_in(|_, _| Err("no model".into()));
        let got = read(&app, &args, Some(&open), &ports()).unwrap();
        assert!(get(&got, "arrived")["value"].as_str().unwrap().ends_with("-12-31T06:00"));
        assert_eq!((&get(&got, "rob_in/VLSFO")["value"], &get(&got, "miles")["value"], &get(&got, "sailed")["value"]), (&json!(640.5), &json!(2531.0), &Value::Null));
        let away = read(&app, &json!({ "kind": "record", "text": "Arrived Port Hedland 31 Dec 0600LT" }), Some(&open), &ports()).unwrap();
        assert_eq!(get(&away, "arrived")["leg"], Value::Null, "the person picks the row");
        assert!(apply("record", away["items"].as_array().unwrap(), Some(&open)).is_err());
    }

    #[test]
    fn tells_files_apart_by_their_bytes() {
        let app = app();
        let file = |bytes: &[u8]| json!({ "kind": "charge", "file": { "name": "x.txt", "data": BASE64_STANDARD.encode(bytes) } });
        app.host.stand_in(|method, _| {
            assert_eq!(method, "host.run");
            Ok(json!({ "code": 0, "stdout": json!({ "type": "result", "structured_output": { "text": "Towage 12,000.00", "items": [{ "group": 1, "key": "tug", "value": "12000", "quote": "Towage 12,000.00", "name": "Towage", "currency": "" }, { "group": 1, "key": "pilot", "value": "9", "quote": "Pilot 9", "name": "", "currency": "" }] } }).to_string() }))
        });
        let got = read(&app, &file(b"%PDF-1.7 ..."), None, &[]).unwrap();
        assert_eq!((&got["by"], &got["missed"], &got["items"][0]["value"]), (&json!("ai"), &json!(1), &json!(12000.0)));
        app.host.stand_in(|_, _| Err("no claude".into()));
        assert_eq!(read(&app, &file(b"\x89PNG\r\n\x1a\n.."), None, &[]).unwrap_err().1, "error.ai");
        assert_eq!(read(&app, &file(b"PK\x03\x04\0\0"), None, &[]).unwrap_err().1, "error.file_kind");
        assert_eq!(read(&app, &file("Towage 12,000.00".as_bytes()), None, &[]).unwrap()["by"], "rule");
        assert_eq!(read(&app, &file(&vec![b'a'; FILE_TOP + 1]), None, &[]).unwrap_err().1, "error.too_big");
        assert_eq!(read(&app, &file(&vec![b'a'; TEXT_TOP + 1]), None, &[]).unwrap_err().1, "error.too_long");
        assert_eq!(read(&app, &json!({ "kind": "cargo", "text": "  " }), None, &[]).unwrap_err().1, "error.nothing");
    }
}
