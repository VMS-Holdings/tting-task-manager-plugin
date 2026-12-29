//! Reads a text by the words of the locale files when the model does not answer. It gives the same form as the model, so the same checks follow.
use crate::amount::{Is, Token, plain, scan};
use crate::model::Cat;
use crate::text::Texts;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

/// Asked from the top: the first word found tells the category.
const CATEGORIES: [Cat; 20] = {
    use Cat::*;
    [Rent, PensionSaving, Irp, HousingSub, JeonseLoan, Mortgage, Glasses, Medical, Uniform, Academy, Tuition, Hometown, Religious, Donation, CardMarket, CardTransit, CardCulture, CardDebit, CardCredit, Insurance]
};
const OTHERS: [&str; 7] = ["for_months", "monthly", "received", "other_year", "left_out", "device", "insurer"];
/// What a line of a payslip can name. The longest word wins, so local income tax is not taken for income tax.
const SLIP: [&str; 11] = ["slip", "slip_pay", "slip_bonus", "slip_free", "slip_health", "slip_care", "slip_employment", "slip_pension", "slip_tax", "slip_local", "sum"];
/// What the lines of this year name. `note_words.born_in` is read here too.
pub const NOTES: [&str; 15] = ["marriage", "mother", "father", "parents", "grandmother", "grandfather", "birth", "glasses", "medical", "religious", "rent", "academy", "uniform", "sme", "disabled"];
/// Words of an alphabet from this length on may go on: `church` is found in `churches`.
const LONG: usize = 5;
/// Letters between an amount and `x 12 months`.
const NEAR: usize = 10;
const APART: &str = ",.;:()[]/|、，。・·";

fn is_latin(c: char) -> bool {
    c.is_alphabetic() && (c as u32) < 0x250
}

/// Lower case without accents, letter for letter.
fn fold(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' => 'o',
        'ù'..='ü' => 'u',
        c => c,
    }
}

type Word = Vec<char>;

fn here(c: &[char], i: usize, w: &Word, whole: bool) -> bool {
    let end = i + w.len();
    let same = end <= c.len() && w.iter().zip(&c[i..end]).all(|(a, b)| *a == fold(*b));
    let edge = |x: Option<&char>| x.is_none_or(|x| !is_latin(*x));
    // `grand-mère` is not `mère`.
    let joined = i > 1 && c[i - 1] == '-' && is_latin(c[i - 2]);
    same && (!is_latin(w[0]) || i == 0 || (edge(c.get(i - 1)) && !joined)) && (!is_latin(w[w.len() - 1]) || (!whole && w.len() >= LONG) || edge(c.get(end)))
}

/// The words of the app's language and of Korean, since the papers are Korean. In the files `|` parts them.
pub struct Words<'a> {
    pub lang: &'a str,
    lists: HashMap<String, Vec<Word>>,
    months: Vec<(Word, i64)>,
}

impl<'a> Words<'a> {
    pub fn new(texts: &Texts, lang: &'a str) -> Self {
        let read = |key: &str| -> Vec<Vec<String>> {
            let langs = if lang == "ko" { vec!["ko"] } else { vec![lang, "ko"] };
            langs.into_iter().map(|l| texts.t(l, key, &[])).filter(|t| t != key).map(|t| t.split('|').map(String::from).collect()).collect()
        };
        let word = |w: &str| -> Option<Word> {
            let latin = w.trim().chars().next_back().is_some_and(is_latin);
            // The space of `월 ` tells a month's price from a month.
            let w = if latin { w.trim() } else { w.trim_start() };
            (!w.trim().is_empty()).then(|| w.chars().map(fold).collect())
        };
        let list = |key: &str| {
            let mut all: Vec<Word> = read(key).iter().flatten().filter_map(|w| word(w)).collect();
            all.sort_by_key(|w| std::cmp::Reverse(w.len()));
            all
        };
        let cats = CATEGORIES.iter().map(|c| c.key());
        let mut lists: HashMap<String, Vec<Word>> = cats.chain(OTHERS).chain(SLIP).map(|k| (k.to_string(), list(&format!("words.{k}")))).collect();
        lists.extend(NOTES.iter().map(|k| (format!("note.{k}"), list(&format!("note_words.{k}")))));
        lists.insert("born_in".into(), list("note_words.born_in"));
        // `January/Jan|February/Feb|...`: one place for each month.
        let mut months: Vec<(Word, i64)> = read("words.months")
            .iter()
            .flat_map(|year| (1..=12).zip(year))
            .flat_map(|(m, names)| names.split('/').filter_map(|w| word(w.trim())).map(|w| (w, m)).collect::<Vec<_>>())
            .collect();
        months.sort_by_key(|(w, _)| std::cmp::Reverse(w.len()));
        Words { lang, lists, months }
    }

