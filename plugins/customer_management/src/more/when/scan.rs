//! Finds what a text says about days and hours, in the order it says it. Nothing is decided here.
use super::words::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unit {
    Minute,
    Hour,
    HourHalf,
    Day,
    Week,
    Month,
    Year,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Am,
    Pm,
    Dawn,
    Night,
}

/// Which one of the weekdays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Near {
    Plain,
    Next,
    NextWeek,
    Last,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fact {
    /// Day 0 is the last of the month.
    Date { year: Option<i32>, month: u32, day: u32 },
    Year(i32),
    Month(u32),
    /// Of a month.
    Day(u32),
    MonthEnd,
    EndOf,
    Weekday(u32, Near),
    /// So many units from now. Hours and minutes count from this moment.
    Away(Unit, i64),
    /// This, the next or the last week, month or year.
    Shift(Unit, i64),
    Tonight,
    Said(Part),
    Noon,
    Midnight,
    /// `exact`: written the 24-hour way.
    Clock { hour: u32, minute: u32, exact: bool },
    Length(i64),
    To,
}

pub struct Scan<'a> {
    text: &'a [char],
    at: usize,
    lang: &'a str,
    pub facts: Vec<Fact>,
    /// Where the last fact ended.
    end: usize,
}

fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

fn latin(c: char) -> bool {
    c.is_ascii_alphabetic()
}

impl<'a> Scan<'a> {
    pub fn all(text: &'a [char], lang: &'a str) -> Vec<Fact> {
        let mut s = Scan { text, at: 0, lang, facts: vec![], end: 0 };
        while s.at < text.len() {
            if !(s.numeric() || s.counted() || s.phrase()) {
                s.pass();
            }
        }
        s.facts
    }

    fn peek(&self, ahead: usize) -> char {
        self.text.get(self.at + ahead).copied().unwrap_or('\0')
    }

    fn spaces(&mut self) {
        while self.peek(0) == ' ' {
            self.at += 1;
        }
    }

    /// Where `word` ends when it stands here as a whole word. A space in it matches any number of spaces, in CJK also none.
    fn ends(&self, word: &str) -> Option<usize> {
        let first = word.chars().next()?;
        if latin(first) && self.at > 0 && latin(self.text[self.at - 1]) {
            return None;
        }
        let mut i = self.at;
        let mut last = ' ';
        for c in word.chars() {
            if c == ' ' {
                let from = i;
                while self.text.get(i) == Some(&' ') {
                    i += 1;
                }
                if i == from && latin(last) {
                    return None;
                }
            } else if self.text.get(i) == Some(&c) {
                i += 1;
            } else {
                return None;
            }
            last = c;
        }
        (!latin(last) || !self.text.get(i).copied().is_some_and(latin)).then_some(i)
    }

    /// Takes the longest word of the table that stands here.
    fn take<T: Copy>(&mut self, table: &[(&str, T)]) -> Option<T> {
        let (end, found) = table.iter().filter_map(|(w, v)| Some((self.ends(w)?, *v))).max_by_key(|(end, _)| *end)?;
        self.at = end;
        Some(found)
    }

    /// Takes a word after any spaces, or stays.
    fn then<T: Copy>(&mut self, table: &[(&str, T)]) -> Option<T> {
        let from = self.at;
        self.spaces();
        let found = self.take(table);
        if found.is_none() {
            self.at = from;
        }
        found
    }

    fn found(&mut self, fact: Fact) -> bool {
        self.facts.push(fact);
        self.end = self.at;
        true
    }

    /// Nothing but spaces since the last fact.
    fn joined(&self) -> bool {
        self.text[self.end.min(self.at)..self.at].iter().all(|c| *c == ' ')
    }

    /// Up to `most` digits, not cut out of a longer number.
    fn digits(&mut self, most: usize) -> Option<(i64, usize)> {
        let n = self.text[self.at..].iter().take_while(|c| c.is_ascii_digit()).count();
        if n == 0 || n > most {
            return None;
        }
        let value = self.text[self.at..self.at + n].iter().collect::<String>().parse().ok()?;
        self.at += n;
        Some((value, n))
    }

    /// Past a word or a number nothing was made of.
    fn pass(&mut self) {
        let c = self.peek(0);
        self.at += 1;
        if latin(c) {
            while latin(self.peek(0)) {
                self.at += 1;
            }
        } else if c.is_ascii_digit() {
            while self.peek(0).is_ascii_digit() || ("-./,:".contains(self.peek(0)) && self.peek(1).is_ascii_digit()) {
                self.at += 1;
            }
        }
    }

