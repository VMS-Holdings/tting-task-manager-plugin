//! Days as people write them in mails and sheets.
use crate::rules::Day;
use chrono::Datelike;
use regex_lite::{Captures, Regex};
use std::ops::Range;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Of {
    Issued,
    Expires,
    Born,
    On,
    Due,
}

/// `sure` false: the person should look at it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found {
    pub day: Option<Day>,
    pub sure: bool,
}

const MONTHS: [&str; 12] = [
    "jan january ene enero janv janvier janeiro",
    "feb february febrero fév févr février fev fevr fevrier fevereiro",
    "mar march marzo mars março marco",
    "apr april abr abril avr avril",
    "may mayo mai maio",
    "jun june junio juin junho",
    "jul july julio juil juillet julho",
    "aug august ago agosto août aout",
    "sep sept september septiembre septembre set setembro",
    "oct october octubre octobre out outubro",
    "nov november noviembre novembre novembro",
    "dec december dic diciembre déc décembre decembre dez dezembro",
];
const NEVER: [&str; 14] = [
    "무기한",
    "영구",
    "만료 없음",
    "만료없음",
    "permanent",
    "unlimited",
    "no expiry",
    "never",
    "無期限",
    "长期",
    "永久",
    "indefinido",
    "illimité",
    "indeterminado",
];

fn month(word: &str) -> Option<u32> {
    let w = word.to_lowercase();
    MONTHS.iter().position(|m| m.split(' ').any(|x| x == w)).map(|i| i as u32 + 1)
}

type Shape = (Regex, fn(&Captures, &Ask) -> Option<Found>);

struct Ask<'a> {
    of: Of,
    lang: &'a str,
    today: Day,
}

fn n(c: &Captures, i: usize) -> u32 {
    c.get(i).and_then(|m| m.as_str().parse().ok()).unwrap_or(0)
}

/// Two digits are this century, and for a birthday the last one when it would be ahead.
fn made(ask: &Ask, y: u32, m: u32, d: u32, sure: bool) -> Option<Found> {
    let at = |y: u32| Day::from_ymd_opt(y as i32, m, d);
    let day = if y >= 100 {
        at(y)
    } else {
        at(2000 + y).filter(|x| ask.of != Of::Born || *x <= ask.today).or_else(|| if ask.of == Of::Born { at(1900 + y) } else { None })
    };
    Some(Found { day, sure: sure && day.is_some() })
}

/// A day without its year: the nearest one that fits what it is for.
fn yearless(ask: &Ask, m: u32, d: u32) -> Option<Found> {
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return Some(Found { day: None, sure: false });
    }
    // Eight years reach over any gap between leap days.
    let near = |step: i32| {
        (0..=8)
            .filter_map(|k| Day::from_ymd_opt(ask.today.year() + k * step, m, d))
            .find(|x| if step > 0 { *x >= ask.today } else { *x <= ask.today })
    };
    let day = match ask.of {
        Of::Expires | Of::Due => near(1),
        Of::Issued | Of::Born => near(-1),
        Of::On => [near(1), near(-1)].into_iter().flatten().min_by_key(|x| (*x - ask.today).num_days().abs()),
    };
    Some(Found { day, sure: false })
}

/// `03/04/2026`: the order of the language, unless a number above 12 tells.
fn slashed(c: &Captures, ask: &Ask) -> Option<Found> {
    let (a, b, y) = (n(c, 1), n(c, 2), n(c, 3));
    let far_east = matches!(ask.lang, "ko" | "ja" | "zh-Hans");
    if y < 100 && far_east && b <= 12 && (a > 12 || !c[0].contains('/')) {
        return made(ask, a, b, y, false);
    }
    match (a > 12, b > 12) {
        (true, false) => made(ask, y, b, a, true),
        (false, true) => made(ask, y, a, b, true),
        _ if ask.lang == "en" => made(ask, y, a, b, false),
        _ => made(ask, y, b, a, false),
    }
}

