//! Which surveys a certificate brings, when their windows are, and what state a day puts them in.
use crate::dates::{self, Day, add};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    /// Annual surveys and one intermediate.
    Survey,
    /// The same, with the intermediate called periodical.
    Equipment,
    /// A periodical survey every year.
    Radio,
    Annual,
    /// One audit between the second and the third anniversary.
    Mid,
    Renewal,
    Never,
}

pub struct Kind {
    pub code: &'static str,
    pub shape: Shape,
    pub months: Option<i32>,
    pub audit: bool,
}

const fn kind_of(code: &'static str, shape: Shape, months: i32) -> Kind {
    let audit = matches!(code.as_bytes(), b"doc" | b"smc" | b"issc" | b"mlc");
    Kind {
        code,
        shape,
        months: if months == 0 { None } else { Some(months) },
        audit,
    }
}

pub const KINDS: [Kind; 25] = [
    kind_of("class", Shape::Survey, 60),
    kind_of("safety_construction", Shape::Survey, 60),
    kind_of("safety_equipment", Shape::Equipment, 60),
    kind_of("safety_radio", Shape::Radio, 60),
    kind_of("load_line", Shape::Annual, 60),
    kind_of("iopp", Shape::Survey, 60),
    kind_of("nls", Shape::Survey, 60),
    kind_of("iapp", Shape::Survey, 60),
    kind_of("bwm", Shape::Survey, 60),
    kind_of("ibc", Shape::Survey, 60),
    kind_of("igc", Shape::Survey, 60),
    kind_of("doc", Shape::Annual, 60),
    kind_of("smc", Shape::Mid, 60),
    kind_of("issc", Shape::Mid, 60),
    kind_of("mlc", Shape::Mid, 60),
    kind_of("ispp", Shape::Renewal, 60),
    kind_of("ihm", Shape::Renewal, 60),
    kind_of("passenger", Shape::Renewal, 12),
    kind_of("bunker", Shape::Renewal, 12),
    kind_of("wreck", Shape::Renewal, 12),
    kind_of("sanitation", Shape::Renewal, 6),
    kind_of("tonnage", Shape::Never, 0),
    kind_of("iee", Shape::Never, 0),
    kind_of("afs", Shape::Never, 0),
    kind_of("other", Shape::Renewal, 0),
];

pub const VESSEL_KINDS: [&str; 10] = [
    "bulk",
    "container",
    "tanker",
    "chemical",
    "gas",
    "cargo",
    "roro",
    "passenger",
    "offshore",
    "other",
];
/// What a company holds itself. Every other certificate is a ship's.
pub const COMPANY_KINDS: [&str; 2] = ["doc", "other"];
pub const FORMS: [&str; 4] = ["full", "interim", "short", "none"];
pub const STATES: [&str; 5] = ["overdue", "soon", "due", "later", "none"];

pub fn kind(code: &str) -> &'static Kind {
    KINDS
        .iter()
        .find(|k| k.code == code)
        .unwrap_or(&KINDS[KINDS.len() - 1])
}

pub fn default_form(code: &str) -> &'static str {
    if kind(code).shape == Shape::Never {
        "none"
    } else {
        "full"
    }
}

/// What the dates of a certificate depend on.
#[derive(Clone, Debug, PartialEq)]
pub struct Terms {
    pub kind: String,
    pub form: String,
    pub issued: Option<Day>,
    pub expires: Option<Day>,
    pub cycle: Option<Day>,
    pub extended: Option<Day>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub kind: &'static str,
    pub nth: Option<i64>,
    pub opens: Day,
    pub base: Day,
    pub due: Day,
    /// The days between two windows, when nothing can be done. Both ends can still be used.
    pub gap: Option<(Day, Day)>,
}

/// Nobody has a certificate with more; a wrong year must not fill the list.
const MOST_YEARS: usize = 10;

impl Terms {
    pub fn cycle(&self) -> Option<Day> {
        self.cycle.or_else(|| self.auto_cycle())
    }

    pub fn auto_cycle(&self) -> Option<Day> {
        (self.form != "none").then(|| {
            Some(dates::cycle(
                self.issued,
                self.expires?,
                kind(&self.kind).months,
            ))
        })?
    }

    fn yearly(&self) -> bool {
        self.form == "full" && !matches!(kind(&self.kind).shape, Shape::Renewal | Shape::Never)
    }

    /// Only a certificate shorter than its five years needs to say where they began.
    pub fn cycle_shown(&self) -> bool {
        match (self.issued, self.expires) {
            (Some(i), Some(e)) => self.yearly() && i < e && e < add(i, 57),
            _ => false,
        }
    }

    fn days(&self) -> Vec<Day> {
        match (self.cycle(), self.expires) {
            (Some(c), Some(e)) if self.yearly() => dates::anniversaries(c, e),
            _ => vec![],
        }
    }

    /// Too short for the rule to place the audit in the middle.
    pub fn short_mid(&self) -> bool {
        self.yearly()
            && self.expires.is_some()
            && kind(&self.kind).shape == Shape::Mid
            && self.days().len() < 3
    }

    fn renewal_opens(&self, expires: Day) -> Day {
        let k = kind(&self.kind);
        let short =
            k.months.is_some_and(|m| m <= 6) || self.issued.is_some_and(|i| expires <= add(i, 6));
        add(expires, if short { -1 } else { -3 })
    }