    fn day_first(&self) -> bool {
        ["es", "fr", "pt-BR"].contains(&self.lang)
    }

    /// 2027-01-05, 5/1/2027, 1/5 and 15:30.
    fn numeric(&mut self) -> bool {
        let from = self.at;
        let fact = self.numeric_fact();
        // What goes on after it is a phone number or the like.
        let signs = if matches!(fact, Some(Fact::Clock { .. })) { ":" } else { "-/:" };
        let cut = self.peek(0).is_ascii_digit() || (signs.contains(self.peek(0)) && self.peek(1).is_ascii_digit());
        match fact {
            Some(f) if !cut => self.found(f),
            _ => {
                self.at = from;
                false
            }
        }
    }

    fn numeric_fact(&mut self) -> Option<Fact> {
        let (a, a_len) = self.digits(4)?;
        let sep = self.peek(0);
        self.at += 1;
        if sep == ':' {
            let (minute, 2) = self.digits(2)? else { return None };
            if self.peek(0) == ':' && self.peek(1).is_ascii_digit() {
                self.at += 3;
            }
            let exact = a > 12 || a == 0 || (a_len == 2 && a < 10);
            return (a <= 24 && minute < 60).then_some(Fact::Clock { hour: a as u32, minute: minute as u32, exact });
        }
        if !"-/.".contains(sep) {
            return None;
        }
        if sep == '.' {
            self.spaces();
        }
        let (b, b_len) = self.digits(2)?;
        if b_len > 2 {
            return None;
        }
        if self.peek(0) == sep {
            let mark = self.at;
            self.at += 1;
            if sep == '.' {
                self.spaces();
            }
            if let Some((c, c_len)) = self.digits(4) {
                return self.full(sep, (a, a_len), b, (c, c_len));
            }
            self.at = mark;
        }
        let (month, day) = self.month_day(a, b);
        (sep == '/' && a_len <= 2).then_some(Fact::Date { year: None, month, day })
    }

    fn full(&mut self, sep: char, (a, a_len): (i64, usize), b: i64, (c, c_len): (i64, usize)) -> Option<Fact> {
        let short = |y: i64| if y < 70 { 2000 + y } else { 1900 + y };
        let (year, month, day) = match (a_len, c_len) {
            (4, 1 | 2) => (a, b as u32, c as u32),
            (1 | 2, 4) => {
                let (m, d) = self.month_day(a, b);
                (c, m, d)
            }
            (2, 1 | 2) if ["ko", "ja", "zh-Hans"].contains(&self.lang) => (short(a), b as u32, c as u32),
            (1 | 2, 2) => {
                let (m, d) = self.month_day(a, b);
                (short(c), m, d)
            }
            _ => return None,
        };
        if sep == '.' && self.peek(0) == '.' {
            self.at += 1;
        }
        (1900..=2200).contains(&year).then_some(Fact::Date { year: Some(year as i32), month, day })
    }

    /// The order of the person's language, unless only the other one can be.
    fn month_day(&self, a: i64, b: i64) -> (u32, u32) {
        let day_first = if a > 12 { true } else if b > 12 { false } else { self.day_first() };
        if day_first { (b as u32, a as u32) } else { (a as u32, b as u32) }
    }

    /// Runs `work`, and goes back when it finds nothing.
    fn or_back(&mut self, work: impl FnOnce(&mut Self) -> bool) -> bool {
        let from = self.at;
        let found = work(self);
        if !found {
            self.at = from;
        }
        found
    }

    /// A number and what it counts: 3시 반, 5 January, 2 weeks later.
    fn counted(&mut self) -> bool {
        self.or_back(Self::away_from_now) || self.or_back(Self::on_day) || self.or_back(Self::at_hour) || self.unit(None) || self.or_back(Self::ranged)
    }

    fn away_from_now(&mut self) -> bool {
        if let Some(days) = self.take(SPANS) {
            return self.after().is_some_and(|sign| self.away(Unit::Day, days * sign));
        }
        let Some(sign) = self.take(BEFORE) else { return false };
        self.spaces();
        let Some((n, _, _)) = self.number() else { return false };
        self.then(UNITS).is_some_and(|unit| self.away(unit, n * sign))
    }

