//! Words, numbers and signs of a line, and the times people write in logs and mails.
use crate::value::{self, DAY};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Is {
    Num,
    Word,
    Sign,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub is: Is,
    /// In capitals.
    pub text: String,
    /// Bytes of the line.
    pub start: usize,
    pub end: usize,
}

impl Token {
    pub fn is(&self, word: &str) -> bool {
        self.text == word
    }

    /// Only digits, and how many.
    pub fn digits(&self) -> usize {
        if self.is == Is::Num && self.text.bytes().all(|b| b.is_ascii_digit()) {
            self.text.len()
        } else {
            0
        }
    }

    pub fn whole(&self) -> Option<i64> {
        (self.digits() > 0)
            .then(|| self.text.parse().ok())
            .flatten()
    }
}

/// `1,234.5` and `1234,5` with a point only.
fn plain_number(text: &str) -> String {
    match text.rsplit_once(',') {
        Some((a, b)) if !text.contains('.') && b.len() != 3 => {
            format!("{}.{b}", a.replace(',', ""))
        }
        _ => text.replace(',', ""),
    }
}

pub fn tokens(line: &str) -> Vec<Token> {
    let b = line.as_bytes();
    let digits = |mut i: usize| {
        let from = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        i - from
    };
    let mut out: Vec<Token> = vec![];
    let mut i = 0;
    while i < line.len() {
        let c = line[i..].chars().next().unwrap_or(' ');
        let start = i;
        if c.is_ascii_digit() {
            i += digits(i);
            // 31.12.2026 is a date.
            let dotted = b.get(i) == Some(&b'.')
                && (1..=2).contains(&digits(i + 1))
                && b.get(i + 1 + digits(i + 1)) == Some(&b'.')
                && digits(i + 2 + digits(i + 1)) >= 2;
            let in_date = out.last().is_some_and(|t| t.is(".") && t.end == start);
            if !dotted && !in_date {
                while matches!(b.get(i), Some(b'.' | b',')) && digits(i + 1) > 0 {
                    i += 1 + digits(i + 1);
                }
            }
            out.push(Token {
                is: Is::Num,
                text: plain_number(&line[start..i]),
                start,
                end: i,
            });
        } else if c.is_alphabetic() {
            let word = |mut i: usize| {
                while let Some(c) = line[i..].chars().next().filter(|c| c.is_alphabetic()) {
                    i += c.len_utf8();
                }
                i
            };
            i = word(i);
            // M/E, S/B and C/E are one word.
            if i - start == 1 && b.get(i) == Some(&b'/') && word(i + 1) > i + 1 {
                i = word(i + 1);
            }
            // 2026-12-31T0930
            if !(c == 'T'
                && i - start == 1
                && out
                    .last()
                    .is_some_and(|t| t.is == Is::Num && t.end == start))
            {
                i += digits(i);
            }
            out.push(Token {
                is: Is::Word,
                text: line[start..i].to_uppercase(),
                start,
                end: i,
            });
        } else {
            i += c.len_utf8();
            if !c.is_whitespace() {
                let c = match c {
                    '：' => ':',
                    '−' | '–' | '—' | '－' => '-',
                    '（' => '(',
                    '）' => ')',
                    '＋' => '+',
                    c => c,
                };
                out.push(Token {
                    is: Is::Sign,
                    text: c.to_string(),
                    start,
                    end: i,
                });
            }
        }
    }
    out
}

pub struct Clue {
    pub offset: i64,
    /// Local minutes of the time written just before this one.
    pub after: Option<i64>,
    /// Local day of a time without a date.
    pub day: i64,
    /// The day a date without a year, or with day and month in doubt, is near to.
    pub near: i64,
    /// The language puts the day first.
    pub day_first: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    pub utc: i64,
    /// Day and month could be the other way round.
    pub doubt: bool,
    /// The zone written with it.
    pub zone: Option<i64>,
    /// The tokens it takes, from the first to behind the last.
    pub from: usize,
    pub to: usize,
}

