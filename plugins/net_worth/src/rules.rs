//! Reads a text by simple rules, in the words of the app's language, when the model does not answer. It gives the same form as the model.
use crate::amount::{Found, Scan, currency_in};
use crate::day;
use crate::dec::{self, Dec};
use crate::items::{Item, Kind, same};
use crate::money::places;
use crate::text::Texts;
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::ops::Range;

/// Letters of a line that can be a heading.
const HEADING: usize = 40;
/// Letters between a word and the number it belongs to.
const NEAR: usize = 4;

pub struct Words<'a> {
    pub texts: &'a Texts,
    pub lang: &'a str,
}

fn low(text: &str) -> Vec<char> {
    text.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
}

fn is_latin(c: char) -> bool {
    c.is_alphabetic() && (c as u32) < 0x250
}

/// Where one of the words begins in the text, the longest first. Words of an alphabet have to stand alone.
fn at(low: &[char], i: usize, words: &[String]) -> Option<usize> {
    let mut found: Vec<usize> = words
        .iter()
        .map(|w| w.chars().collect::<Vec<_>>())
        .filter(|w| low[i..].starts_with(w))
        .filter(|w| !is_latin(w[0]) || i == 0 || !low[i - 1].is_alphanumeric())
        .filter(|w| !is_latin(w[w.len() - 1]) || low.get(i + w.len()).is_none_or(|c| !c.is_alphabetic()))
        .map(|w| w.len())
        .collect();
    found.sort_unstable();
    found.pop()
}

fn find(low: &[char], words: &[String]) -> Option<Range<usize>> {
    (0..low.len()).find_map(|i| at(low, i, words).map(|len| i..i + len))
}

fn clean(text: &str) -> String {
    let edge = |c: char| c.is_whitespace() || ",.;:/|·-–=()[]\"'+*•、，：".contains(c);
    text.trim_matches(edge).split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Words<'_> {
    fn of(&self, key: &str) -> Vec<String> {
        self.texts.words(self.lang, key)
    }

    fn has(&self, low: &[char], key: &str) -> bool {
        find(low, &self.of(key)).is_some()
    }

    /// The place a heading names: a short line without an amount, in brackets or with a bank's kind of name.
    pub fn heading(&self, text: &str, scan: &Scan) -> Option<String> {
        let c: Vec<char> = text.chars().collect();
        if !scan.amounts.is_empty() || c.len() > HEADING {
            return None;
        }
        for (open, close) in [('[', ']'), ('【', '】'), ('［', '］')] {
            if let (Some(a), Some(b)) = (c.iter().position(|x| *x == open), c.iter().position(|x| *x == close)) {
                return (b > a + 1).then(|| clean(&c[a + 1..b].iter().collect::<String>()));
            }
        }
        let mut low = low(text);
        let holdings = find(&low, &self.of("holdings"));
        if let Some(r) = &holdings {
            low[r.clone()].fill(' ');
        }
        let rest: String = low.iter().collect();
        let name: String = c.iter().enumerate().map(|(i, x)| if holdings.as_ref().is_some_and(|r| r.contains(&i)) { ' ' } else { *x }).collect();
        (holdings.is_some() || self.is_place(&rest)).then(|| clean(&name))
    }

    /// A bank's kind of word at the end, or in front as in `Banco Nube Blanca`.
    fn is_place(&self, text: &str) -> bool {
        let t = low(&clean(text));
        let in_front = t.first().is_some_and(|c| is_latin(*c)) && at(&t, 0, &self.of("place_end")).is_some();
        in_front || self.ends_as_place(&t).is_some()
    }

    fn ends_as_place(&self, t: &[char]) -> Option<usize> {
        (0..t.len()).find(|i| at(t, *i, &self.of("place_end")).is_some_and(|len| i + len == t.len()))
    }

    /// `구름은행 예금`: the place in front of a name. With the kind of word in front there is no telling where the place ends.
    fn split_place(&self, name: &str) -> Option<(String, String)> {
        let words: Vec<&str> = name.split(' ').collect();
        (1..words.len()).map(|n| (words[..n].join(" "), words[n..].join(" "))).find(|x| self.ends_as_place(&low(&x.0)).is_some_and(|i| i > 0))
    }
}

#[derive(Default)]
pub struct Answer {
    pub items: Vec<Value>,
    pub ignored: Vec<Value>,
    pub rates: Vec<Value>,
}

