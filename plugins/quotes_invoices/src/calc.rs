//! Money without binary fractions: every amount is a whole number of the currency's smallest unit, worked out in i128.
use crate::rpc::s;
use chrono::{Datelike, Days, Months, NaiveDate};
use serde_json::{Value, json};

pub const LINES: usize = 100;
/// The most a document may add up to, in whole units of its currency.
const TOTAL_TOP: i128 = 9_999_999_999_999;
pub const RATE_TOP: i128 = 999_999_999_999;
const QTY_TOP: i128 = 9_999_999_999;
/// The most a sum of lines may hold for the tax products below to fit in an i128. It is far over `TOTAL_TOP`.
const ROOM: i128 = 10i128.pow(16);
const QTY_DIGITS: u32 = 3;
const RATE_DIGITS: u32 = 3;
/// 100% as a tax rate.
const WHOLE: i128 = 100_000;
/// 100% as a discount.
const DISC_WHOLE: i128 = 10_000;
const FINE: i128 = 10i128.pow(12);

/// Decimal text as a whole number of 10^-`digits`. Empty text is 0. The error is the key of its reason.
pub fn units(text: &str, digits: u32) -> Result<i128, &'static str> {
    let text = text.trim();
    let (minus, rest) = text.strip_prefix('-').map_or((false, text), |r| (true, r));
    let (whole, part) = rest.split_once('.').unwrap_or((rest, ""));
    if text.is_empty() {
        return Ok(0);
    }
    if whole.len() + part.len() == 0 || !(whole.bytes().chain(part.bytes())).all(|b| b.is_ascii_digit()) {
        return Err("bad.number");
    }
    let (whole, part) = (whole.trim_start_matches('0'), part.trim_end_matches('0'));
    if part.len() > digits as usize {
        return Err("bad.decimals");
    }
    if whole.len() > 18 {
        return Err("bad.range");
    }
    let n: i128 = format!("{whole}{part:0<width$}", width = digits as usize).parse().unwrap_or(0);
    Ok(if minus { -n } else { n })
}

/// Reads what was saved, which was checked before.
pub fn saved(text: &str, digits: u32) -> i128 {
    units(text, digits).unwrap_or(0)
}

pub fn text(n: i128, digits: u32) -> String {
    let unit = 10i128.pow(digits);
    let sign = if n < 0 { "-" } else { "" };
    let (whole, part) = (n.abs() / unit, n.abs() % unit);
    if digits == 0 { format!("{sign}{whole}") } else { format!("{sign}{whole}.{part:0>width$}", width = digits as usize) }
}

/// As short as it can be written: a quantity, a rate, a percentage.
pub fn short(n: i128, digits: u32) -> String {
    let t = text(n, digits);
    if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t }
}

/// `n / d`, halves away from zero.
pub fn over(n: i128, d: i128) -> i128 {
    let half = (n.abs() * 2 + d) / (d * 2);
    if n < 0 { -half } else { half }
}

pub fn problem(field: impl Into<String>, key: &str, vars: Value) -> Value {
    json!({ "field": field.into(), "key": key, "vars": vars })
}

#[derive(Default)]
pub struct Totals {
    pub lines: Vec<i128>,
    pub subtotal: i128,
    pub discount: i128,
    /// Name, rate, amount.
    pub taxes: Vec<(String, i128, i128)>,
    pub shipping: i128,
    pub adjust: i128,
    pub rounding: i128,
    pub total: i128,
    pub qty: i128,
    pub problems: Vec<Value>,
}

impl Totals {
    pub fn json(&self, digits: u32) -> Value {
        let m = |n: i128| text(n, digits);
        let taxes: Vec<Value> = self.taxes.iter().map(|(name, rate, n)| json!({ "name": name, "rate": short(*rate, RATE_DIGITS), "amount": m(*n) })).collect();
        json!({ "lines": self.lines.iter().map(|n| m(*n)).collect::<Vec<_>>(), "subtotal": m(self.subtotal), "discount": m(self.discount), "taxes": taxes,
            "shipping": m(self.shipping), "adjust": m(self.adjust), "rounding": m(self.rounding), "total": m(self.total), "qty": short(self.qty, QTY_DIGITS) })
    }

    /// A number of the form within its limits; what is wrong with it is noted and it counts as 0.
    fn number(&mut self, from: &Value, field: String, digits: u32, low: i128, high: i128) -> i128 {
        let key = field.rsplit('.').next().unwrap_or_default().to_string();
        let found = units(&s(from, &key), digits).and_then(|n| if (low..=high).contains(&n) { Ok(n) } else { Err("bad.range") });
        found.unwrap_or_else(|why| {
            self.problems.push(problem(field, why, json!({ "digits": digits })));
            0
        })
    }

    /// A discount of `base`, which counts `scale` to a unit of money.
    fn disc(&mut self, from: &Value, field: String, digits: u32, base: i128, scale: i128) -> i128 {
        let found = if s(from, "disc_kind") == "amt" {
            units(&s(from, "disc"), digits).and_then(|n| if n < 0 { Err("bad.range") } else { Ok(n * scale) })
        } else {
            let pct = units(&s(from, "disc"), 2).and_then(|p| if (0..=DISC_WHOLE).contains(&p) { Ok(p) } else { Err("bad.disc_pct") });
            pct.map(|p| over(base * p, DISC_WHOLE))
        };
        match found.and_then(|n| if n > base { Err("bad.disc_big") } else { Ok(n) }) {
            Ok(n) => n,
            Err(why) => {
                self.problems.push(problem(field, why, json!({ "digits": digits })));
                0
            }
        }
    }
}