fn month(word: &str) -> Option<i64> {
    const NAMES: [&str; 12] = [
        "JANUARY",
        "FEBRUARY",
        "MARCH",
        "APRIL",
        "MAY",
        "JUNE",
        "JULY",
        "AUGUST",
        "SEPTEMBER",
        "OCTOBER",
        "NOVEMBER",
        "DECEMBER",
    ];
    if word == "SEPT" {
        return Some(9);
    }
    NAMES
        .iter()
        .position(|n| *n == word || (word.len() == 3 && n.starts_with(word)))
        .map(|m| m as i64 + 1)
}

fn weekday(word: &str) -> bool {
    [
        "SUNDAY",
        "MONDAY",
        "TUESDAY",
        "WEDNESDAY",
        "THURSDAY",
        "FRIDAY",
        "SATURDAY",
    ]
    .iter()
    .any(|d| *d == word || (word.len() == 3 && d.starts_with(word)))
}

#[derive(Default)]
struct Parts {
    clock: Option<i64>,
    day: Option<i64>,
    month: Option<i64>,
    year: Option<i64>,
    zone: Option<i64>,
    /// `03/04`
    pair: Option<(i64, i64)>,
}

/// The time that begins at `t[from]`. `noon`: a date alone is that day at 12:00.
pub fn at(t: &[Token], from: usize, clue: &Clue, noon: bool) -> Option<Moment> {
    begins(t, from, clue, noon)?.ok()
}