pub fn read(words: &Words, lines: &[String], scans: &[Scan], items: &[Item], base: &str, today: NaiveDate) -> Answer {
    let mut out = Answer::default();
    let mut place = String::new();
    for (n, (text, scan)) in lines.iter().zip(scans).enumerate() {
        if text.trim().is_empty() {
            place.clear();
            continue;
        }
        if let Some(p) = words.heading(text, scan) {
            place = p;
            continue;
        }
        let mut low = low(text);
        if let Some(r) = find(&low, &words.of("not_flow")) {
            low[r].fill(' ');
        }
        if words.has(&low, "fx")
            && let Some((cur, value)) = rate_of(text, scan, base, words.lang)
        {
            out.rates.push(json!({ "line": n + 1, "currency": cur, "value": dec::json(value) }));
            continue;
        }
        if let Some(why) = ["total", "spending", "income"].into_iter().find(|k| words.has(&low, k)) {
            out.ignored.push(json!({ "line": n + 1, "reason": why }));
            continue;
        }
        let line = Line { words, text, low: &low, scan, base, today };
        if let Some(mut v) = line.item(items) {
            v["lines"] = json!([n + 1]);
            if v["place"].is_null() && !place.is_empty() {
                v["place"] = json!(place);
            }
            out.items.push(v);
        }
    }
    out
}

/// `1 USD = 1,400원`, `100엔 900원`.
fn rate_of(text: &str, scan: &Scan, base: &str, lang: &str) -> Option<(&'static str, Dec)> {
    let cur = currency_in(text, lang).into_iter().find(|c| *c != base)?;
    let value = scan.amounts.iter().rev().find(|a| !a.percent && a.cur != Some(cur) && !a.value.is_zero())?;
    let per = scan.amounts.iter().find(|a| a.cur == Some(cur) && a.at != value.at).map_or(Dec::ONE, |a| a.value);
    value.value.checked_div(per).map(|d| (cur, d))
}

struct Line<'a> {
    words: &'a Words<'a>,
    text: &'a str,
    low: &'a [char],
    scan: &'a Scan,
    base: &'a str,
    today: NaiveDate,
}