    pub fn drafts(&self) -> Vec<Draft> {
        let Some(expires) = self.expires.filter(|_| self.form != "none") else {
            return vec![];
        };
        let days = self.days();
        // A certificate issued again in the middle of its five years has nothing to do with the years before it.
        let mine = |d: Day| self.issued.is_none_or(|i| d >= i);
        let year = |kind: &'static str| {
            let skip = days.len().saturating_sub(MOST_YEARS);
            days.iter()
                .enumerate()
                .skip(skip)
                .filter(|(_, d)| mine(**d))
                .map(|(i, d)| Draft {
                    kind,
                    nth: Some(i as i64 + 1),
                    opens: add(*d, -3),
                    base: *d,
                    due: add(*d, 3),
                    gap: None,
                })
                .collect::<Vec<_>>()
        };
        let mut out = match kind(&self.kind).shape {
            Shape::Survey | Shape::Equipment => year("annual"),
            Shape::Radio => year("periodical"),
            Shape::Annual if self.kind == "doc" => year("audit_annual"),
            Shape::Annual => year("annual"),
            Shape::Mid | Shape::Renewal | Shape::Never => vec![],
        };
        out.extend(self.mid(&days, mine));
        out.push(Draft {
            kind: "renewal",
            nth: None,
            opens: self.renewal_opens(expires),
            base: expires,
            due: self.extended.unwrap_or(expires),
            gap: None,
        });
        out
    }

    fn mid(&self, days: &[Day], mine: impl Fn(Day) -> bool) -> Option<Draft> {
        let shape = kind(&self.kind).shape;
        let (second, third) = (days.get(1).copied(), days.get(2).copied());
        if shape == Shape::Mid {
            let (opens, due) = (second?, third.filter(|d| mine(*d))?);
            return Some(Draft {
                kind: "audit_mid",
                nth: None,
                opens,
                base: due,
                due,
                gap: None,
            });
        }
        let kind = match shape {
            Shape::Survey => "intermediate",
            Shape::Equipment => "periodical",
            _ => return None,
        };
        let (second, third) = (second.filter(|d| mine(*d)), third.filter(|d| mine(*d)));
        let first = second.or(third)?;
        let last = third.or(second)?;
        let rests = first != last && !matches!(&*self.kind, "class" | "safety_construction");
        Some(Draft {
            kind,
            nth: None,
            opens: add(first, -3),
            base: last,
            due: add(last, 3),
            gap: rests.then(|| (add(first, 3), add(last, -3))),
        })
    }

    /// The end of the certificate that takes this one's place when it is renewed on `done`.
    pub fn next_expires(&self, done: Day) -> Option<Day> {
        let months = kind(&self.kind).months?;
        match (&*self.kind, &*self.form) {
            ("sanitation", _) | (_, "interim") => Some(add(done, months)),
            (_, "short" | "none") => None,
            ("bunker" | "wreck", _) => Some(add(self.expires?, months)).filter(|d| *d > done),
            _ => dates::renewed(self.expires?, done, months),
        }
    }
}

/// The window of something the person added: three months, or one when it comes back within half a year.
pub fn own_opens(due: Day, repeat: Option<i64>) -> Day {
    add(
        due,
        if repeat.is_some_and(|m| m <= 6) {
            -1
        } else {
            -3
        },
    )
}

pub fn state(
    today: Day,
    soon: i64,
    opens: Option<Day>,
    due: Option<Day>,
    gap: Option<(Day, Day)>,
) -> &'static str {
    let Some(due) = due else { return "none" };
    if due < today {
        "overdue"
    } else if dates::left(today, due) <= soon {
        "soon"
    } else if opens.is_some_and(|o| today < o) || gap.is_some_and(|(a, b)| a < today && today < b) {
        "later"
    } else {
        "due"
    }
}

pub fn rank(state: &str) -> usize {
    STATES
        .iter()
        .position(|s| *s == state)
        .unwrap_or(STATES.len())
}

/// The windows, two when there is a rest between them.
pub fn windows(
    opens: Option<Day>,
    due: Option<Day>,
    gap: Option<(Day, Day)>,
) -> Vec<(Option<Day>, Option<Day>)> {
    match gap {
        Some((a, b)) => vec![(opens, Some(a)), (Some(b), due)],
        None => vec![(opens, due)],
    }
}

/// The window that holds `day`, else the next one, else the last.
pub fn window_on(
    day: Day,
    opens: Option<Day>,
    due: Option<Day>,
    gap: Option<(Day, Day)>,
) -> (Option<Day>, Option<Day>) {
    match gap {
        Some((a, _)) if day <= a => (opens, Some(a)),
        Some((_, b)) => (Some(b), due),
        None => (opens, due),
    }
}

/// Whether something can be done on `day`.
pub fn inside(day: Day, opens: Option<Day>, due: Option<Day>, gap: Option<(Day, Day)>) -> bool {
    opens.is_none_or(|o| day >= o)
        && due.is_none_or(|d| day <= d)
        && !gap.is_some_and(|(a, b)| a < day && day < b)
}

/// The last of the seven digits is a check on the others.
pub fn imo_ok(imo: &str) -> bool {
    let digits: Vec<u32> = imo.chars().filter_map(|c| c.to_digit(10)).collect();
    digits.len() == 7
        && digits.iter().any(|d| *d > 0)
        && digits
            .iter()
            .zip((2..=7).rev())
            .map(|(d, w)| d * w)
            .sum::<u32>()
            % 10
            == digits[6]
}