/// Err: a day that is in no calendar, and where it ends.
fn begins(t: &[Token], from: usize, clue: &Clue, noon: bool) -> Option<Result<Moment, usize>> {
    let mut p = Parts::default();
    let (mut i, mut to) = (from, from);
    let sign = |i: usize, s: &str| t.get(i).is_some_and(|x| x.is(s));
    let num = |i: usize| t.get(i).and_then(|x| Some((x.whole()?, x.digits())));
    let word = |i: usize| {
        t.get(i)
            .filter(|x| x.is == Is::Word)
            .map(|x| x.text.as_str())
    };
    let year2 = |y: i64, n: usize| if n == 2 { 2000 + y } else { y };
    while i < t.len() {
        let dated = p.day.is_some() || p.pair.is_some();
        let step = if let Some((v, n)) = num(i) {
            let sep = t
                .get(i + 1)
                .filter(|s| ["-", "/", "."].contains(&s.text.as_str()))
                .map(|s| s.text.clone());
            let second = sep.is_some().then(|| num(i + 2)).flatten();
            let third = second.and_then(|_| {
                if t.get(i + 3).map(|s| &s.text) == sep.as_ref() {
                    num(i + 4)
                } else {
                    None
                }
            });
            let next = word(i + 1);
            if let (4, Some((m, _)), Some((d, _)), false) = (n, second, third, dated) {
                (p.year, p.month, p.day) = (Some(v), Some(m), Some(d));
                5
            } else if let (true, Some((b, 1..=2)), Some((y, yn @ (2 | 4))), false) =
                (n <= 2, second, third, dated)
            {
                (p.pair, p.year) = (Some((v, b)), Some(year2(y, yn)));
                5
            } else if let (true, Some((b, 1..=2)), Some("/"), false) =
                (n <= 2, second, sep.as_deref(), dated)
            {
                p.pair = Some((v, b));
                3
            } else if n <= 2
                && sign(i + 1, ":")
                && num(i + 2).is_some_and(|(_, n)| n == 2)
                && p.clock.is_none()
            {
                p.clock = Some(value::clock(&format!("{v}:{}", t[i + 2].text))?);
                let seconds = if sign(i + 3, ":") && num(i + 4).is_some_and(|(_, n)| n == 2) {
                    2
                } else {
                    0
                };
                3 + seconds
            } else if n == 6 && p.clock.is_none() && !dated {
                // 201200Z: the day and the time in one.
                p.day = Some(v / 10_000);
                p.clock = Some(value::clock(&t[i].text[2..])?);
                1
            } else if n == 4
                && p.year.is_none()
                && dated
                && (1990..=2100).contains(&v)
                && !next.is_some_and(|w| ["LT", "Z", "H", "HRS", "UTC", "GMT", "LMT"].contains(&w))
                && (v - value::civil(clue.near).0).abs() <= 5
            {
                p.year = Some(v);
                1
            } else if (3..=4).contains(&n)
                && p.clock.is_none()
                && value::clock(&t[i].text).is_some()
            {
                p.clock = value::clock(&t[i].text);
                1
            } else if n <= 2
                && !dated
                && (p.month.is_some()
                    || next.and_then(month).is_some()
                    || (next.is_some_and(|w| ["ST", "ND", "RD", "TH"].contains(&w))
                        && word(i + 2).and_then(month).is_some()))
            {
                p.day = Some(v);
                1
            } else {
                break;
            }
        } else if let Some(w) = word(i) {
            if let Some(m) = month(w).filter(|_| p.month.is_none()) {
                // `MAY` alone in a sentence is no month.
                let near =
                    num(i + 1).is_some() || p.day.is_some() || sign(i + 1, ".") || sign(i + 1, "-");
                if !near {
                    break;
                }
                p.month = Some(m);
                1
            } else if ["Z", "UTC", "GMT"].contains(&w) && p.clock.is_some() && p.zone.is_none() {
                let ahead = match (t.get(i + 1).map(|s| s.text.as_str()), num(i + 2)) {
                    (Some(s @ ("+" | "-")), Some((h, n))) if w != "Z" => {
                        let minutes = if sign(i + 3, ":") {
                            num(i + 4).map(|(m, _)| m)
                        } else {
                            None
                        };
                        let text = if n == 4 {
                            format!("{s}{}", t[i + 2].text)
                        } else {
                            format!("{s}{h}:{:02}", minutes.unwrap_or(0))
                        };
                        value::offset_of(&text).map(|o| (o, if minutes.is_some() { 5 } else { 3 }))
                    }
                    _ => None,
                };
                let (zone, len) = ahead.unwrap_or((0, 1));
                p.zone = Some(zone);
                len
            } else if w == "PM" && p.clock.is_some_and(|c| c < 720) {
                p.clock = p.clock.map(|c| c + 720);
                1
            } else if [
                "LT", "LMT", "LOCAL", "TIME", "HRS", "HR", "H", "HOURS", "AM", "PM", "L", "ST",
                "ND", "RD", "TH", "시",
            ]
            .contains(&w)
                && to > from
            {
                if w == "AM" && p.clock.is_some_and(|c| (720..780).contains(&c)) {
                    p.clock = p.clock.map(|c| c - 720);
                }
                1
            } else if ["AT", "T", "ON"].contains(&w) || weekday(w) {
                i += 1;
                continue;
            } else {
                break;
            }
        } else if to > from && [",", "/", "(", ")", "-", ".", "'"].contains(&t[i].text.as_str()) {
            i += 1;
            continue;
        } else {
            break;
        };
        i += step;
        to = i;
    }
    // `(UTC+8)` closes behind the zone.
    if p.zone.is_some() && sign(to, ")") {
        to += 1;
    }
    if to == from {
        return None;
    }
    let Some((day, doubt)) = date(&p, clue) else {
        return (p.pair.is_some() || p.day.is_some()).then_some(Err(to));
    };
    let clock = p.clock.or((noon && day.is_some()).then_some(720))?;
    let local = match (day, clue.after) {
        (Some(d), _) => d * DAY + clock,
        (None, Some(after)) => {
            let same = after.div_euclid(DAY) * DAY + clock;
            if same < after { same + DAY } else { same }
        }
        (None, None) => clue.day * DAY + clock,
    };
    // A zone only this time has, with no date of its own: the day is the one of the ship.
    let utc = local - p.zone.unwrap_or(clue.offset);
    Some(Ok(Moment {
        utc,
        doubt,
        zone: p.zone,
        from,
        to,
    }))
}