impl Line<'_> {
    /// The number a word stands right in front of, for each field a word names.
    fn fields(&self) -> Vec<(&'static str, usize, &Found)> {
        let keys = ["avg", "price", "value", "cost", "balance", "yearly"].map(|k| (k, self.words.of(k)));
        let mut out = vec![];
        let mut i = 0;
        while i < self.low.len() {
            let best = keys.iter().filter_map(|(k, w)| at(self.low, i, w).map(|len| (*k, len))).max_by_key(|x| x.1);
            let Some((key, len)) = best else {
                i += 1;
                continue;
            };
            let end = i + len;
            if let Some(a) = self.scan.amounts.iter().find(|a| a.at.start >= end).filter(|a| a.at.start - end <= NEAR) {
                out.push((key, i, a));
            }
            i = end;
        }
        out
    }

    fn shares(&self) -> Option<&Found> {
        let words = self.words.of("shares");
        self.scan.amounts.iter().filter(|a| !a.percent && a.cur.is_none()).find(|a| {
            let i = if self.low.get(a.at.end) == Some(&' ') { a.at.end + 1 } else { a.at.end };
            let len = if i < self.low.len() { at(self.low, i, &words) } else { None };
            // `10주년` and `3주간` are times, `30주를` is a number of shares.
            len.is_some_and(|len| self.low.get(i + len).is_none_or(|c| !c.is_alphabetic() || "를을는은에씩와가만의".contains(*c) || !('가'..='힣').contains(c)))
        })
    }

    fn item(&self, items: &[Item]) -> Option<Value> {
        let has = |k: &str| self.words.has(self.low, k);
        let op = [("buy", "buy"), ("sell", "sell"), ("repay", "minus")].into_iter().find(|x| has(x.0)).map_or("set", |x| x.1);
        let shares = self.shares();
        let told = if has("loan") {
            Some(Kind::Loan)
        } else if has("other") {
            Some(Kind::Other)
        } else if has("invest") || shares.is_some() || ["buy", "sell"].contains(&op) {
            Some(Kind::Invest)
        } else if op == "minus" {
            Some(Kind::Loan)
        } else {
            None
        };
        let all = has("all") && ["sell", "minus"].contains(&op);
        let fields = self.fields();
        let (name, cut) = self.name(&fields, shares, op, all);
        // Without a word for the kind or a money unit, an item of the same name tells them.
        let bare = self.scan.amounts.iter().all(|a| a.cur.is_none());
        let alike: Vec<&Item> = items.iter().filter(|i| i.open() && same(&i.name) == same(&name) && told.is_none_or(|k| k == i.kind)).collect();
        let known = if let [one] = alike[..] { Some(one) } else { None };
        let kind = told.or(known.map(|i| i.kind)).unwrap_or(Kind::Cash);
        let (place, name) = self.words.split_place(&name).map_or((None, name), |x| (Some(x.0), x.1));
        let mut v = json!({ "kind": kind.id(), "name": name, "place": place, "op": op, "all": all, "guessed": ["kind"] });
        let field = |k: &str| fields.iter().find(|f| f.0 == k).map(|f| f.2);
        let mut used: Vec<&Found> = vec![];
        let put = |v: &mut Value, key: &str, a: Option<&'_ Found>| {
            if let Some(a) = a {
                v[key] = dec::json(if a.neg { -a.value } else { a.value });
            }
        };
        if kind == Kind::Invest {
            put(&mut v, "qty", shares);
            for (key, word) in [("avg_price", "avg"), ("price", "price"), ("value", "value"), ("cost", "cost")] {
                used.extend(field(word));
                put(&mut v, key, field(word));
            }
            put(&mut v, "profit_rate", self.scan.amounts.iter().find(|a| a.percent));
            if used.is_empty() {
                let one = self.money(shares, cut);
                used.extend(one);
                put(&mut v, if op == "set" { "value" } else { "avg_price" }, one);
            }
        } else {
            let one = field("balance").or_else(|| self.money(None, cut));
            used.extend(one);
            put(&mut v, "amount", one);
            put(&mut v, "rate", self.scan.amounts.iter().find(|a| a.percent));
        }
        if used.is_empty() && shares.is_none() && !all {
            return None;
        }
        let cur = used.iter().find_map(|a| a.cur).or(known.filter(|_| bare).map(|i| i.cur.as_str())).unwrap_or(self.base);
        v["currency"] = json!(cur);
        v["end_date"] = json!(self.scan.days.iter().find_map(|d| d.date(self.today)).map(day::write));
        Some(v)
    }

    /// The first number that looks like money.
    fn money(&self, not: Option<&Found>, from: usize) -> Option<&Found> {
        let fits = |a: &&Found| !a.percent && !a.counted && not.is_none_or(|n| n.at != a.at);
        let least = if places(self.base) == 0 { 3 } else { 1 };
        let weak = |a: &&Found| fits(a) && a.digits >= least;
        let all = || self.scan.amounts.iter();
        all().filter(fits).find(|a| a.sure).or_else(|| all().filter(weak).find(|a| a.at.start >= from)).or_else(|| all().find(weak))
    }

    /// The text before the first number or word that says something else, and where it ends.
    fn name(&self, fields: &[(&'static str, usize, &Found)], shares: Option<&Found>, op: &str, all: bool) -> (String, usize) {
        let verb = match op {
            "buy" => self.words.of("buy"),
            "sell" => self.words.of("sell"),
            "minus" => self.words.of("repay"),
            _ => vec![],
        };
        let every = if all { self.words.of("all") } else { vec![] };
        // `Vendí todo …`: some languages say what was done before the name.
        let mut from = 0;
        while let Some(len) = at(self.low, from, &verb).or_else(|| at(self.low, from, &every)).filter(|len| *len > 0) {
            from += len;
            from += self.low[from..].iter().take_while(|c| c.is_whitespace()).count();
            if from >= self.low.len() {
                break;
            }
        }
        let mut cuts: Vec<usize> = fields.iter().map(|f| f.1).chain(shares.map(|a| a.at.start)).collect();
        cuts.extend(self.scan.amounts.iter().filter(|a| a.sure || a.percent).map(|a| a.at.start));
        cuts.extend(self.scan.days.iter().map(|d| d.at.start));
        let word = |of: &[String]| find(&self.low[from..], of).map(|r| r.start + from);
        cuts.extend(word(&verb));
        cuts.extend(word(&every));
        if !self.scan.days.is_empty() {
            cuts.extend(word(&self.words.of("end")));
        }
        if cuts.is_empty() {
            cuts.extend(self.scan.amounts.last().map(|a| a.at.start));
        }
        let cut = cuts.into_iter().filter(|c| *c >= from).min().unwrap_or(self.low.len());
        let front = self.without_balance(&clean(&self.text.chars().skip(from).take(cut - from).collect::<String>()));
        if !front.is_empty() {
            return (front, cut);
        }
        let spans: Vec<Range<usize>> = self.scan.amounts.iter().map(|a| a.at.clone()).chain(self.scan.days.iter().map(|d| d.at.clone())).chain(std::iter::once(0..from)).collect();
        let rest: String = self.text.chars().enumerate().map(|(i, c)| if spans.iter().any(|s| s.contains(&i)) { ' ' } else { c }).collect();
        (clean(&rest), cut)
    }

    fn without_balance(&self, name: &str) -> String {
        let mut c: Vec<char> = name.chars().collect();
        if let Some(r) = find(&low(name), &self.words.of("balance")) {
            c[r].fill(' ');
        }
        clean(&c.into_iter().collect::<String>())
    }
}
