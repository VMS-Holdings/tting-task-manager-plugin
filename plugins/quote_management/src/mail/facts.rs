//! What a mail says about a document: the usual text with the document's values in it, and whether a text someone else wrote has
//! numbers, amounts or days that are not the document's.
use crate::paper::Words;
use crate::{dates, money};
use plugin_kit::App;
use plugin_kit::rpc::s;
use plugin_kit::serde_json::{Map, Value, json};
use regex_lite::{Captures, Regex};

pub struct About {
    /// `quote`, `delivery`, `invoice` or `statement`.
    pub kind: String,
    pub settings: Value,
    pub words: Words,
    /// The document or the statement.
    pub source: Value,
    pub customer: String,
    pub customer_id: Value,
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

impl About {
    pub fn doc(app: &App, settings: Value, doc: Value) -> Self {
        let customer = Some(s(&doc["who"], "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| s(&doc, "customer_name"));
        About { kind: s(&doc, "kind"), words: Words::new(app, &settings), settings, customer, customer_id: doc["customer"].clone(), source: doc }
    }

    pub fn statement(app: &App, settings: Value, customer_id: Value, statement: Value) -> Self {
        About { kind: "statement".into(), words: Words::new(app, &settings), settings, customer: s(&statement, "customer_name"), customer_id, source: statement }
    }

    pub fn doc_name(&self) -> String {
        format!("{} {}", self.words.t(&format!("paper.title.{}", self.kind), &[]), s(&self.source, "number"))
    }

    pub fn statement_name(&self) -> String {
        self.words.t("paper.file.statement", &[("name", self.customer.clone())])
    }

    fn values(&self) -> Vec<(&'static str, String)> {
        let of = &self.source;
        let w = &self.words;
        let day = |key: &str| Some(s(of, key)).filter(|d| !d.is_empty()).map(|d| w.day(&d)).unwrap_or_default();
        let sum = |n: Option<i64>| n.map(|n| w.money(n)).unwrap_or_default();
        let left = match self.kind.as_str() {
            "statement" => of["closing"].as_i64(),
            // The same as on the printed invoice, also when the company wrote it off.
            "invoice" => of["totals"]["total"].as_i64().map(|total| total - of["paid"].as_i64().unwrap_or(0)),
            _ => None,
        };
        vec![
            ("customer", self.customer.clone()),
            ("company", s(&self.settings["company"], "name")),
            ("number", s(of, "number")),
            ("total", sum(of["totals"]["total"].as_i64())),
            ("left", sum(left)),
            ("date", day("date")),
            ("due", day("due")),
            ("from", day("from")),
            ("to", day("to")),
        ]
    }

    /// The text of the settings, else the plugin's own, with the values in it. A line whose value is empty is left out.
    pub fn usual(&self) -> (String, String) {
        let values = self.values();
        let kept = &self.settings["mail_texts"][&self.kind];
        let text = |part: &str| Some(s(kept, part)).filter(|t| !t.is_empty()).unwrap_or_else(|| self.words.t(&format!("mail_text.{}.{part}", self.kind), &[]));
        let fill = |line: &str| fill(line, &values);
        let subject = fill(&text("subject")).replace('\n', " ");
        let missing = |line: &str| values.iter().any(|(k, v)| v.is_empty() && line.contains(&format!("{{{k}}}")));
        let body = text("body").lines().filter(|l| !missing(l)).map(fill).collect::<Vec<_>>().join("\n");
        (subject.split_whitespace().collect::<Vec<_>>().join(" "), body)
    }

    /// What a model may use.
    pub fn facts(&self) -> Value {
        let mut out: Map<String, Value> = self.values().into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), json!(v))).collect();
        let items: Vec<String> = list(&self.source["lines"]).iter().filter(|l| l["part"] != true).map(|l| s(l, "name")).filter(|n| !n.is_empty()).take(10).collect();
        if !items.is_empty() {
            out.insert("items".into(), json!(items));
        }
        Value::Object(out)
    }