/// The day, None when none is written, and whether day and month are in doubt.
fn date(p: &Parts, clue: &Clue) -> Option<(Option<i64>, bool)> {
    let (year, now, _) = value::civil(clue.near);
    let nearest = |days: Vec<i64>| days.into_iter().min_by_key(|d| (d - clue.near).abs());
    let of = |d: i64, m: i64| -> Option<i64> {
        match p.year {
            Some(y) => value::days(y, m, d),
            None => nearest(
                (year - 1..=year + 1)
                    .filter_map(|y| value::days(y, m, d))
                    .collect(),
            ),
        }
    };
    if let Some((a, b)) = p.pair {
        let (dm, md) = (of(a, b), of(b, a));
        return Some(match (dm, md) {
            (Some(x), Some(y)) if x != y => (
                if clue.day_first {
                    Some(x)
                } else {
                    nearest(vec![x, y])
                },
                !clue.day_first,
            ),
            (x, y) => (Some(x.or(y)?), false),
        });
    }
    match (p.day, p.month) {
        (None, None) => Some((None, false)),
        (Some(d), Some(m)) => Some((Some(of(d, m)?), false)),
        // 201200Z without a month: the nearest such day.
        (Some(d), None) => {
            let months = (now - 1..=now + 1)
                .filter_map(|m| {
                    value::days(year + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) + 1, d)
                })
                .collect();
            Some((Some(nearest(months)?), false))
        }
        (None, Some(_)) => None,
    }
}

/// The first time from `from` on.
pub fn find(t: &[Token], from: usize, clue: &Clue, noon: bool) -> Option<Moment> {
    let mut i = from;
    while i < t.len() {
        match (t[i].is != Is::Sign)
            .then(|| begins(t, i, clue, noon))
            .flatten()
        {
            Some(Ok(m)) => return Some(m),
            // The clock of a wrong day is no time either.
            Some(Err(to)) => i = to.max(i + 1),
            None => i += 1,
        }
    }
    None
}