/// A tax with its rate, and the sums it is taken from: what each is divided by, and the sum. The divisor differs only between
/// lines whose groups differ.
type Taxed = (String, i128, Vec<(i128, i128)>);

/// The taxes in a line: the parts of a group, or the one tax.
fn parts(tax: &Value) -> Vec<(String, i128)> {
    let one = |t: &Value| (s(t, "name"), saved(&s(t, "rate"), RATE_DIGITS));
    match tax["parts"].as_array().filter(|p| !p.is_empty()) {
        Some(p) => p.iter().map(one).collect(),
        None if tax.is_object() => vec![one(tax)],
        None => vec![],
    }
}

/// Adds up a form. `digits` is how many decimals the money has. Lines need their `tax` filled in.
pub fn totals(form: &Value, digits: u32) -> Totals {
    let mut t = Totals::default();
    let unit = 10i128.pow(digits);
    let inclusive = form["inclusive"] == true;
    let after = form["disc_after_tax"] == true;
    let mut taxed: Vec<Taxed> = vec![];
    for (i, line) in form["lines"].as_array().into_iter().flatten().enumerate() {
        if line["kind"] == "header" {
            t.lines.push(0);
            continue;
        }
        let qty = t.number(line, format!("lines.{i}.qty"), QTY_DIGITS, 0, QTY_TOP);
        let rate = t.number(line, format!("lines.{i}.rate"), digits, 0, RATE_TOP * unit);
        // The percentage keeps every digit, so that the line is rounded only once.
        let fine = 10i128.pow(QTY_DIGITS) * DISC_WHOLE;
        let gross = qty * rate * DISC_WHOLE;
        let amount = over(gross - t.disc(line, format!("lines.{i}.disc"), digits, gross, fine), fine);
        t.qty += qty;
        t.subtotal += amount;
        t.lines.push(amount);
        let parts = parts(&line["tax"]);
        let div = WHOLE + if inclusive { parts.iter().map(|p| p.1).sum::<i128>() } else { 0 };
        for (name, rate) in parts {
            let at = taxed.iter().position(|x| x.0 == name && x.1 == rate).unwrap_or_else(|| {
                taxed.push((name, rate, vec![]));
                taxed.len() - 1
            });
            let sums = &mut taxed[at].2;
            match sums.iter_mut().find(|x| x.0 == div) {
                Some(x) => x.1 += amount,
                None => sums.push((div, amount)),
            }
        }
    }
    t.shipping = t.number(form, "shipping".into(), digits, 0, RATE_TOP * unit);
    t.adjust = t.number(form, "adjust".into(), digits, -RATE_TOP * unit, RATE_TOP * unit);
    if t.subtotal > ROOM {
        t.problems.push(problem("total", "bad.total_big", json!({})));
        return t;
    }
    if !after {
        t.discount = t.disc(form, "disc".into(), digits, t.subtotal, 1);
    }
    // What is left of each line after the discount: `kept / whole`.
    let (kept, whole) = if after || t.subtotal == 0 { (1, 1) } else { (t.subtotal - t.discount, t.subtotal) };
    t.taxes = taxed
        .into_iter()
        .map(|(name, rate, sums)| {
            let (mut n, mut rest) = (0, 0);
            for (div, sum) in sums {
                let (top, under) = (sum * kept * rate, whole * div);
                n += top / under;
                rest += over(top % under * FINE, under);
            }
            (name, rate, n + over(rest, FINE))
        })
        .collect();
    let added = if inclusive { 0 } else { t.taxes.iter().map(|x| x.2).sum() };
    if after {
        t.discount = t.disc(form, "disc".into(), digits, t.subtotal + added, 1);
    }
    let raw = t.subtotal - t.discount + added + t.shipping + t.adjust;
    let step = form["round_to"].as_i64().filter(|n| [1, 10, 100, 1000].contains(n)).map_or(1, |n| i128::from(n) * unit);
    t.total = over(raw, step) * step;
    t.rounding = t.total - raw;
    if raw < 0 {
        t.problems.push(problem("total", "bad.total_minus", json!({})));
    } else if t.total > TOTAL_TOP * unit {
        t.problems.push(problem("total", "bad.total_big", json!({})));
    }
    t
}

// ---------- dates ----------
pub fn date(text: &str) -> Option<NaiveDate> {
    let d = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    (text.len() == 10 && (1900..=9000).contains(&d.year())).then_some(d)
}

/// Days from `from` to `to`; 0 when either is missing.
pub fn days(from: &str, to: &str) -> i64 {
    date(from).zip(date(to)).map_or(0, |(a, b)| (b - a).num_days())
}

pub fn add(day: &str, n: i64) -> String {
    let moved = date(day).and_then(|d| if n < 0 { d.checked_sub_days(Days::new(n.unsigned_abs())) } else { d.checked_add_days(Days::new(n as u64)) });
    moved.map_or_else(String::new, |d| d.to_string())
}

fn month_end(d: NaiveDate, later: u32) -> Option<NaiveDate> {
    d.with_day(1)?.checked_add_months(Months::new(later + 1))?.pred_opt()
}

pub const TERMS: [&str; 8] = ["receipt", "net15", "net30", "net45", "net60", "month_end", "next_month_end", "custom"];

/// The day an invoice of `day` is to be paid; None when the terms do not say.
pub fn due(day: &str, terms: &str) -> Option<String> {
    let d = date(day)?;
    Some(match terms {
        "receipt" => day.to_string(),
        "net15" => add(day, 15),
        "net30" => add(day, 30),
        "net45" => add(day, 45),
        "net60" => add(day, 60),
        "month_end" => month_end(d, 0)?.to_string(),
        "next_month_end" => month_end(d, 1)?.to_string(),
        _ => return None,
    })
}