static SHAPES: LazyLock<Vec<Shape>> = LazyLock::new(|| {
    let re = |s: &str| Regex::new(s).expect("a date shape");
    const W: &str = "([A-Za-zÀ-ÿ]{3,10})";
    vec![
        (re(r"\b(\d{4})\s*[-./]\s*(\d{1,2})\s*[-./]\s*(\d{1,2})\b"), |c, a| made(a, n(c, 1), n(c, 2), n(c, 3), true)),
        (re(r"\b(\d{4}|\d{2})\s*[년年]\s*(\d{1,2})\s*[월月]\s*(\d{1,2})\s*[일日]?"), |c, a| made(a, n(c, 1), n(c, 2), n(c, 3), true)),
        (re(&format!(r"\b(\d{{1,2}})(?:st|nd|rd|th|er|º)?[\s\-./]*(?:de |of )?{W}\.?[\s\-./,]*(?:de |del )?(\d{{4}}|\d{{2}})\b")), |c, a| {
            made(a, n(c, 3), month(&c[2])?, n(c, 1), true)
        }),
        (re(&format!(r"{W}\.?\s*(\d{{1,2}})(?:st|nd|rd|th)?\s*,?\s+(\d{{4}})\b")), |c, a| made(a, n(c, 3), month(&c[1])?, n(c, 2), true)),
        (re(r"\b(\d{1,2})[-./](\d{1,2})[-./](\d{4}|\d{2})\b"), slashed),
        (re(r"\b(\d{1,2})\s*[월月]\s*(\d{1,2})\s*[일日]?"), |c, a| yearless(a, n(c, 1), n(c, 2))),
        (re(&format!(r"\b(\d{{1,2}})(?:st|nd|rd|th|er|º)?\s*(?:de |of )?{W}\b")), |c, a| yearless(a, month(&c[2])?, n(c, 1))),
        (re(&format!(r"\b{W}\.?\s+(\d{{1,2}})(?:st|nd|rd|th)?\b")), |c, a| yearless(a, month(&c[1])?, n(c, 2))),
        (re(r"\b(\d{4})(\d{2})(\d{2})\b"), |c, a| made(a, n(c, 1), n(c, 2), n(c, 3), true).filter(|f| f.day.is_some())),
        (re(r"\b(\d{2})(\d{2})(\d{2})\b"), |c, a| made(a, n(c, 1), n(c, 2), n(c, 3), true).filter(|f| f.day.is_some())),
    ]
});

/// Every day in a text, in its order, with where it is.
pub fn all(text: &str, of: Of, lang: &str, today: Day) -> Vec<(Range<usize>, Found)> {
    let ask = Ask { of, lang, today };
    let mut out: Vec<(Range<usize>, Found)> = vec![];
    for (re, make) in SHAPES.iter() {
        for c in re.captures_iter(text) {
            let at = c.get(0).map(|m| m.range()).unwrap_or_default();
            if out.iter().any(|(r, _)| r.start < at.end && at.start < r.end) {
                continue;
            }
            if let Some(found) = make(&c, &ask) {
                out.push((at, found));
            }
        }
    }
    out.sort_by_key(|(r, _)| r.start);
    out
}

/// One cell that should hold a day. `None`: it is empty.
pub fn one(text: &str, of: Of, lang: &str, today: Day) -> Option<Found> {
    let text = text.trim();
    if text.is_empty() || text.chars().all(|c| "-–—./~".contains(c)) {
        return None;
    }
    let low = text.to_lowercase();
    if of == Of::Expires && NEVER.iter().any(|w| low.contains(w)) {
        return Some(Found { day: None, sure: true });
    }
    Some(all(text, of, lang, today).first().map_or(Found { day: None, sure: false }, |f| f.1))
}

/// Months, years, and years with months right behind them.
static TERMS: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    let months = r"(\d{1,3})\s*-?\s*(?:개월|달|か月|ヶ月|ヵ月|カ月|ケ月|箇月|个月|個月|months?\b|mos?\b|meses\b|mes\b|mois\b|mês\b)";
    let years = r"(?:^|[^\d])(\d{1,2})\s*-?\s*(?:년|年|years?\b|yrs?\b|años?\b|ans?\b|anos?\b)";
    [format!(r"(?i)(?:^|[^\d]){months}"), format!("(?i){years}"), format!(r"(?i){years}\s*(?:,|&|and\b|y\b|et\b|e\b|과|と|零|又)?\s*{months}")]
        .map(|r| Regex::new(&r).expect("a term"))
});

/// A length such as `11개월` or `1 year`, in months. The days in the text are not part of it.
pub fn term(text: &str, today: Day) -> Option<u32> {
    let mut rest = text.to_string();
    for (at, _) in all(text, Of::Issued, "en", today).into_iter().rev() {
        rest.replace_range(at, " ");
    }
    let n = |i: usize, group: usize| TERMS[i].captures(&rest).and_then(|c| c[group].parse::<u32>().ok());
    // A year or more of months says the same length again.
    let both = n(2, 1).zip(n(2, 2)).filter(|(_, m)| *m < 12).map(|(y, m)| y * 12 + m);
    both.or_else(|| n(0, 1)).or_else(|| n(1, 1).map(|y| y * 12)).filter(|m| (1..=360).contains(m))
}