    fn of(&self, key: &str) -> &[Word] {
        self.lists.get(key).map_or(&[], Vec::as_slice)
    }

    pub fn starts(&self, c: &[char], i: usize, key: &str) -> Option<usize> {
        self.of(key).iter().find(|w| i < c.len() && here(c, i, w, false)).map(Vec::len)
    }

    /// Whether one of the words stands right before `i`, as in `born in 1959`.
    pub fn ends(&self, c: &[char], i: usize, key: &str) -> bool {
        let i = if i > 0 && c[i - 1] == ' ' { i - 1 } else { i };
        self.of(key).iter().any(|w| i >= w.len() && here(&c[..i], i - w.len(), w, true))
    }

    /// The month a name or a number with its sign gives here, and its length.
    pub fn month_at(&self, c: &[char], i: usize) -> Option<(usize, i64)> {
        let inside = i >= c.len() || (c[i].is_ascii_digit() && i > 0 && c[i - 1].is_ascii_digit());
        self.months.iter().find(|(w, _)| !inside && here(c, i, w, true)).map(|(w, m)| (w.len(), *m))
    }

    pub fn find(&self, c: &[char], key: &str) -> Option<Range<usize>> {
        (0..c.len()).find_map(|i| self.starts(c, i, key).map(|len| i..i + len))
    }
}

/// One line with the numbers in it.
pub struct Line {
    pub text: String,
    pub c: Vec<char>,
    pub tokens: Vec<Token>,
}

pub struct Won {
    pub at: Range<usize>,
    pub value: i64,
    sure: bool,
}

impl Line {
    pub fn new(text: &str, words: &Words) -> Self {
        Line { text: text.into(), c: plain(text), tokens: scan(text, words) }
    }

    /// Amounts above zero.
    pub fn won(&self) -> Vec<Won> {
        let one = |t: &Token| match t.is {
            Is::Won { value, sure, neg: false } if value > 0 => Some(Won { at: t.at.clone(), value, sure }),
            _ => None,
        };
        self.tokens.iter().filter_map(one).collect()
    }

    pub fn months(&self) -> Vec<i64> {
        self.tokens.iter().filter_map(|t| if let Is::Month(m) = t.is { Some(m) } else { None }).collect()
    }

    pub fn has_percent(&self) -> bool {
        self.tokens.iter().any(|t| t.is == Is::Percent)
    }

    pub fn born(&self) -> Option<i64> {
        self.tokens.iter().find_map(|t| if let Is::Born(y) = t.is { Some(y) } else { None })
    }

    /// Whether it tells of a year that is not the one worked out here. `born`: years known to be someone's birth.
    pub fn is_other_year(&self, words: &Words, born: &BTreeSet<i64>) -> bool {
        let year = |t: &Token| matches!(t.is, Is::Year(y) if y != i64::from(crate::day::YEAR) && !born.contains(&y));
        self.tokens.iter().any(year) || words.find(&self.c, "other_year").is_some()
    }

    pub fn names_other_year(&self, words: &Words) -> bool {
        self.is_other_year(words, &BTreeSet::new())
    }

    /// What another year is told of in a line with several amounts: the first amount after its word, else the last one before it.
    /// Gives the amount and the words that tell it. Nothing when the line has only one amount: then all of it is of that year.
    pub fn of_other_years(&self, words: &Words, born: &BTreeSet<i64>) -> Vec<(i64, String)> {
        let won = self.won();
        if won.len() < 2 {
            return vec![];
        }
        let year = |t: &Token| matches!(t.is, Is::Year(y) if y != i64::from(crate::day::YEAR) && !born.contains(&y));
        let mut at: Vec<usize> = self.tokens.iter().filter(|t| year(t)).map(|t| t.at.start).collect();
        at.extend((0..self.c.len()).filter(|i| words.starts(&self.c, *i, "other_year").is_some()));
        at.sort_unstable();
        let text = |r: Range<usize>| self.text.chars().skip(r.start).take(r.len()).collect::<String>().trim().to_string();
        let mut out: Vec<(i64, String)> = vec![];
        for i in at {
            let after = won.iter().find(|w| w.at.start >= i).map(|w| (w.value, text(i..w.at.end)));
            let found = after.or_else(|| won.iter().rev().find(|w| w.at.end <= i).map(|w| (w.value, text(w.at.start..self.c.len()))));
            out.extend(found.filter(|f| !out.iter().any(|o| o.0 == f.0)));
        }
        out
    }