/// A position with letters, the latitude first: its two values as the contract writes them, and the bytes of the line it takes.
pub fn position(line: &str) -> Option<(String, String, usize, usize)> {
    let sides = |lat: bool| if lat { ['N', 'S'] } else { ['E', 'W'] };
    // One side of it that ends with its letter, or begins with it.
    let one = |from: usize, lat: bool| -> Option<(i64, usize, usize)> {
        let rest = &line[from..];
        let start = from + rest.find(|c: char| c.is_ascii_digit())?;
        let before = line[..start]
            .trim_end_matches([' ', ':', '.'])
            .chars()
            .next_back()
            .map(|c| c.to_ascii_uppercase());
        let lead = before.filter(|c| sides(lat).contains(c));
        let body =
            |c: char| c.is_ascii_digit() || c.is_whitespace() || "-.,°º˚'’′\"”″:".contains(c);
        let len = line[start..]
            .find(|c: char| !body(c))
            .unwrap_or(line.len() - start);
        let end = start + len;
        let next = line[end..].chars().next().map(|c| c.to_ascii_uppercase());
        let after = line[end..].chars().nth(1);
        let tail =
            next.filter(|c| sides(lat).contains(c) && !after.is_some_and(char::is_alphanumeric));
        let text = line[start..end].replace(',', ".");
        let (letter, stop) = match (tail, lead) {
            (Some(c), _) => (c, end + 1),
            (None, Some(c)) => (
                c,
                start + text.trim_end_matches(|c: char| !c.is_ascii_digit()).len(),
            ),
            _ => return None,
        };
        // `WIND 5 N` is none: degrees come with minutes or decimals.
        let numbers = text
            .split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .count();
        // `31 03-45N`: the first number is of something else.
        let spaced = text
            .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.')
            .starts_with(' ')
            && text.contains(['-', '°']);
        (numbers > 1 && !spaced).then_some(())?;
        Some((
            value::position(&format!("{text}{letter}"), lat, false)?,
            start - usize::from(lead.is_some() && tail.is_none()),
            stop,
        ))
    };
    let starts = line
        .char_indices()
        .filter(|(i, c)| {
            c.is_ascii_digit()
                && !line[..*i].ends_with(|c: char| c.is_ascii_digit() || c == '.' || c == '-')
        })
        .map(|(i, _)| i);
    for from in starts {
        if let Some((lat, start, mid)) = one(from, true)
            && let Some((lon, _, end)) = one(mid, false).filter(|(_, s, _)| {
                line[mid..*s].chars().all(|c| !c.is_alphanumeric())
                    || line[mid..*s].to_uppercase().contains("LON")
            })
        {
            return Some((
                value::position_text(lat, true),
                value::position_text(lon, false),
                start,
                end,
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clue() -> Clue {
        Clue {
            offset: 480,
            after: None,
            day: value::days(2026, 12, 31).unwrap(),
            near: value::days(2026, 12, 30).unwrap(),
            day_first: false,
        }
    }

    fn read(text: &str) -> Option<String> {
        find(&tokens(text), 0, &clue(), true).map(|m| {
            format!(
                "{}{}",
                value::time_text(m.utc, 480),
                if m.doubt { " ?" } else { "" }
            )
        })
    }

    #[test]
    fn reads_the_times_of_logs() {
        for (text, want) in [
            ("31 DEC 1200LT", "2026-12-31 12:00"),
            ("NOON 31 DEC", "2026-12-31 12:00"),
            ("Dec 31, 2026 12:00", "2026-12-31 12:00"),
            ("31 DEC 2026 1200 (UTC+8)", "2026-12-31 12:00"),
            ("31 DEC 2026 1200 (UTC+9)", "2026-12-31 11:00"),
            ("2026-12-31 09:30", "2026-12-31 09:30"),
            ("2026-12-31T0930Z", "2026-12-31 17:30"),
            ("201200Z DEC", "2026-12-20 20:00"),
            ("311200LT", "2026-12-31 12:00"),
            ("1 JAN 0058", "2027-01-01 00:58"),
            ("0930", "2026-12-31 09:30"),
            ("9:30", "2026-12-31 09:30"),
            ("30 DEC 2400", "2026-12-31 00:00"),
            ("1200LT/31 DEC", "2026-12-31 12:00"),
            ("03/04 0800", "2027-03-04 08:00 ?"),
            ("31/12/2026 0800", "2026-12-31 08:00"),
            ("31.12.2026 08:00", "2026-12-31 08:00"),
            ("9:30 PM", "2026-12-31 21:30"),
            ("12/12/2026 08:00", "2026-12-12 08:00"),
        ] {
            assert_eq!(read(text).as_deref(), Some(want), "{text}");
        }
        for text in ["24 HRS", "HFO 26.4", "31 FEB 1200", "2561", "nothing"] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn a_time_alone_follows_the_one_before() {
        let after = value::days(2026, 12, 24).unwrap() * DAY + 23 * 60 + 50;
        let c = Clue {
            after: Some(after),
            ..clue()
        };
        let m = find(&tokens("LAST LINE 0020"), 0, &c, false).unwrap();
        assert_eq!(value::time_text(m.utc, 480), "2026-12-25 00:20");
    }

    #[test]
    fn finds_positions_and_nothing_like_them() {
        let two = |t: &str| position(t).map(|(a, b, ..)| format!("{a} {b}"));
        for text in [
            "POS 03-45N 105-20E",
            "Position: 03-45.0N 105-20.0E",
            "LAT 03 45.0 N LONG 105 20.0 E",
            "03°45'N / 105°20'E",
            "N03-45 E105-20",
            "3.75N 105.3333E",
            "12/31 03-45N,105-20E",
        ] {
            assert_eq!(two(text).as_deref(), Some("03-45.0N 105-20.0E"), "{text}");
        }
        assert_eq!(
            two("34-12.5S 129-04.0W").as_deref(),
            Some("34-12.5S 129-04.0W")
        );
        for text in ["WIND 5 N 3 E", "2026-12-31 NE", "WIND NE 5", "DIST 328 NM"] {
            assert_eq!(two(text), None, "{text}");
        }
    }
}
