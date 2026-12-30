//! Finds words of the screen's language in a text: names, days, how often. The words are in the locale files under `words`.
use crate::text::Texts;
use crate::time::{month_end, plus, read_day, weekday};
use chrono::{Datelike, NaiveDate};

/// How far ahead a day without a year may roll into the next year before the person is asked to check it.
const FAR: i64 = 180;
/// A day somebody did a task can be this many days ago.
pub const BACK: i64 = 30;
/// Lengths and times of day are not read, and do not belong in a name either.
const CLOCK: &[&str] = &[
    "시간", "시", "분", "時間", "時", "分钟", "小时", "点钟", "分", "点", "hours", "hour", "hrs", "hr", "h", "minutes", "minute", "mins", "min", "am", "pm", "a.m.", "p.m.",
    "o'clock", "horas", "hora", "minutos", "minuto", "heures", "heure",
];

pub struct Words<'a> {
    pub texts: &'a Texts,
    pub lang: &'a str,
}

impl Words<'_> {
    pub fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }

    fn list(&self, key: &str) -> Vec<String> {
        self.t(&format!("words.{key}")).split('|').map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect()
    }

    fn months(&self) -> Vec<String> {
        self.t("share.months").split('|').map(|m| m.trim().to_lowercase()).collect()
    }

    /// Cuts a text into sentences and items of a list. A point between two digits is part of a number.
    pub fn cut(&self, text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let digit = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(char::is_ascii_digit);
        let mut out = vec![String::new()];
        for (i, c) in chars.iter().enumerate() {
            let number = matches!(c, '.' | ',') && digit(i.checked_sub(1)) && digit(Some(i + 1));
            if !number && "\n\r,.;!?、，。；！？…".contains(*c) {
                out.push(String::new());
            } else if let Some(last) = out.last_mut() {
                last.push(*c);
            }
        }
        out.into_iter().filter(|p| p.chars().any(char::is_alphanumeric)).collect()
    }
}

/// How words of a script are set apart: letters with spaces between words, hangul with endings on them, or no spaces at all.
#[derive(PartialEq, Clone, Copy)]
enum Script {
    Letter,
    Hangul,
    Digit,
    Close,
    None,
}

fn script(c: char) -> Script {
    match c {
        '\u{AC00}'..='\u{D7A3}' => Script::Hangul,
        '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' => Script::Close,
        _ if c.is_ascii_digit() => Script::Digit,
        _ if c.is_alphabetic() => Script::Letter,
        _ => Script::None,
    }
}

/// Where a word may stand inside a run of hangul.
#[derive(PartialEq, Clone, Copy)]
pub enum At {
    Any,
    /// At the start of a word: "방" is not in "안방".
    Head,
    /// With nothing after it but endings: "지우" is not in "지우기".
    Whole,
    /// The same as `Any`, and never as a plural: "las mañanas" are not tomorrow.
    Exact,
}

enum Part {
    Lit(char),
    Gap,
    /// `{n}`, `{m}` or `{d}`.
    Num,
    /// `{month}`: the name of a month.
    Month,
}