    fn amounts(&self) -> Vec<String> {
        let of = &self.source;
        let digits = money::digits(&self.words.code);
        let mut whole: Vec<Option<i64>> = ["subtotal", "discount", "tax", "shipping", "adjust", "rounding", "total"].iter().map(|k| of["totals"][*k].as_i64()).collect();
        whole.extend(["left", "paid", "credit", "opening", "charged", "received", "closing"].iter().map(|k| of[*k].as_i64()));
        whole.extend(list(&of["totals"]["taxes"]).iter().map(|t| t["tax"].as_i64()));
        whole.extend(list(&of["lines"]).iter().map(|l| l["amount"].as_i64()));
        whole.extend(list(&of["payments"]).iter().map(|p| p["amount"].as_i64()));
        whole.extend(list(&of["rows"]).iter().flat_map(|r| [r["charge"].as_i64(), r["paid"].as_i64()]));
        if let Some(total) = of["totals"]["total"].as_i64() {
            let less = |n: &Value| n.as_i64().map(|n| total.saturating_sub(n));
            whole.extend([less(&of["totals"]["tax"]), less(&of["paid"])]);
        }
        let mut out: Vec<String> = whole.into_iter().flatten().map(|n| money::text(n.saturating_abs(), digits)).collect();
        out.extend(list(&of["lines"]).iter().flat_map(|l| [s(l, "price"), s(l, "qty")]).filter_map(|t| money::parse(&t, 4).ok()).map(|n| money::text(n.abs(), 4)));
        out
    }

    fn days(&self) -> Vec<String> {
        let of = &self.source;
        let mut out: Vec<String> = ["date", "due", "from", "to"].iter().map(|k| s(of, k)).collect();
        out.push(s(&of["promise"], "date"));
        out.extend(["rows", "payments", "links"].iter().flat_map(|k| list(&of[*k])).map(|r| s(r, "date")));
        out.retain(|d| dates::parse(d).is_ok());
        out
    }

    /// Texts that stand in the document as they are, whatever numbers are in them.
    fn known(&self) -> Vec<String> {
        let of = &self.source;
        let mut out: Vec<String> = ["name", "tax_no", "address", "phone", "email", "bank", "closing"].iter().map(|k| s(&self.settings["company"], k)).collect();
        out.extend(["name", "tax_no", "bill_to", "ship_to", "email", "phone"].iter().map(|k| s(&of["who"], k)));
        out.extend(["number", "ref", "order_no", "notes", "terms_text", "customer_name"].iter().map(|k| s(of, k)));
        out.extend(list(&of["lines"]).iter().flat_map(|l| [s(l, "name"), s(l, "detail")]));
        out.extend(["rows", "links", "payments"].iter().flat_map(|k| list(&of[*k])).map(|r| s(r, "number")));
        let mut out: Vec<String> = out.iter().flat_map(|t| t.lines()).map(|l| l.trim().to_string()).filter(|l| l.chars().count() > 2).collect();
        out.sort_by_key(|t| std::cmp::Reverse(t.len()));
        out
    }

    /// The numbers, amounts and days of `text` that are not the document's.
    pub fn wrong(&self, text: &str) -> Vec<String> {
        let mut left = self.known().iter().fold(text.to_string(), |t, known| t.replace(known.as_str(), " \u{1} "));
        let mut out: Vec<String> = vec![];
        let mut add = |found: &str| {
            let found = found.trim().to_string();
            if !out.contains(&found) && out.len() < 10 {
                out.push(found);
            }
        };
        for prefix in ["quote", "delivery", "invoice", "payment"].map(|k| s(&self.settings["numbers"][k], "prefix")) {
            if prefix.is_empty() {
                continue;
            }
            for found in pattern(&format!("{}[0-9]+", regex_lite::escape(&prefix))).find_iter(&left.clone()) {
                add(found.as_str());
                left = left.replace(found.as_str(), " ");
            }
        }
        let days = self.days();
        for (found, readings) in days_in(&left) {
            if !readings.iter().any(|r| days.iter().any(|d| r.fits(d))) {
                add(&found);
            }
            left = left.replacen(&found, " ", 1);
        }
        let amounts = self.amounts();
        for (found, value) in amounts_in(&left) {
            if !amounts.contains(&value) {
                add(&found);
            }
        }
        out
    }
}