    fn on_day(&mut self) -> bool {
        if self.take(ON).is_none() {
            return false;
        }
        self.spaces();
        self.numeric() || self.unit(None) || self.digits(2).filter(|_| self.bare()).is_some_and(|(n, _)| self.bare_number(n as u32, false))
    }

    fn at_hour(&mut self) -> bool {
        let (joined, known) = (self.joined(), self.facts.len());
        let sure = self.take(AT).or_else(|| if self.lang == "pt-BR" { self.take(AT_PT) } else { None });
        let Some(sure) = sure else { return false };
        self.spaces();
        let found = self.numeric() || self.unit(Some(sure)) || (sure && self.digits(2).filter(|_| self.bare()).is_some_and(|(n, _)| self.bare_number(n as u32, true)));
        // de 14h à 16h
        if joined && known > 0 && matches!(self.facts[known - 1..], [Fact::Clock { .. } | Fact::Said(_), Fact::Clock { .. }]) {
            self.facts.insert(known, Fact::To);
        }
        found
    }

    /// The end of 3pm to 5, and the start of 3-5pm.
    fn ranged(&mut self) -> bool {
        let joined = self.joined();
        let Some((n, _)) = self.digits(2) else { return false };
        let after = self.at;
        let ends = joined && matches!(self.facts[..], [.., Fact::Clock { .. }, Fact::To] | [.., Fact::Clock { .. }, Fact::Said(_), Fact::To]) && self.bare();
        let starts = self.then(&[("~", ()), ("-", ()), ("to", ()), ("a", ()), ("as", ())]).is_some() && self.clock_follows();
        self.at = after;
        (ends || starts) && self.bare_number(n as u32, true)
    }

    fn bare_number(&mut self, n: u32, hour: bool) -> bool {
        match hour {
            true => n <= 24 && self.found(Fact::Clock { hour: n, minute: 0, exact: n > 12 || n == 0 }),
            false => (1..=31).contains(&n) && self.found(Fact::Day(n)),
        }
    }

    fn bare(&self) -> bool {
        let next = self.text[self.at..].iter().find(|c| **c != ' ').copied().unwrap_or('\0');
        let joined = ".,/-:".contains(next) && self.peek(1).is_ascii_digit();
        !joined && !next.is_ascii_digit() && !"%원만억천개명시분円元€$".contains(next)
    }

    fn clock_follows(&self) -> bool {
        let mut ahead = Scan { text: self.text, at: self.at, lang: self.lang, facts: vec![], end: 0 };
        ahead.spaces();
        let found = ahead.numeric() || ahead.unit(None);
        found && matches!(ahead.facts.first(), Some(Fact::Clock { .. }))
    }

    /// The number, whether half a one follows (1.5), and whether it was written in digits.
    fn number(&mut self) -> Option<(i64, bool, bool)> {
        if let Some((n, _)) = self.digits(4) {
            let half = self.peek(0) == '.' && self.peek(1) == '5' && !self.peek(2).is_ascii_digit();
            self.at += if half { 2 } else { 0 };
            return Some((n, half, true));
        }
        self.take(NUMBERS).map(|n| (n, false, false))
    }

    /// `at`: a word before the number says that hours are of the clock, for sure or maybe.
    fn unit(&mut self, at: Option<bool>) -> bool {
        let from = self.at;
        let Some((n, half, written)) = self.number() else { return false };
        let ok = self.date_unit(n, written) || (!half && self.clock(n, at, written)) || self.span(n, half, written);
        if !ok {
            self.at = from;
        }
        ok
    }

    fn date_unit(&mut self, n: i64, written: bool) -> bool {
        let from = self.at;
        if (1900..=2200).contains(&n) && self.then(&[("년", ()), ("年", ())]).is_some() {
            return self.found(Fact::Year(n as i32));
        }
        if (1..=12).contains(&n) && self.then(&[("월", ()), ("月", ())]).is_some() {
            return self.day_of(n as u32);
        }
        if !(1..=31).contains(&n) || !written {
            return false;
        }
        if self.then(&[("일", ()), ("日", ()), ("号", ())]).is_some() {
            if self.after().is_none() && self.then(LONG).is_none() {
                return self.found(Fact::Day(n as u32));
            }
            self.at = from;
            return false;
        }
        let ordinal = self.take(&[("st", ()), ("nd", ()), ("rd", ()), ("th", ()), ("er", ()), ("º", ()), ("°", ())]).is_some();
        let after = self.at;
        let _ = self.then(&[("of", ()), ("de", ())]);
        if let Some(month) = self.then(MONTHS) {
            let year = self.year();
            return self.found(Fact::Date { year, month, day: n as u32 });
        }
        self.at = after;
        ordinal && self.found(Fact::Day(n as u32))
    }