    /// Whether a word tells what its money was for.
    pub fn tells_what(&self, words: &Words) -> bool {
        self.category(words).is_some() || words.find(&self.c, "left_out").is_some() || words.find(&self.c, "other_year").is_some()
    }

    /// Where it says `매달`, or the `월 ` of `월 13,500원`. The `월 ` of `11월 ` and `12개월 ` says something else.
    fn monthly(&self, words: &Words) -> Vec<Range<usize>> {
        let starts = |i: &usize| *i == 0 || !self.c[i - 1].is_alphanumeric();
        let digit = |i: usize| self.c[..i].iter().rev().find(|x| **x != ' ').is_some_and(char::is_ascii_digit);
        (0..self.c.len()).filter(starts).filter_map(|i| words.starts(&self.c, i, "monthly").filter(|_| !digit(i)).map(|len| i..i + len)).collect()
    }

    /// How many months the amount is paid for when it stands right before them: `55만원씩 8개월`, `550,000 won x 12 months`.
    fn times(&self, won: &Won) -> Option<i64> {
        self.tokens.iter().find_map(|t| match t.is {
            Is::Months(n) if t.at.start >= won.at.end => {
                let between = &self.c[won.at.end..t.at.start];
                (n > 0 && between.len() <= NEAR && !between.iter().any(|x| APART.contains(*x) || x.is_ascii_digit())).then_some(n)
            }
            _ => None,
        })
    }

    /// Whether an amount for one month is meant, so its sum is that times the months.
    pub fn repeats(&self, value: i64, words: &Words) -> bool {
        self.won().iter().any(|w| w.value == value && self.times(w).map_or(!self.monthly(words).is_empty(), |n| n > 1))
    }

    /// The amount next to `received`: right before the word, or right after it where a language says it so.
    pub fn received(&self, words: &Words) -> Option<Won> {
        let word = (0..self.c.len()).filter_map(|i| words.starts(&self.c, i, "received").map(|len| i..i + len));
        let near = |r: &Range<usize>, w: &Won| {
            let between = if w.at.end <= r.start { w.at.end..r.start } else if w.at.start >= r.end { r.end..w.at.start } else { return None };
            let apart = self.c[between.clone()].iter().any(|x| APART.contains(*x));
            (!apart).then_some(between.len())
        };
        let all: Vec<(usize, Won)> = word.flat_map(|r| self.won().into_iter().filter_map(move |w| near(&r, &w).map(|n| (n, w)))).collect();
        all.into_iter().min_by_key(|x| x.0).map(|x| x.1)
    }

    /// Money that came back for something another line tells: `실손보험에서 40만원 받음`.
    pub fn is_refund(&self, words: &Words) -> bool {
        let one = self.received(words).is_some_and(|r| self.won().iter().all(|w| w.at == r.at));
        (one || (self.won().is_empty() && words.find(&self.c, "received").is_some())) && words.find(&self.c, "insurer").is_some() && !self.has_percent()
    }

    fn category(&self, words: &Words) -> Option<(Cat, Range<usize>)> {
        CATEGORIES.iter().find_map(|k| words.find(&self.c, k.key()).map(|at| (*k, at)))
    }

    /// The words around `at`, up to the numbers and marks beside them. Without `at`, the longest such piece.
    fn name(&self, at: Option<&Range<usize>>, cut: &[Range<usize>]) -> String {
        let cuts = |i: usize| cut.iter().chain(self.tokens.iter().map(|t| &t.at)).any(|r| r.contains(&i));
        let mut parts: Vec<Range<usize>> = vec![];
        for i in (0..self.c.len()).filter(|i| !cuts(*i) && !",;()[]|，、；".contains(self.c[*i])) {
            match parts.last_mut() {
                Some(p) if p.end == i => p.end += 1,
                _ => parts.push(i..i + 1),
            }
        }
        let clean = |p: &Range<usize>| {
            let mut from = p.start;
            // The `에` of `3월에 내 안경`: what sticks to a number belongs to it.
            if from > 0 && cuts(from - 1) && !is_latin(self.c[from]) {
                from = (from..p.end).find(|i| self.c[*i] == ' ' || at.is_some_and(|a| a.start == *i)).unwrap_or(p.end);
            }
            let text: String = self.text.chars().skip(from).take(p.end - from).collect();
            text.trim_matches(|c: char| c.is_whitespace() || ".:-–=+*•·/~'\"".contains(c)).split_whitespace().collect::<Vec<_>>().join(" ")
        };
        match at {
            Some(at) => parts.iter().find(|p| p.contains(&at.start)).map(clean).unwrap_or_default(),
            None => parts.iter().map(clean).max_by_key(|p| p.chars().count()).unwrap_or_default(),
        }
    }