fn parts(pattern: &str) -> Vec<Part> {
    let (mut out, mut rest) = (vec![], pattern);
    while let Some(c) = rest.chars().next() {
        if let Some((name, after)) = rest.strip_prefix('{').and_then(|r| r.split_once('}')) {
            out.push(if name == "month" { Part::Month } else { Part::Num });
            rest = after;
            continue;
        }
        out.push(if c.is_whitespace() { Part::Gap } else { Part::Lit(low(c)) });
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Both apostrophes are the same letter.
fn low(c: char) -> char {
    if c == '’' { '\'' } else { c.to_lowercase().next().unwrap_or(c) }
}

pub fn folded(text: &str) -> String {
    text.chars().map(low).collect()
}

/// What a day in the text means.
#[derive(Clone, Copy, PartialEq)]
pub enum Sense {
    /// The nearest one from today on.
    Ahead,
    /// The nearest one up to today.
    Behind,
}

/// What one piece says about time.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct When {
    pub every: Option<(i64, &'static str)>,
    /// By its date, or by a word such as "yesterday".
    pub day: Option<Found>,
    /// 0 is Monday.
    pub weekdays: Vec<usize>,
    /// The day is a limit.
    pub until: bool,
}

impl When {
    /// The one day it means, a weekday included.
    pub fn on(&self, today: NaiveDate, sense: Sense) -> Option<Found> {
        self.day.or_else(|| self.weekdays.first().map(|n| Found { day: Some(near(today, *n, sense)), sure: true }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    /// None: the text names a day that does not exist or is out of reach.
    pub day: Option<NaiveDate>,
    pub sure: bool,
}

/// One piece of text. What was found in it is crossed out, so nothing is read twice.
#[derive(Clone)]
pub struct Piece<'a> {
    words: &'a Words<'a>,
    text: Vec<char>,
    low: Vec<char>,
    used: Vec<bool>,
}

impl<'a> Piece<'a> {
    pub fn new(words: &'a Words<'a>, text: &str) -> Self {
        let text: Vec<char> = text.chars().collect();
        Piece { words, low: text.iter().map(|c| low(*c)).collect(), used: vec![false; text.len()], text }
    }

    fn joined(&self, i: usize, j: usize) -> bool {
        let (a, b) = (script(self.low[i]), script(self.low[j]));
        a == b && matches!(a, Script::Letter | Script::Hangul | Script::Digit) && !self.used[i] && !self.used[j]
    }

    fn ends_word(&self, end: usize) -> bool {
        end == self.low.len() || end == 0 || !self.joined(end - 1, end)
    }

    /// The rest of the word from `i` on is nothing but endings.
    fn only_endings(&self, i: usize) -> bool {
        if self.ends_word(i) {
            return true;
        }
        let ends = self.words.list("strip").into_iter().chain(self.words.list("until"));
        ends.into_iter().any(|e| self.spells(i, &e) && self.only_endings(i + e.chars().count()))
    }

    fn spells(&self, i: usize, word: &str) -> bool {
        word.chars().enumerate().all(|(n, c)| self.low.get(i + n) == Some(&low(c)))
    }

    fn matches(&self, pattern: &[Part], start: usize) -> Option<(usize, Vec<i64>)> {
        let (mut i, mut nums) = (start, vec![]);
        for p in pattern {
            match p {
                Part::Gap => {
                    while self.low.get(i).is_some_and(|c| c.is_whitespace()) {
                        i += 1;
                    }
                }
                Part::Lit(c) => {
                    if self.low.get(i) != Some(c) || self.used[i] {
                        return None;
                    }
                    i += 1;
                }
                Part::Num => {
                    let digits: String = self.low[i..].iter().take_while(|c| c.is_ascii_digit()).take(5).collect();
                    if digits.is_empty() || self.used[i] {
                        return None;
                    }
                    i += digits.len();
                    nums.push(digits.parse().ok()?);
                }
                Part::Month => {
                    let names = self.words.months();
                    let n = names.iter().position(|m| self.spells(i, m))?;
                    i += names[n].chars().count();
                    nums.push(n as i64 + 1);
                }
            }
        }
        (i > start).then_some((i, nums))
    }

    fn find(&self, pattern: &str, at: At) -> Option<(usize, usize, Vec<i64>)> {
        let parts = parts(pattern);
        (0..self.low.len()).find_map(|i| {
            let (mut end, nums) = self.matches(&parts, i)?;
            let first = script(self.low[i]);
            if i > 0 && self.joined(i - 1, i) && (first != Script::Hangul || !matches!(at, At::Any | At::Exact)) {
                return None;
            }
            if at != At::Exact && script(self.low[end - 1]) == Script::Letter && self.low.get(end) == Some(&'s') && !self.ends_word(end) {
                end += 1;
            }
            let fits = match script(self.low[end - 1]) {
                Script::Hangul => at != At::Whole || self.only_endings(end),
                _ => self.ends_word(end),
            };
            fits.then_some((i, end, nums))
        })
    }

    fn cross(&mut self, from: usize, to: usize) {
        self.used[from..to].fill(true);
    }

    /// Crosses the pattern out and gives its numbers.
    pub fn take(&mut self, pattern: &str, at: At) -> Option<Vec<i64>> {
        let (from, to, nums) = self.find(pattern, at)?;
        self.cross(from, to);
        if at != At::Head {
            self.drop_ending(to);
        }
        Some(nums)
    }

    /// Endings of a word that was read are not part of a name.
    fn drop_ending(&mut self, mut i: usize) {
        while self.low.get(i).is_some_and(|c| script(*c) == Script::Hangul) && !self.used[i] && !self.words.list("until").iter().any(|u| self.spells(i, u)) {
            self.used[i] = true;
            i += 1;
        }
    }

    pub fn take_any(&mut self, key: &str, at: At) -> bool {
        self.words.list(key).into_iter().any(|w| self.take(&w, at).is_some())
    }

    /// Every one of `names` that is in the text, the longest first.
    pub fn names<T: Copy>(&mut self, names: &[(String, T)], at: At) -> Vec<T> {
        let mut order: Vec<&(String, T)> = names.iter().filter(|(n, _)| !n.trim().is_empty()).collect();
        order.sort_by_key(|(n, _)| std::cmp::Reverse(n.chars().count()));
        order.into_iter().filter(|(n, _)| self.take(&escape(n), at).is_some()).map(|(_, x)| *x).collect()
    }

    /// The longest of `names` in the text, and where it stood.
    pub fn name<T: Copy>(&mut self, names: &[(String, T)], at: At) -> Option<(T, (usize, usize))> {
        let mut order: Vec<&(String, T)> = names.iter().filter(|(n, _)| !n.trim().is_empty()).collect();
        order.sort_by_key(|(n, _)| std::cmp::Reverse(n.chars().count()));
        let (x, from, to) = order.into_iter().find_map(|(n, x)| self.find(&escape(n), at).map(|(from, to, _)| (*x, from, to)))?;
        self.cross(from, to);
        Some((x, (from, to)))
    }

    /// In a language that puts the main word last, "고양이 화장실" is no toilet: words nothing was found in stand before it.
    /// Then the name goes back into the text.
    pub fn described(&mut self, (from, to): (usize, usize)) -> bool {
        let strip = self.words.list("strip");
        let before = Piece { words: self.words, text: self.text[..from].to_vec(), low: self.low[..from].to_vec(), used: self.used[..from].to_vec() };
        let part = script(self.low[from]) != Script::Letter && before.runs().iter().flat_map(|(_, run)| run).any(|t| !strip.contains(t));
        if part {
            self.used[from..to].fill(false);
        }
        part
    }

    /// The one who writes. "我" is not in "我们".
    pub fn speaker(&mut self) -> bool {
        let mut p = self.clone();
        while p.take_any("we", At::Head) {}
        let found = self.words.list("me").iter().find_map(|w| p.find(w, At::Head));
        if let Some((from, to, _)) = &found {
            self.cross(*from, *to);
        }
        found.is_some()
    }

    /// Reads and crosses out all that says when. Dates come first, since they hold numbers and letters of the others,
    /// and weekdays of one letter last.
    pub fn when(&mut self, today: NaiveDate, sense: Sense) -> When {
        while self.take_any("day_part", At::Exact) {}
        let date = self.date(today, sense);
        let every = self.every();
        let mut weekdays = self.weekdays();
        let day = date.or_else(|| self.day_word(today, sense));
        weekdays.extend(self.close_weekdays());
        weekdays.sort_unstable();
        weekdays.dedup();
        When { every, day, weekdays, until: self.until() }
    }

    /// "until Friday", "까지": the day is a limit.
    fn until(&mut self) -> bool {
        self.take_any("until", At::Any)
    }

    /// `{n}` days, weeks, months or years, or one of the words for one of them. A word that ends inside a weekday is none:
    /// "每周" in "每周六", while "每周一次" is once a week.
    fn every(&mut self) -> Option<(i64, &'static str)> {
        let mut p = self.clone();
        p.weekdays();
        let named: Vec<bool> = p.used.iter().zip(&self.used).map(|(now, before)| *now && !before).collect();
        let whole = |to: usize| !(named[to - 1] && named.get(to) == Some(&true));
        let units = ["day", "week", "month", "year"];
        let counted = units.iter().map(|unit| (format!("every_{unit}"), *unit));
        let words = ["daily", "weekly", "monthly", "yearly"].iter().zip(units).map(|(key, unit)| (key.to_string(), unit));
        for (key, unit) in counted.chain(words) {
            for pattern in self.words.list(&key) {
                if let Some((_, _, nums)) = self.find(&pattern, At::Any).filter(|(_, to, _)| whole(*to)) {
                    self.take(&pattern, At::Any);
                    return Some((nums.first().copied().unwrap_or(1), unit));
                }
            }
        }
        None
    }

    /// The ways to write each weekday. One place of the list can hold several: "周日/周天".
    fn weekday_forms(&self, long: bool) -> Vec<(String, usize)> {
        let all = ["weekdays", "weekdays_short"].map(|key| self.words.list(key));
        let forms = all.iter().flat_map(|list| list.iter().enumerate().take(7)).flat_map(|(n, x)| x.split('/').map(move |w| (w.trim().to_string(), n)));
        let mut forms: Vec<(String, usize)> = forms.filter(|(w, _)| (w.chars().count() > 1) == long).collect();
        forms.sort_by_key(|(w, _)| std::cmp::Reverse(w.chars().count()));
        forms
    }

    fn weekdays(&mut self) -> Vec<usize> {
        let mut out = vec![];
        for (name, n) in self.weekday_forms(true) {
            while self.take(&name, At::Any).is_some() {
                out.push(n);
            }
        }
        out
    }

    /// Weekdays of one letter, "화·목" or "月水金". One alone counts only when the letter does not also count days or months.
    fn close_weekdays(&mut self) -> Vec<usize> {
        let ambiguous = self.words.t("words.date");
        let short = self.weekday_forms(false);
        let nth = |c: char| short.iter().find(|(w, _)| w.starts_with(c)).map(|(_, n)| *n);
        let mut out = vec![];
        let mut i = 0;
        while i < self.low.len() {
            let open = i == 0 || self.used[i - 1] || !self.low[i - 1].is_alphanumeric();
            // "健太が火・木に": right after an ending only several of them are weekdays.
            let after_ending = i > 0 && kana(self.low[i - 1]) && !solid(self.low[i - 1]);
            if self.used[i] || !(open || after_ending) || nth(self.low[i]).is_none() {
                i += 1;
                continue;
            }
            let (mut run, mut at) = (vec![i], i + 1);
            while at < self.low.len() && !self.used[at] {
                if nth(self.low[at]).is_some() {
                    run.push(at);
                } else if !"·・/&~- ".contains(self.low[at]) {
                    break;
                }
                at += 1;
            }
            let closed = |end: usize, many: bool| {
                let until = self.words.list("until").iter().any(|u| self.spells(end, u));
                let ending = many && self.words.list("strip").iter().any(|u| self.spells(end, u));
                end == self.low.len() || self.used[end] || !self.low[end].is_alphanumeric() || until || ending
            };
            while let Some(last) = run.last() {
                let sure = run.len() > 1 || !ambiguous.contains(self.low[*last]) || self.words.list("until").iter().any(|u| self.spells(last + 1, u));
                if closed(last + 1, run.len() > 1) && sure && (open || run.len() > 1) {
                    break;
                }
                run.pop();
            }
            if let Some(last) = run.last().copied() {
                out.extend(run.iter().filter_map(|k| nth(self.low[*k])));
                self.cross(i, last + 1);
                self.drop_ending(last + 1);
                i = last;
            }
            i += 1;
        }
        out
    }

    fn date(&mut self, today: NaiveDate, sense: Sense) -> Option<Found> {
        let iso = (0..self.low.len()).find(|i| self.low.len() >= i + 10 && read_day(&self.low[*i..i + 10].iter().collect::<String>()).is_some());
        if let Some(i) = iso {
            let day = read_day(&self.low[i..i + 10].iter().collect::<String>());
            self.cross(i, i + 10);
            return Some(Found { day: day.filter(|d| (*d >= today) == (sense == Sense::Ahead) || *d == today), sure: true });
        }
        for pattern in self.words.list("date") {
            let Some((from, _, _)) = self.find(&pattern, At::Any) else { continue };
            let nums = self.take(&pattern, At::Any)?;
            let day_first = pattern.find("{d}") < pattern.find("{m}").or(pattern.find("{month}"));
            let (m, d) = if day_first { (*nums.get(1)?, *nums.first()?) } else { (*nums.first()?, *nums.get(1)?) };
            let year = self.year_before(from);
            return Some(of_date(m as u32, d as u32, year, today, sense));
        }
        None
    }

    fn day_word(&mut self, today: NaiveDate, sense: Sense) -> Option<Found> {
        let sure = |day| Some(Found { day: Some(day), sure: true });
        if self.take_any("month_end", At::Exact) {
            let end = month_end(today);
            return sure(if sense == Sense::Ahead || end == today { end } else { plus(NaiveDate::from_ymd_opt(today.year(), today.month(), 1)?, -1) });
        }
        let words = [("before_yesterday", -2), ("yesterday", -1), ("after_tomorrow", 2), ("tomorrow", 1), ("today", 0)];
        words.into_iter().find(|(key, _)| self.take_any(key, At::Exact)).and_then(|(_, by)| sure(plus(today, by)))
    }

    /// A year of four digits right before a date.
    fn year_before(&mut self, at: usize) -> Option<i32> {
        let end = (0..at).rev().find(|i| self.low[*i].is_ascii_digit())?;
        let start = (end + 1).checked_sub(4)?;
        let year: String = self.low[start..=end].iter().collect();
        let year = year.parse::<i32>().ok().filter(|y| at - end <= 4 && (2000..2200).contains(y))?;
        self.cross(start, at);
        Some(year)
    }

    fn drop_clock(&mut self) {
        let mut i = 0;
        while i < self.low.len() {
            if self.used[i] || !self.low[i].is_ascii_digit() {
                i += 1;
                continue;
            }
            let mut end = i;
            while self.low.get(end).is_some_and(|c| c.is_ascii_digit() || matches!(c, ':' | '.')) {
                end += 1;
            }
            let clock = self.low[i..end].contains(&':');
            let gap = self.low[end..].iter().take_while(|c| c.is_whitespace()).count();
            let mut units: Vec<&str> = CLOCK.to_vec();
            units.sort_by_key(|u| std::cmp::Reverse(u.chars().count()));
            let unit = units.iter().find(|u| {
                let to = end + gap + u.chars().count();
                self.spells(end + gap, u) && (script(self.low[to - 1]) != Script::Letter || self.ends_word(to))
            });
            if let Some(u) = unit {
                let to = end + gap + u.chars().count();
                self.cross(i, to);
                self.drop_ending(to);
                end = to;
            } else if clock {
                self.cross(i, end);
            }
            i = end.max(i + 1);
        }
    }

    /// The words nothing was found in: what is left for a name. Endings and small words go from its two ends, and from before
    /// what was crossed out, but stay inside it.
    pub fn rest(&mut self) -> String {
        self.drop_clock();
        let mut runs = self.runs();
        for (after, run) in &mut runs {
            self.trim_end(run);
            if *after && let Some(first) = run.first_mut() {
                *first = self.trim_particle(first);
            }
        }
        for (_, run) in &mut runs {
            self.trim_start(run);
            if !run.is_empty() {
                break;
            }
        }
        let name = runs.into_iter().flat_map(|(_, run)| run).filter(|t| t.chars().any(char::is_alphanumeric)).collect::<Vec<_>>().join(" ");
        let mut chars = name.chars();
        match chars.next() {
            Some(c) if script(c) == Script::Letter => c.to_uppercase().chain(chars).collect(),
            _ => name,
        }
    }

    /// The words between the places that are crossed out, and whether a run comes after such a place.
    fn runs(&self) -> Vec<(bool, Vec<String>)> {
        let mut out = vec![(false, String::new())];
        for (c, used) in self.text.iter().zip(&self.used) {
            match out.last_mut() {
                Some((_, run)) if !used => run.push(*c),
                Some((_, run)) if !run.is_empty() => out.push((true, String::new())),
                Some((after, _)) => *after = true,
                None => {}
            }
        }
        out.into_iter().map(|(after, run)| (after, split(&run))).collect()
    }

    fn phrases(&self) -> Vec<Vec<String>> {
        let mut all: Vec<Vec<String>> = self.words.list("strip").iter().map(|w| folded(w).split_whitespace().map(String::from).collect()).collect();
        all.sort_by_key(|w| std::cmp::Reverse(w.len()));
        all
    }

    fn trim_start(&self, run: &mut Vec<String>) {
        let phrases = self.phrases();
        let same = |run: &[String], w: &[String]| run.len() >= w.len() && run.iter().zip(w).all(|(a, b)| folded(a) == *b);
        while let Some(w) = phrases.iter().find(|w| same(run, w)) {
            run.drain(..w.len());
        }
        // Small words of Chinese stand at the start without a space. Kana there belongs to the word.
        let Some(first) = run.first().filter(|t| t.starts_with(|c| script(c) == Script::Close)).cloned() else { return };
        let han = |w: &&String| w.chars().all(|c| script(c) == Script::Close && !kana(c));
        let cut = longest(self.words.list("strip")).iter().filter(han).find_map(|w| first.strip_prefix(w.as_str()).map(String::from));
        if let Some(cut) = cut.filter(|c| c.chars().count() > 1) {
            run[0] = cut;
        }
    }

    fn trim_end(&self, run: &mut Vec<String>) {
        let phrases = self.phrases();
        let same = |run: &[String], w: &[String]| run.len() >= w.len() && run[run.len() - w.len()..].iter().zip(w).all(|(a, b)| folded(a) == *b);
        while let Some(w) = phrases.iter().find(|w| same(run, w)) {
            run.truncate(run.len() - w.len());
        }
        let Some(last) = run.last_mut().filter(|t| t.ends_with(|c| matches!(script(c), Script::Hangul | Script::Close))) else { return };
        // "이" and "가" stay: many names end in them.
        let ends = longest(self.words.list("strip")).into_iter().filter(|w| !["이", "가"].contains(&w.as_str()));
        let cut = ends.into_iter().find_map(|e| last.strip_suffix(e.as_str()).map(String::from));
        if let Some(cut) = cut.filter(|c| c.chars().count() > 1) {
            *last = cut;
        }
    }

    /// "に水やり" after a weekday: the particle belongs to the weekday.
    fn trim_particle(&self, word: &str) -> String {
        let ends = longest(self.words.list("strip"));
        let cut = ends.iter().filter(|e| e.chars().all(|c| script(c) == Script::Close)).find_map(|e| word.strip_prefix(e.as_str()));
        cut.unwrap_or(word).to_string()
    }

    /// Each word left that may be a part of a name.
    pub fn hints(&self) -> Vec<Hint> {
        let strip: Vec<String> = self.words.list("strip").iter().map(|w| folded(w)).collect();
        let words = self.runs().into_iter().flat_map(|(_, run)| run).flat_map(|t| parted(&t)).filter(|t| !strip.contains(t) && !t.chars().any(|c| script(c) == Script::Close));
        let hint = |t: String| {
            let hangul = t.chars().any(|c| script(c) == Script::Hangul);
            let cut = strip.iter().filter(|_| hangul).filter_map(|e| t.strip_suffix(e.as_str())).map(String::from);
            Hint(std::iter::once(t.clone()).chain(cut).filter(|x| x.chars().count() >= if hangul { 2 } else { 4 }).collect())
        };
        words.map(hint).collect()
    }

    /// For text without spaces: the names of which a word is in the text, a word that no other name has. Without one, the only
    /// name whose letters are all there: "洗了碗" is "洗碗".
    pub fn shared<T: Copy>(&mut self, names: &[(String, T)]) -> Vec<T> {
        let names: Vec<(Vec<char>, T)> = names.iter().map(|(n, x)| (n.chars().map(low).collect(), *x)).collect();
        let mut out = vec![];
        for len in (2..=self.low.len()).rev() {
            for i in 0..=self.low.len() - len {
                let word = self.low[i..i + len].to_vec();
                if self.used[i..i + len].contains(&true) || !solid(word[0]) || !solid(word[len - 1]) {
                    continue;
                }
                let hits: Vec<T> = names.iter().filter(|(n, _)| n.windows(len).any(|w| w == word)).map(|(_, x)| *x).collect();
                if !hits.is_empty() {
                    self.cross(i, i + len);
                }
                if let [one] = hits.as_slice() {
                    out.push(*one);
                }
            }
        }
        if out.is_empty() {
            let hits: Vec<(usize, T)> = names.iter().filter_map(|(n, x)| Some((self.letters_of(n)?, *x))).collect();
            let most = hits.iter().map(|(n, _)| *n).max();
            let mut best = hits.into_iter().filter(|(n, _)| Some(*n) == most);
            if let (Some((_, one)), None) = (best.next(), best.next()) {
                out.push(one);
            }
        }
        out
    }

    /// How many letters of a name are in the text, when all are: its ending and particles between its words do not count.
    fn letters_of(&self, name: &[char]) -> Option<usize> {
        let mut runs: Vec<&[char]> = name.chunk_by(|a, b| solid(*a) == solid(*b)).collect();
        if runs.last().is_some_and(|r| runs_on(r)) {
            runs.pop();
        }
        let mut n = 0;
        for run in runs {
            let word = if runs_on(run) { run.strip_suffix(&['の']).or(run.strip_suffix(&['を'])).unwrap_or(run) } else { run };
            let there = if runs_on(run) { word.len() < 2 || self.low.windows(word.len()).any(|w| w == word) } else { word.iter().all(|c| self.low.contains(c)) };
            if !there {
                return None;
            }
            n += word.len();
        }
        (n > 1).then_some(n)
    }
}

/// Hiragana between or after the letters that carry a word.
fn runs_on(run: &[char]) -> bool {
    run.first().is_some_and(|c| !solid(*c))
}

fn kana(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30FF}')
}

/// A letter that carries a word: Chinese ones and katakana, not the hiragana of endings.
fn solid(c: char) -> bool {
    script(c) == Script::Close && !matches!(c, '\u{3040}'..='\u{309F}')
}

fn longest(mut words: Vec<String>) -> Vec<String> {
    words.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
    words
}

fn split(run: &str) -> Vec<String> {
    run.split_whitespace().map(|t| t.trim_matches(|c: char| !c.is_alphanumeric() && !"()[]".contains(c)).to_string()).filter(|t| !t.is_empty()).collect()
}

/// "l’aspirateur" holds two words.
fn parted(word: &str) -> Vec<String> {
    folded(word).split('\'').map(String::from).filter(|w| !w.is_empty()).collect()
}

/// A word of the text, as it stands and without each ending it could have.
pub struct Hint(Vec<String>);

impl Hint {
    pub fn fits(&self, name: &str) -> bool {
        name.split_whitespace().flat_map(parted).any(|w| self.0.iter().any(|h| w.starts_with(h.as_str())))
    }
}

/// A name can hold the braces that mark numbers in a pattern.
fn escape(name: &str) -> String {
    name.replace('{', "(")
}

fn of_date(m: u32, d: u32, year: Option<i32>, today: NaiveDate, sense: Sense) -> Found {
    let now = (today.month(), today.day());
    let guess = match sense {
        Sense::Ahead => today.year() + i32::from((m, d) < now),
        Sense::Behind => today.year() - i32::from((m, d) > now),
    };
    let day = NaiveDate::from_ymd_opt(year.unwrap_or(guess), m, d);
    match (day, sense) {
        (Some(x), Sense::Ahead) if x >= today => Found { day, sure: year.is_some() || x <= plus(today, FAR) },
        (Some(x), Sense::Behind) if x <= today && x >= plus(today, -BACK) => Found { day, sure: true },
        _ => Found { day: None, sure: false },
    }
}

/// The nearest such weekday, today included.
pub fn near(today: NaiveDate, day: usize, sense: Sense) -> NaiveDate {
    let step = if sense == Sense::Ahead { 1 } else { -1 };
    (0..7).map(|n| plus(today, n * step)).find(|d| weekday(*d) == day).unwrap_or(today)
}

/// The day written in `text`, and whether the text says nothing else.
pub fn day_in(words: &Words, text: &str, today: NaiveDate, sense: Sense) -> Option<(Found, bool)> {
    let mut p = Piece::new(words, text);
    let found = p.when(today, sense).on(today, sense)?;
    let alone = p.rest().is_empty();
    Some((found, alone))
}