    /// The day after 1월, or its end.
    fn day_of(&mut self, month: u32) -> bool {
        let from = self.at;
        self.spaces();
        if self.take(&[("말", ()), ("末", ()), ("底", ())]).is_some() {
            return self.found(Fact::Date { year: None, month, day: 0 });
        }
        if let Some((day, _)) = self.digits(2)
            && self.then(&[("일", ()), ("日", ()), ("号", ())]).is_some()
        {
            return self.found(Fact::Date { year: None, month, day: day as u32 });
        }
        self.at = from;
        self.found(Fact::Month(month))
    }

    fn year(&mut self) -> Option<i32> {
        let from = self.at;
        while " ,.".contains(self.peek(0)) && self.peek(0) != '\0' {
            self.at += 1;
        }
        let _ = self.take(&[("de", ()), ("of", ())]);
        self.spaces();
        if let Some((y, 4)) = self.digits(4)
            && (1900..=2200).contains(&y)
        {
            return Some(y as i32);
        }
        self.at = from;
        None
    }

    /// 뒤, 前, ago. The first letter of a longer word, as in 전화, is none.
    fn after(&mut self) -> Option<i64> {
        let from = self.at;
        let sign = self.then(AFTER)?;
        let (last, next) = (self.text[self.at - 1], self.peek(0));
        if hangul(last) && hangul(next) && !"에까부로쯤의이엔는".contains(next) {
            self.at = from;
            return None;
        }
        Some(sign)
    }

    fn clock(&mut self, n: i64, at: Option<bool>, written: bool) -> bool {
        if n > 24 {
            return false;
        }
        let from = self.at;
        if self.then(&[("시", ()), ("時", ()), ("点", ()), ("點", ())]).is_some() {
            // 시간 is how long, and 一点 mostly means a little.
            let little = !written && n == 1 && self.text[self.at - 1] == '点' && !matches!(self.facts.last(), Some(Fact::Said(_))) && !"钟半整".contains(self.peek(0));
            if "간間".contains(self.peek(0)) || little {
                self.at = from;
                return false;
            }
            return self.o_clock(n, true);
        }
        if self.then(&[("h", ()), ("o'clock", ())]).is_some() {
            return self.o_clock(n, false);
        }
        // 14h30: no word ends after this h.
        if self.peek(0) == 'h' && self.peek(1).is_ascii_digit() {
            self.at += 1;
            return self.o_clock(n, false);
        }
        let hours = self.then(&[("hora", ()), ("horas", ()), ("heure", ()), ("heures", ())]).is_some();
        if hours && (at.is_some() || n > 6) && self.after().is_none() {
            return self.o_clock(n, false);
        }
        self.at = from;
        (self.part_follows() || (at == Some(true) && !written)) && self.o_clock(n, false)
    }

    fn o_clock(&mut self, n: i64, cjk: bool) -> bool {
        let from = self.at;
        let minute = self.minutes(cjk);
        if !cjk && minute == 0 {
            self.at = from;
        }
        self.found(Fact::Clock { hour: n as u32, minute, exact: n > 12 || n == 0 })
    }

    /// Looks ahead for pm, de la tarde and the like.
    fn part_follows(&mut self) -> bool {
        let from = self.at;
        let mut found = matches!(self.then(PHRASES), Some(Fact::Said(_)));
        for word in OF_DAY {
            self.at = from;
            found = found || (self.then(&[(word, ())]).is_some() && matches!(self.then(PHRASES), Some(Fact::Said(_))));
        }
        self.at = from;
        found
    }

    fn minutes(&mut self, cjk: bool) -> u32 {
        let from = self.at;
        self.spaces();
        if cjk && self.take(&[("반", ()), ("半", ())]).is_some() {
            return 30;
        }
        if cjk && self.take(&[("一刻", ())]).is_some() {
            return 15;
        }
        if let Some((m, len)) = self.digits(2)
            && m < 60
            && (self.then(&[("분", ()), ("分", ()), ("min", ())]).is_some() || (!cjk && len == 2))
        {
            return m as u32;
        }
        self.at = from;
        0
    }

