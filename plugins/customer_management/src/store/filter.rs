//! Which records a view shows: the words looked for and the conditions.
use super::int;
use super::rows::Row;
use super::text::{bare, digits};
use crate::cx::{self, Cx, iso, midnight, monday, month_end, months_on};
use crate::fields::{self, Type};
use chrono::{Datelike, Duration, NaiveDate};
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Value, json};

const MOST: usize = 10;

/// Fields that `calc::fill` works out.
const COUNTED: &[&str] = &["last_activity", "last_contact", "next_activity", "quiet_days", "activities_n", "contacts_n", "stage_days", "stuck"];

pub fn is_counted(key: &str) -> bool {
    COUNTED.contains(&key)
}

/// The value of any field of a record, saved or worked out.
pub fn value(r: &Row, key: &str) -> Value {
    let n = &r.calc;
    match key {
        "name" => json!(r.name),
        "company" => json!(r.company.as_ref().map(|c| &c.name)),
        "contact" => json!(r.contact.as_ref().map(|c| &c.name)),
        "prob" => json!(n.prob),
        "created" => json!(r.created_at),
        "last_activity" => json!(n.last_activity),
        "last_contact" => json!(n.last_contact),
        "next_activity" => json!(n.next_at),
        "quiet_days" => json!(n.quiet_days),
        "activities_n" => json!(n.activities_n),
        "contacts_n" => json!(n.contacts_n),
        "people_n" => json!(n.people_n),
        "deals_n" => json!(n.deals_n),
        "weighted" => json!(n.weighted),
        "stage_days" => json!(n.stage_days),
        "stuck" => json!(n.stuck),
        _ => r.v.get(key).cloned().unwrap_or(Value::Null),
    }
}

#[derive(Debug)]
enum Is {
    Has(String, bool),
    Same(String),
    Set(bool),
    In(Vec<Value>, bool),
    Num(i64, i64),
    /// Days, both counted, as a date and as moments.
    Day {
        from: String,
        to: String,
        start: i64,
        end: i64,
    },
}

#[derive(Debug)]
struct Test {
    key: String,
    ty: Type,
    is: Is,
}

#[derive(Debug, Default)]
pub struct Filter {
    quick: Vec<Test>,
    any: Vec<Vec<Test>>,
}

/// Whether a condition says enough to narrow anything.
pub fn is_whole(cx: &Cx, kind: &str, cond: &Value) -> Out<bool> {
    Ok(Test::read(cx, kind, cond)?.is_some())
}

impl Filter {
    /// A condition without its value yet is left out. One that no field has is an error.
    pub fn read(cx: &Cx, kind: &str, v: &Value) -> Out<Self> {
        let group =
            |v: &Value| -> Out<Vec<Test>> { v.as_array().into_iter().flatten().filter_map(|cond| Test::read(cx, kind, cond).transpose()).collect() };
        let quick = group(&v["quick"])?;
        let any: Vec<Vec<Test>> = v["any"].as_array().into_iter().flatten().map(group).collect::<Out<_>>()?;
        if any.len() > MOST || quick.len() > 2 * MOST || any.iter().any(|g| g.len() > MOST) {
            return Err(user("error.filter"));
        }
        Ok(Filter { quick, any: any.into_iter().filter(|g| !g.is_empty()).collect() })
    }

    pub fn is_counted(&self) -> bool {
        self.quick.iter().chain(self.any.iter().flatten()).any(|t| is_counted(&t.key))
    }

    pub fn fits(&self, r: &Row) -> bool {
        let all = |tests: &[Test]| tests.iter().all(|t| t.fits(r));
        all(&self.quick) && (self.any.is_empty() || self.any.iter().any(|g| all(g)))
    }
}

impl Test {
    fn read(cx: &Cx, kind: &str, cond: &Value) -> Out<Option<Self>> {
        let wrong = || user("error.filter");
        let (key, op, v) = (cond["key"].as_str().unwrap_or_default(), cond["op"].as_str().unwrap_or_default(), &cond["value"]);
        let f = fields::get(kind, key).ok_or_else(wrong)?;
        let is = match op {
            "set" => Some(Is::Set(true)),
            "unset" => Some(Is::Set(false)),
            "has" | "not_has" => word(v).map(|w| Is::Has(w, op == "has")),
            "is" => word(v).map(Is::Same),
            "in" | "not_in" => v.as_array().filter(|all| !all.is_empty()).map(|all| Is::In(all.clone(), op == "in")),
            "eq" if matches!(f.ty, Type::Choice(_) | Type::Owner | Type::Stage | Type::Flag) => (!v.is_null()).then(|| Is::In(vec![v.clone()], true)),
            "eq" | "gte" | "lte" | "between" if matches!(f.ty, Type::Money | Type::Int | Type::Percent) => numbers(op, v),
            "eq" | "gte" | "lte" | "between" | "during" | "before" | "after" if matches!(f.ty, Type::Date | Type::Moment) => days(cx, op, v),
            _ => return Err(wrong()),
        };
        Ok(is.map(|is| Test { key: key.into(), ty: f.ty, is }))
    }

