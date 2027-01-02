//! Numbers and the texts of a calculation in the language of the app. A calculation is kept as the numbers it used, and is
//! put into words only when someone looks at it, so the words cannot differ from the sum.
use crate::text::Texts;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Var {
    Won(i64),
    /// Hundredths.
    Num(i64),
    /// Parts of a million, shown in percent.
    Pct(i64),
    Text(String),
}

/// `key` is under `step.` in the locale files.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Step {
    pub key: String,
    pub vars: Vec<(String, Var)>,
}

pub fn step(key: &str, vars: &[(&str, Var)]) -> Step {
    Step { key: key.into(), vars: vars.iter().map(|(k, v)| (k.to_string(), v.clone())).collect() }
}

#[derive(Clone, Default)]
pub struct Say {
    pub texts: Texts,
    pub lang: String,
}

impl Say {
    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.t(&self.lang, key, vars)
    }

    pub fn comma(&self, n: i64) -> String {
        let (mark, least) = match self.lang.as_str() {
            "es" => (".", 5),
            "pt-BR" => (".", 4),
            "fr" => ("\u{202f}", 4),
            _ => (",", 4),
        };
        let digits = n.unsigned_abs().to_string();
        let grouped = if digits.len() < least {
            digits
        } else {
            let parts: Vec<&str> = digits.as_bytes().rchunks(3).rev().filter_map(|c| std::str::from_utf8(c).ok()).collect();
            parts.join(mark)
        };
        format!("{}{grouped}", if n < 0 { "−" } else { "" })
    }

    /// `n` is in units of 1 / 10^places. Zeros at the end are left out.
    fn decimal(&self, n: i64, places: u32) -> String {
        let one = 10_i64.pow(places);
        let rest = format!("{:0width$}", n.abs() % one, width = places as usize);
        let rest = rest.trim_end_matches('0');
        let point = if ["es", "fr", "pt-BR"].contains(&self.lang.as_str()) { "," } else { "." };
        let whole = self.comma(n / one);
        if rest.is_empty() { whole } else { format!("{whole}{point}{rest}") }
    }

    pub fn won(&self, n: i64) -> String {
        self.t("common.won", &[("n", self.comma(n))])
    }

    /// Hundredths as `7.5`.
    pub fn num(&self, n: i64) -> String {
        self.decimal(n, 2)
    }

    pub fn pct(&self, ppm: i64) -> String {
        format!("{}%", self.decimal(ppm, 4))
    }

    /// `2026-12` as people write a month.
    pub fn month(&self, month: &str) -> String {
        let (y, m) = month.split_once('-').unwrap_or((month, ""));
        let name = self.t("common.months", &[]).split('|').nth(m.parse::<usize>().unwrap_or(1).saturating_sub(1)).unwrap_or(m).to_string();
        self.t("common.month", &[("y", y.into()), ("m", m.trim_start_matches('0').into()), ("name", name)])
    }

    /// `2026-12-24` as people write a day.
    pub fn day(&self, day: &str) -> String {
        let mut p = day.splitn(3, '-');
        let (y, m, d) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
        let name = self.t("common.months", &[]).split('|').nth(m.parse::<usize>().unwrap_or(1).saturating_sub(1)).unwrap_or(m).to_string();
        self.t("common.day", &[("y", y.into()), ("m", m.trim_start_matches('0').into()), ("d", d.trim_start_matches('0').into()), ("name", name)])
    }

    pub fn var(&self, v: &Var) -> String {
        match v {
            Var::Won(n) => self.won(*n),
            Var::Num(n) => self.num(*n),
            Var::Pct(n) => self.pct(*n),
            Var::Text(s) => s.clone(),
        }
    }

    pub fn step(&self, s: &Step) -> String {
        let vars: Vec<(&str, String)> = s.vars.iter().map(|(k, v)| (k.as_str(), self.var(v))).collect();
        self.t(&format!("step.{}", s.key), &vars)
    }
}

/// Hundredths as a JSON number: 750 is `7.5`.
pub fn wire(n: i64) -> Value {
    if n % 100 == 0 { json!(n / 100) } else { json!(n as f64 / 100.0) }
}

/// A JSON number, or digits in a text, as hundredths. None: not a number with two decimals at most.
pub fn hundredths(v: &Value) -> Option<i64> {
    let s = match v {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.trim().replace(',', ""),
        _ => return None,
    };
    let (minus, s) = s.strip_prefix(['-', '−']).map_or((false, s.as_str()), |r| (true, r));
    let (whole, rest) = s.split_once('.').unwrap_or((s, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || whole.len() > 12 || !digits(whole) || !digits(rest) || rest.trim_end_matches('0').len() > 2 {
        return None;
    }
    let cents: i64 = format!("{:0<2}", &rest[..rest.len().min(2)]).parse().ok()?;
    let n = whole.parse::<i64>().ok()? * 100 + cents;
    Some(if minus { -n } else { n })
}