    /// How long, or how far from now when a word such as 뒤 follows.
    fn span(&mut self, n: i64, half: bool, written: bool) -> bool {
        let Some(unit) = self.then(UNITS) else { return false };
        // 두 분 are two people.
        if unit == Unit::Minute && !written && !latin(self.text[self.at - 1]) {
            return false;
        }
        let minutes = match unit {
            Unit::Hour | Unit::HourHalf => {
                let more = if half || unit == Unit::HourHalf || self.then(&[("반", ()), ("半", ()), ("and a half", ()), ("y media", ()), ("et demie", ()), ("e meia", ())]).is_some() { 30 } else { self.odd_minutes() };
                Some(n * 60 + more)
            }
            Unit::Minute => Some(n),
            _ => None,
        };
        match (self.after(), minutes) {
            (Some(sign), Some(m)) => self.found(Fact::Away(Unit::Minute, m * sign)),
            (Some(sign), None) => self.away(unit, n * sign),
            (None, Some(m)) => (1..=24 * 60).contains(&m) && self.found(Fact::Length(m)),
            // So many days, with nothing to count them from.
            (None, None) => true,
        }
    }

    fn odd_minutes(&mut self) -> i64 {
        let from = self.at;
        self.spaces();
        if let Some((m, _)) = self.digits(2)
            && self.then(UNITS) == Some(Unit::Minute)
        {
            return m;
        }
        self.at = from;
        0
    }

    fn away(&mut self, unit: Unit, n: i64) -> bool {
        self.found(match unit {
            Unit::Hour => Fact::Away(Unit::Minute, n * 60),
            unit => Fact::Away(unit, n),
        })
    }

    fn weekday(&mut self) -> Option<u32> {
        let found = self.take(WEEKDAYS);
        let found = found.or_else(|| if self.lang == "en" { self.take(WEEKDAYS_EN) } else { None });
        let found = found.or_else(|| if self.lang == "pt-BR" { self.take(WEEKDAYS_PT) } else { None });
        let from = self.at;
        found.or_else(|| {
            let day = self.take(WEEK_ZH).and_then(|()| self.weekday_zh());
            if day.is_none() {
                self.at = from;
            }
            day
        })
    }

    fn weekday_zh(&mut self) -> Option<u32> {
        let n = WEEKDAYS_ZH.chars().position(|c| c == self.peek(0))?;
        self.at += 1;
        Some(n.min(6) as u32)
    }

    fn phrase(&mut self) -> bool {
        let from = self.at;
        if let Some(near) = self.take(NEAR) {
            self.spaces();
            if let Some(day) = self.weekday() {
                return self.found(Fact::Weekday(day, near));
            }
            self.at = from;
        }
        if let Some(day) = self.weekday() {
            let near = self.then(NEAR).unwrap_or(Near::Plain);
            return self.found(Fact::Weekday(day, near));
        }
        if let Some(month) = self.take(MONTHS) {
            return self.month_word(month);
        }
        let Some(fact) = self.take(PHRASES) else { return false };
        let last = self.text[self.at - 1];
        // 낮은 is not a time of day.
        if "낮밤".contains(last) && hangul(self.peek(0)) && self.peek(0) != '에' {
            self.at = from;
            return false;
        }
        self.found(fact);
        if matches!(fact, Fact::Shift(Unit::Week, _))
            && "周期".contains(last)
            && let Some(day) = self.weekday_zh()
        {
            self.facts.push(Fact::Weekday(day, Near::Plain));
        }
        if matches!(fact, Fact::Shift(Unit::Month, _)) && self.then(&[("말", ()), ("末", ()), ("底", ())]).is_some() {
            self.facts.push(Fact::MonthEnd);
        }
        true
    }

    /// January 5th, 2027. Without a number most of these words are no month: may, mars, set.
    fn month_word(&mut self, month: u32) -> bool {
        let from = self.at;
        while self.peek(0) == '.' || self.peek(0) == ' ' {
            self.at += 1;
        }
        if let Some((day, _)) = self.digits(2).filter(|(d, _)| (1..=31).contains(d))
            && !(self.peek(0) == ':' && self.peek(1).is_ascii_digit())
        {
            let _ = self.take(&[("st", ()), ("nd", ()), ("rd", ()), ("th", ())]);
            let year = self.year();
            return self.found(Fact::Date { year, month, day: day as u32 });
        }
        self.at = from;
        if matches!(self.facts.last(), Some(Fact::EndOf)) {
            return self.found(Fact::Month(month));
        }
        true
    }
}