    fn fits(&self, r: &Row) -> bool {
        if matches!(self.ty, Type::Email | Type::Domain) && !r.addresses.is_empty() {
            match &self.is {
                Is::Has(w, on) => return r.addresses.iter().any(|a| a.0.contains(w.as_str())) == *on,
                Is::Same(w) => return r.addresses.iter().any(|a| a.0 == *w),
                _ => {}
            }
        }
        let v = value(r, &self.key);
        match &self.is {
            Is::Set(on) => v.is_null() != *on,
            Is::Has(w, on) => {
                v.as_str().is_some_and(|s| s.to_lowercase().contains(w.as_str()) || (self.key == "name" && bare(s).contains(w.as_str()))) == *on
            }
            Is::Same(w) => v.as_str().is_some_and(|s| s.to_lowercase() == *w),
            Is::In(all, on) => (!v.is_null() && all.contains(&v)) == *on,
            Is::Num(from, to) => v.as_i64().is_some_and(|n| (*from..=*to).contains(&n)),
            Is::Day { from, to, start, end } => match &v {
                Value::String(d) => (from.as_str()..=to.as_str()).contains(&d.as_str()),
                v => v.as_i64().is_some_and(|at| (*start..*end).contains(&at)),
            },
        }
    }
}

fn word(v: &Value) -> Option<String> {
    let s = v.as_str().map(String::from).or_else(|| int(v).map(|n| n.to_string()))?;
    super::text::filled(&s.to_lowercase())
}

/// The two ends of `{ from, to }` or `[from, to]`.
fn ends(v: &Value) -> (&Value, &Value) {
    if v.is_array() { (&v[0], &v[1]) } else { (&v["from"], &v["to"]) }
}

fn numbers(op: &str, v: &Value) -> Option<Is> {
    let (from, to) = match op {
        "between" => (int(ends(v).0), int(ends(v).1)),
        "gte" => (int(v), None),
        "lte" => (None, int(v)),
        _ => (int(v), int(v)),
    };
    (from.is_some() || to.is_some()).then(|| Is::Num(from.unwrap_or(i64::MIN), to.unwrap_or(i64::MAX)))
}

fn days(cx: &Cx, op: &str, v: &Value) -> Option<Is> {
    let day = |v: &Value| v.as_str().and_then(cx::day);
    let one = Duration::days(1);
    let (from, to) = match (op, v.as_str()) {
        ("during", Some(name)) => named(cx.today(), name).map(|(a, b)| (Some(a), Some(b)))?,
        ("during" | "between", _) => (day(ends(v).0), day(ends(v).1)),
        ("before", _) => (None, Some(day(v)? - one)),
        ("after", _) => (Some(day(v)? + one), None),
        ("gte", _) => (Some(day(v)?), None),
        ("lte", _) => (None, Some(day(v)?)),
        _ => (Some(day(v)?), Some(day(v)?)),
    };
    (from.is_some() || to.is_some()).then(|| Is::Day {
        from: from.map_or_else(String::new, iso),
        to: to.map_or_else(|| "9999".into(), iso),
        start: from.map_or(i64::MIN, midnight),
        end: to.map_or(i64::MAX, |d| midnight(d + one)),
    })
}

/// Weeks begin on Monday. The last 7 and 30 days end today.
fn named(today: NaiveDate, name: &str) -> Option<(NaiveDate, NaiveDate)> {
    let on = |n: i64| today + Duration::days(n);
    let week = |n: i64| (monday(today) + Duration::days(7 * n), monday(today) + Duration::days(7 * n + 6));
    let first = today.with_day(1)?;
    let month = |first: NaiveDate| (first, month_end(first));
    Some(match name {
        "today" => (today, today),
        "yesterday" => (on(-1), on(-1)),
        "tomorrow" => (on(1), on(1)),
        "this_week" => week(0),
        "last_week" => week(-1),
        "next_week" => week(1),
        "this_month" => month(first),
        "last_month" => month((first - Duration::days(1)).with_day(1)?),
        "next_month" => month(months_on(first, 1)),
        "last_7" => (on(-6), today),
        "last_30" => (on(-29), today),
        _ => return None,
    })
}

/// The words looked for. All of them have to be there.
pub struct Words(Vec<Word>);

struct Word {
    text: String,
    /// When the word can be a part of a phone number.
    digits: Option<String>,
}

impl Words {
    pub fn read(q: &str) -> Self {
        let phone = |w: &str| w.chars().all(|c| c.is_ascii_digit() || "+-().".contains(c)) && w.contains(|c: char| c.is_ascii_digit());
        Words(q.to_lowercase().split_whitespace().take(20).map(|w| Word { text: w.into(), digits: phone(w).then(|| digits(w)) }).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `named` are the texts of the stage and the kind of a deal in the person's language.
    pub fn fit(&self, r: &Row, named: &[String]) -> bool {
        if self.is_empty() {
            return true;
        }
        let text = |k: &str| r.text(k).unwrap_or_default();
        let mut hay = vec![r.name.to_lowercase(), bare(&r.name)];
        match r.kind {
            "contact" => {
                hay.extend([
                    format!("{0}{1}\n{1}{0}\n{0} {1}\n{1} {0}", text("last"), text("first")).to_lowercase(),
                    text("company_text").to_lowercase(),
                ]);
                hay.extend(r.company.iter().flat_map(|c| [c.name.to_lowercase(), bare(&c.name)]));
            }
            "company" => hay.push(text("website").to_lowercase()),
            _ => {
                hay.push(text("descr").to_lowercase());
                hay.extend_from_slice(named);
            }
        }
        hay.extend(r.addresses.iter().map(|a| a.0.clone()));
        let phones = [digits(text("phone")), digits(text("mobile"))];
        self.0
            .iter()
            .all(|w| hay.iter().any(|h| h.contains(&w.text)) || w.digits.as_ref().is_some_and(|d| phones.iter().any(|p| p.contains(d.as_str()))))
    }
}