    /// The line as one spending. `above`: the month a title over it names.
    pub fn spend(&self, n: usize, words: &Words, above: Option<i64>) -> Option<Value> {
        let back = self.received(words);
        let category = self.category(words);
        let won: Vec<Won> = self.won().into_iter().filter(|w| back.as_ref().is_none_or(|b| b.at != w.at)).collect();
        let first = won.iter().find(|w| w.sure).or(won.first())?;
        let count = self.times(first);
        let monthly = self.monthly(words);
        // Paid for someone who is not told from here.
        let family = ["mother", "father", "parents", "grandmother", "grandfather"].iter().any(|k| words.find(&self.c, &format!("note.{k}")).is_some());
        let months = self.months();
        let told = months.iter().min().zip(months.iter().max()).map(|(a, b)| (*a, *b)).or(above.map(|m| (m, m)));
        let (times, from, to) = match (count.map(|n| n.min(12)), told) {
            (Some(n), Some((a, b))) if a < b => (n, a, b),
            (Some(n), Some((a, _))) => (n, a, (a + n - 1).min(12)),
            (Some(n), None) => (n, 1, n.min(12)),
            (None, Some((a, b))) if !monthly.is_empty() => {
                let to = if a == b { 12 } else { b };
                let from = if a == 12 && b == 12 { 1 } else { a };
                (to - from + 1, from, to)
            }
            (None, Some((a, b))) => (1, a, b),
            (None, None) => (if monthly.is_empty() { 1 } else { 12 }, 1, 12),
        };
        let unsure = count.is_some_and(|n| n > 12) || won.iter().any(|w| w.sure && w.at != first.at && Some(w.value) != first.value.checked_mul(times));
        Some(json!({
            "type": "spend", "lines": [n],
            "category": category.as_ref().map(|c| c.0.key()), "title": self.name(category.as_ref().map(|c| &c.1), &monthly),
            "amount": first.value.saturating_mul(times), "refunded": back.map(|b| b.value),
            "from_month": from, "to_month": to, "person": if family { None } else { Some("me") }, "check": if unsure { vec!["amount"] } else { vec![] },
        }))
    }
}

#[derive(Default)]
struct Slip {
    lines: Vec<usize>,
    won: HashMap<&'static str, i64>,
}

impl Slip {
    fn is_whole(&self) -> bool {
        self.won.contains_key("slip_tax") && self.won.contains_key("slip_pension")
    }

    fn job(&self, name: &str) -> Value {
        let of = |k: &str| self.won.get(k).copied();
        let health = [of("slip_health"), of("slip_care")].into_iter().flatten().reduce(i64::saturating_add);
        json!({
            "type": "job", "lines": self.lines, "name": name, "from_month": 1, "to_month": 12,
            "pay_kind": "month", "pay": of("slip_pay"), "bonus": of("slip_bonus"), "held_kind": "month",
            "pension": of("slip_pension"), "health": health, "employment": of("slip_employment"), "income_tax": of("slip_tax"), "local_tax": of("slip_local"),
        })
    }
}