fn fill(line: &str, values: &[(&str, String)]) -> String {
    // One pass, so that a name with braces in it is not taken for a word to fill in.
    let mut out = String::new();
    let mut left = line;
    while let Some(at) = left.find('{') {
        out.push_str(&left[..at]);
        left = &left[at..];
        match values.iter().find(|(k, _)| left[1..].strip_prefix(k).is_some_and(|rest| rest.starts_with('}'))) {
            Some((k, v)) => {
                out.push_str(v);
                left = &left[k.len() + 2..];
            }
            None => {
                out.push('{');
                left = &left[1..];
            }
        }
    }
    out + left
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

#[derive(Debug, PartialEq)]
struct Day {
    year: Option<u32>,
    month: u32,
    day: u32,
}

impl Day {
    fn fits(&self, day: &str) -> bool {
        let of = |from: usize, to: usize| day.get(from..to).and_then(|t| t.parse::<u32>().ok());
        self.year.is_none_or(|y| of(0, 4) == Some(y)) && of(5, 7) == Some(self.month) && of(8, 10) == Some(self.day)
    }
}

/// How the months begin in English, Spanish, French and Portuguese.
const MONTHS: [&[&str]; 12] = [
    &["jan", "ene"], &["feb", "fév", "fev"], &["mar"], &["apr", "abr", "avr"], &["may", "mai"], &["jun", "juin"], &["jul", "juil"], &["aug", "ago", "aoû", "aou"], &["sep", "set"], &["oct", "out"], &["nov"], &["dec", "dic", "déc", "dez"],
];

fn month(name: &str) -> Option<u32> {
    let name = name.to_lowercase();
    MONTHS.iter().position(|all| all.iter().any(|m| name.starts_with(m))).map(|n| n as u32 + 1)
}

/// Days written in a text. One such as 3/4/2027 is read both ways.
fn days_in(text: &str) -> Vec<(String, Vec<Day>)> {
    let n = |c: &Captures, i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
    let mut out: Vec<(String, Vec<Day>)> = vec![];
    let mut left = text.to_string();
    let mut look = |how: &str, read: &dyn Fn(&Captures) -> Option<Vec<Day>>| {
        let re = pattern(how);
        for c in re.captures_iter(&left.clone()) {
            if let Some(days) = read(&c) {
                left = left.replacen(&c[0], " ", 1);
                out.push((c[0].to_string(), days));
            }
        }
    };
    look(r"([0-9]{4})\s*[-./年년]\s*([0-9]{1,2})\s*[-./月월]\s*([0-9]{1,2})\s*[일日]?", &|c| Some(vec![Day { year: n(c, 1), month: n(c, 2)?, day: n(c, 3)? }]));
    look(r"([0-9]{1,2})\s*[月월]\s*([0-9]{1,2})\s*[일日]", &|c| Some(vec![Day { year: None, month: n(c, 1)?, day: n(c, 2)? }]));
    look(r"([0-9]{1,2})[/.]([0-9]{1,2})[/.]([0-9]{4})", &|c| Some(vec![Day { year: n(c, 3), month: n(c, 2)?, day: n(c, 1)? }, Day { year: n(c, 3), month: n(c, 1)?, day: n(c, 2)? }]));
    look(r"([A-Za-zé]{3,10})\.? ([0-9]{1,2})(?:st|nd|rd|th)?\b(?:,? ([0-9]{4}))?", &|c| Some(vec![Day { year: n(c, 3), month: month(&c[1])?, day: n(c, 2)? }]));
    look(r"([0-9]{1,2})(?:er|º|st|nd|rd|th)? (?:de |of )?([A-Za-zéûç]{3,10})\.?(?:,? (?:de |del )?([0-9]{4}))?", &|c| Some(vec![Day { year: n(c, 3), month: month(&c[2])?, day: n(c, 1)? }]));
    out
}

/// Amounts written in a text, each with its value as plain text. A number is taken for one when it has a currency or groups of three.
fn amounts_in(text: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut left = text.to_string();
    // 3만5천원, 594만 원
    let large = pattern(r"([0-9][0-9,.]*)\s*(억|만|천)\s*(?:([0-9][0-9,.]*)\s*(만|천)\s*)?([0-9][0-9,]*)?\s*원");
    let unit = |c: &Captures, i: usize| match c.get(i).map(|m| m.as_str()) { Some("억") => 1e8, Some("만") => 1e4, Some("천") => 1e3, _ => 0.0 };
    let number = |c: &Captures, i: usize| c.get(i).and_then(|m| m.as_str().replace(',', "").parse::<f64>().ok()).unwrap_or(0.0);
    for c in large.captures_iter(&left.clone()) {
        let value = number(&c, 1) * unit(&c, 2) + number(&c, 3) * unit(&c, 4) + number(&c, 5);
        out.push((c[0].to_string(), format!("{value:.0}")));
        left = left.replacen(&c[0], " ", 1);
    }
    let marks = r"₩|¥|￥|\$|€|£|R\$|USD|KRW|JPY|EUR|CNY|BRL";
    let all = pattern(&format!(r"({marks})?\s*([0-9]+(?:[.,'\u{{a0}}\u{{202f}} ][0-9]{{3}})*(?:[.,][0-9]{{1,2}})?)\s*(원|円|元|엔|위안|달러|유로|{marks})?"));
    for c in all.captures_iter(&left) {
        let typed = &c[2];
        let grouped = pattern(r"^[0-9]{1,3}(?:[.,'\u{a0}\u{202f} ][0-9]{3})+").is_match(typed);
        if c.get(1).is_none() && c.get(3).is_none() && !grouped {
            continue;
        }
        let cents = pattern(r"[.,]([0-9]{1,2})$").captures(typed).map(|m| m[1].to_string());
        let whole = cents.as_ref().map_or(typed, |cents| &typed[..typed.len() - cents.len() - 1]);
        let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
        let whole = whole.trim_start_matches('0');
        let cents = cents.unwrap_or_default();
        let cents = cents.trim_end_matches('0');
        let whole = if whole.is_empty() { "0" } else { whole };
        out.push((c[0].trim().to_string(), if cents.is_empty() { whole.to_string() } else { format!("{whole}.{cents}") }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_days_however_they_are_written() {
        for (text, day) in [("2027. 1. 21.까지", "2027-01-21"), ("2027년 1월 21일", "2027-01-21"), ("1月21日", "2027-01-21"), ("21/01/2027", "2027-01-21"), ("by January 21st, 2027", "2027-01-21"), ("el 21 de enero de 2027", "2027-01-21"), ("avant le 21 févr. 2027", "2027-02-21")] {
            let found = days_in(text);
            assert!(found.len() == 1 && found[0].1.iter().any(|d| d.fits(day)), "{text}: {found:?}");
        }
        assert!(days_in("within 7 days, 3 chairs").is_empty());
    }

    #[test]
    fn finds_amounts_however_they_are_written() {
        let one = |text: &str| amounts_in(text).into_iter().map(|(_, v)| v).collect::<Vec<_>>();
        assert_eq!(one("594만 원, 3만5천원"), ["5940000", "35000"]);
        assert_eq!(one("2,940,000원 $1,234.50 1.234,56 € 500원"), ["2940000", "1234.5", "1234.56", "500"]);
        assert_eq!(one("의자 8개, 30일 안에, 2027년"), Vec::<String>::new());
    }
}