/// The names of a payslip in a line, each with the first amount after it.
fn labels(line: &Line, words: &Words) -> Vec<(&'static str, Option<i64>)> {
    let c = &line.c;
    let mut found: Vec<(&'static str, Range<usize>)> = vec![];
    let mut i = 0;
    while i < c.len() {
        let best = SLIP.iter().filter_map(|k| words.starts(c, i, k).map(|len| (*k, i..i + len))).max_by_key(|x| x.1.len());
        i = best.as_ref().map_or(i + 1, |b| b.1.end);
        found.extend(best);
    }
    let won: Vec<(usize, i64)> = line.tokens.iter().filter_map(|t| if let Is::Won { value, neg, .. } = t.is { Some((t.at.start, if neg { -value } else { value })) } else { None }).collect();
    let after = |n: usize| -> Vec<i64> {
        let end = found.get(n + 1).map_or(c.len(), |x| x.1.start);
        won.iter().filter(|w| (found[n].1.end..end).contains(&w.0)).map(|w| w.1).collect()
    };
    let amount = |n: usize| {
        let own = after(n);
        // `직책수당 200,000 (비과세)`
        let free = own.len() == 1 && found.get(n + 1).is_some_and(|x| x.0 == "slip_free") && after(n + 1).is_empty();
        own.first().copied().filter(|_| !free)
    };
    (0..found.len()).map(|n| (found[n].0, amount(n))).collect()
}

struct Slips {
    jobs: Vec<Value>,
    lines: HashSet<usize>,
    sums: Vec<usize>,
}

fn slips(lines: &[Line], words: &Words) -> Slips {
    let mut all: Vec<Slip> = vec![Slip::default()];
    let mut sums = vec![];
    for (n, line) in lines.iter().enumerate() {
        let labels = labels(line, words);
        if !labels.is_empty() && labels.iter().all(|l| l.0 == "sum") && line.category(words).is_none() {
            sums.push(n + 1);
            continue;
        }
        for (key, value) in labels {
            let Some(cur) = all.last_mut() else { continue };
            if key == "slip_free" && !cur.lines.is_empty() && !cur.is_whole() && !cur.lines.contains(&(n + 1)) {
                cur.lines.push(n + 1);
            }
            let Some(value) = value.filter(|_| !["slip", "slip_free", "sum"].contains(&key)) else { continue };
            // The next payslip begins where a whole one starts over.
            if cur.is_whole() && ["slip_pay", "slip_pension", "slip_tax"].contains(&key) {
                all.push(Slip::default());
            }
            let Some(cur) = all.last_mut() else { continue };
            let sum = cur.won.entry(key).or_insert(0);
            *sum = sum.saturating_add(value);
            if !cur.lines.contains(&(n + 1)) {
                cur.lines.push(n + 1);
            }
        }
    }
    all.retain(Slip::is_whole);
    let mut out = Slips { jobs: vec![], lines: HashSet::new(), sums: vec![] };
    for mut slip in all {
        let first = slip.lines[0];
        // The title over it, or the first line itself when the whole payslip is on one line.
        let above = (1..first).rev().find(|n| !lines[n - 1].text.is_empty());
        let title = [Some(first), above].into_iter().flatten().find_map(|n| words.find(&lines[n - 1].c, "slip").map(|at| (n, at)));
        let mut name = String::new();
        if let Some((n, at)) = title {
            let line = &lines[n - 1];
            let end = if line.won().is_empty() { at.end } else { line.c.len() };
            name = line.name(None, std::slice::from_ref(&(at.start..end)));
            if !slip.lines.contains(&n) {
                slip.lines.insert(0, n);
            }
        }
        out.lines.extend(&slip.lines);
        out.jobs.push(slip.job(&name));
    }
    if !out.jobs.is_empty() {
        out.lines.extend(&sums);
        out.sums = sums;
    }
    out
}

/// The same form as the answer of the model.
pub fn read(lines: &[Line], words: &Words) -> Value {
    let slips = slips(lines, words);
    let mut items = slips.jobs;
    let mut ignored: Vec<Value> = slips.sums.iter().map(|n| json!({ "line": n, "reason": "sum" })).collect();
    let mut above = None;
    for (n, line) in lines.iter().enumerate().map(|(n, l)| (n + 1, l)) {
        let has = |key: &str| words.find(&line.c, key).is_some();
        if slips.lines.contains(&n) {
            continue;
        }
        if line.won().is_empty() {
            above = if let [m] = line.months()[..] { Some(m) } else { None };
            continue;
        }
        let held = ["slip_health", "slip_care", "slip_employment", "slip_pension", "slip_tax"].into_iter().any(has);
        if has("left_out") {
            ignored.push(json!({ "line": n, "reason": "not_deductible" }));
        } else if line.category(words).is_some() && !held && !line.has_percent() && !line.is_refund(words) {
            items.extend(line.spend(n, words, above));
        } else if has("sum") {
            ignored.push(json!({ "line": n, "reason": "sum" }));
        }
    }
    json!({ "items": items, "ignored": ignored })
}
