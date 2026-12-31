//! Every calculation of the report, and what each number is made of. `None`: a value it needs is not filled in.
//! Limits are compared in whole numbers; a share is shown cut off after one decimal, so that 29.97 % never reads 30.0 %.
use crate::catalog::{COUNTED, PARTNER_SUMS, REINVEST, SUPPORT};
use crate::day;
use crate::store::{Book, Line};
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// `part` of `all`, in tenths of a percent, cut off. `None` when there is nothing to take a share of.
pub fn tenths(part: i64, all: i64) -> Option<i64> {
    (all > 0).then(|| (i128::from(part) * 1000).div_euclid(i128::from(all)) as i64)
}
/// Whether `part` is at least `percent` of `all`.
pub fn reaches(part: i64, all: i64, percent: i64) -> bool {
    i128::from(part) * 100 >= i128::from(all) * i128::from(percent)
}
/// Won as thousands of won, cut off toward 0, as the official form has it.
pub fn thousands(won: i64) -> i64 {
    won / 1000
}

// ---------- staff ----------
/// Why a person is not on the list of the last day of the year. `None`: counted.
pub fn staff_out(l: &Line, year: i32) -> Option<&'static str> {
    let base = day::base(year);
    match l.s("excluded") {
        "rep" => return Some("rep"),
        "parent" => return Some("parent"),
        _ => {}
    }
    match (l.date("joined"), l.date("left")) {
        (None, _) => Some("no_joined"),
        (Some(j), _) if j > base => Some("later"),
        (_, Some(x)) if x <= base => Some("left"),
        _ => None,
    }
}
/// Belongs to a vulnerable group on the last day of the year.
pub fn weak(l: &Line, year: i32) -> bool {
    let group = l.s("group");
    if group.is_empty() || group == "none" {
        return false;
    }
    match (l.date("group_since"), l.date("joined")) {
        // Low income counts only when it was so at the time of hiring.
        (Some(since), Some(joined)) if group == "low_income" && since > joined => false,
        (Some(since), _) => since <= day::base(year),
        _ => true,
    }
}
fn paid(l: &Line) -> bool {
    matches!(l.s("social_job"), "jobs" | "experts")
}
fn helped(l: &Line) -> bool {
    l.s("other_support") == "yes"
}

#[derive(Default, Debug, PartialEq)]
pub struct Crew {
    pub n: i64,
    pub own: i64,
    pub paid: i64,
    pub other: i64,
    /// Won, rounded. `None`: nobody has it filled in.
    pub wage: Option<i64>,
    /// Tenths of an hour a week, rounded.
    pub hours: Option<i64>,
    pub no_wage: i64,
    pub no_hours: i64,
}
fn mean(values: &[i64]) -> Option<i64> {
    let n = values.len() as i128;
    (n > 0).then(|| ((values.iter().map(|v| i128::from(*v)).sum::<i128>() * 2 + n) / (n * 2)) as i64)
}
fn crew(people: &[&Line]) -> Crew {
    let wages: Vec<i64> = people.iter().filter_map(|l| l.n("wage")).collect();
    let hours: Vec<i64> = people.iter().filter_map(|l| l.n("hours")).collect();
    let count = |f: &dyn Fn(&Line) -> bool| people.iter().filter(|l| f(l)).count() as i64;
    Crew {
        n: people.len() as i64,
        // Who gets both is in both columns and taken off once.
        own: count(&|l| !paid(l) && !helped(l)),
        paid: count(&paid),
        other: count(&helped),
        wage: mean(&wages),
        hours: mean(&hours),
        no_wage: people.len() as i64 - wages.len() as i64,
        no_hours: people.len() as i64 - hours.len() as i64,
    }
}

pub struct Calc<'a> {
    pub b: &'a Book,
    year: i32,
}
impl<'a> Calc<'a> {
    pub fn new(b: &'a Book) -> Self {
        Calc { b, year: b.year() }
    }

    pub fn staff(&self) -> Vec<&'a Line> {
        self.b.of("staff").filter(|l| staff_out(l, self.year).is_none()).collect()
    }
    /// `which`: weak, rest or all.
    pub fn staff_of(&self, which: &str) -> Vec<&'a Line> {
        self.staff().into_iter().filter(|l| which == "all" || (which == "weak") == weak(l, self.year)).collect()
    }
    pub fn crew(&self, which: &str) -> Crew {
        crew(&self.staff_of(which))
    }
    /// Vulnerable people who live in the area, and how many it is not known of.
    pub fn staff_local(&self) -> (i64, i64) {
        let weak = self.staff_of("weak");
        (weak.iter().filter(|l| l.data["local"] == true).count() as i64, weak.iter().filter(|l| l.data["local"].is_null()).count() as i64)
    }

    // ---------- meetings ----------
    pub fn main_body(&self) -> Option<&'a Line> {
        self.b.of("body").find(|l| l.data["main"] == true)
    }
    pub fn meetings(&self, body: i64) -> Vec<&'a Line> {
        let mut m: Vec<&Line> = self.b.of("meeting").filter(|l| l.n("body") == Some(body)).collect();
        m.sort_by_key(|l| l.date("date"));
        m
    }
    pub fn attended(&self, body: i64, role: &str) -> i64 {
        self.meetings(body).iter().map(|m| role_count(m, role)).sum()
    }
    /// Meetings in the first and the second half of the year.
    pub fn halves(&self, body: i64) -> (i64, i64) {
        let first = self.meetings(body).iter().filter(|m| m.date("date").is_some_and(|d| d < day::ymd(self.year, 7, 1))).count() as i64;
        (first, self.meetings(body).len() as i64 - first)
    }

    // ---------- services ----------
    pub fn services(&self) -> Vec<&'a Line> {
        self.b.of("service").filter(|l| l.s("excluded").is_empty() && l.data["targets"].as_array().is_some_and(|t| !t.is_empty())).collect()
    }
    /// People served, by who they are.
    pub fn served(&self) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        for l in self.services() {
            for t in l.data["targets"].as_array().into_iter().flatten() {
                *out.entry(t["who"].as_str().unwrap_or_default().to_string()).or_insert(0) += people(l, t, "n");
            }
        }
        out
    }
    /// `(vulnerable, vulnerable who live in the area, all)`.
    pub fn served_sums(&self) -> (i64, i64, i64) {
        let served = self.served();
        let all = served.values().sum();
        let weak: i64 = served.iter().filter(|(who, _)| *who != "none").map(|(_, n)| n).sum();
        let local = self.services().iter().flat_map(|l| l.data["targets"].as_array().into_iter().flatten().filter(|t| t["who"] != "none").map(|t| people(l, t, "local"))).sum();
        (weak, local, all)
    }

    // ---------- money ----------
    fn f(&self, key: &str) -> Option<i64> {
        if self.b.yes("finance.no_sheet") && matches!(key, "finance.materials" | "finance.expenses" | "finance.labor") {
            return Some(0);
        }
        self.b.n(key)
    }
    pub fn private(&self) -> Option<i64> {
        Some(self.f("finance.sales")? - self.f("finance.public_sales")?)
    }
    pub fn gross(&self) -> Option<i64> {
        Some(self.f("finance.sales")? - self.f("finance.cogs")?)
    }
    pub fn operating(&self) -> Option<i64> {
        Some(self.gross()? - self.f("finance.sga")?)
    }
    pub fn pretax(&self) -> Option<i64> {
        Some(self.operating()? + self.f("finance.other_income")? - self.f("finance.other_cost")?)
    }
    pub fn net(&self) -> Option<i64> {
        Some(self.pretax()? - self.f("finance.tax")?)
    }
    /// Income from the business itself: support that was booked as sales is taken off.
    pub fn income(&self) -> Option<i64> {
        Some(self.f("finance.sales")? - self.f("finance.mixed_support").unwrap_or(0))
    }
    pub fn labor(&self) -> Option<i64> {
        Some(self.f("finance.staff_cost")? + self.f("finance.labor")?)
    }

    // ---------- profit ----------
    /// Profit of the year before the report's, which is what the report shows the use of.
    pub fn prev_profit(&self) -> Option<i64> {
        Some((self.b.n("profit.prev_net")? - self.b.n("profit.prev_reserve")?).max(0))
    }
    pub fn profit(&self) -> Option<i64> {
        Some((self.net()? - self.b.n("profit.reserve")?).max(0))
    }
    pub fn reinvest_base(&self) -> Option<i64> {
        self.prev_profit().map(|p| (p * 2 + 2) / 3)
    }
    pub fn reinvested(&self) -> i64 {
        self.b.of("reinvest").filter_map(|l| l.n("amount")).sum()
    }
    pub fn dividend_limit(&self) -> Option<i64> {
        self.profit().map(|p| p / 3)
    }

    // ---------- sums of lists ----------
    /// Without loans, which are not income.
    pub fn support_income(&self) -> i64 {
        self.b.of("support").filter(|l| !matches!(l.s("kind"), "gov_fund" | "priv_finance")).filter_map(|l| l.n("amount")).sum()
    }
    pub fn support_of(&self, side: &str) -> i64 {
        self.b.of("support").filter(|l| l.s("kind").starts_with(side)).filter_map(|l| l.n("amount")).sum()
    }
    pub fn partner_sum(&self, col: &str) -> i64 {
        self.b.of("partner").filter_map(|l| l.n(col)).sum()
    }
    pub fn shares(&self) -> i64 {
        self.b.of("owner").filter_map(|l| l.n("share")).sum()
    }

    /// Everything the screen shows as calculated, by the key `evidence` takes.
    pub fn json(&self) -> Value {
        let mut out = Map::new();
        let mut put = |k: String, v: Value| { out.insert(k, v); };
        for which in ["weak", "rest", "all"] {
            let c = self.crew(which);
            for (k, v) in [("n", Some(c.n)), ("own", Some(c.own)), ("paid", Some(c.paid)), ("other", Some(c.other)), ("wage", c.wage), ("hours", c.hours)] {
                put(format!("staff.{which}.{k}"), json!(v));
            }
            put(format!("staff.{which}.no_wage"), json!(c.no_wage));
            put(format!("staff.{which}.no_hours"), json!(c.no_hours));
        }
        let (all, weak) = (self.crew("all").n, self.crew("weak").n);
        let (local, unknown) = self.staff_local();
        put("staff.ratio".into(), json!(tenths(weak, all)));
        put("staff.local_ratio".into(), json!(tenths(local, all)));
        put("staff.local_unknown".into(), json!(unknown));
        put("staff.out".into(), json!(self.b.of("staff").count() as i64 - all));
        for body in self.b.of("body") {
            for role in COUNTED {
                put(format!("meet.{}.{role}", body.id), json!(self.attended(body.id, role)));
            }
            let (first, second) = self.halves(body.id);
            put(format!("meet.{}.count", body.id), json!(first + second));
            put(format!("meet.{}.first", body.id), json!(first));
            put(format!("meet.{}.second", body.id), json!(second));
        }
        for (who, n) in self.served() {
            put(format!("served.{who}"), json!(n));
        }
        let (weak, local, all) = self.served_sums();
        for (k, v) in [("served_all", json!(all)), ("served_weak", json!(weak)), ("services.ratio", json!(tenths(weak, all))), ("services.local_ratio", json!(tenths(local, all)))] {
            put(k.into(), v);
        }
        for (k, v) in [
            ("finance.private", self.private()), ("finance.gross", self.gross()), ("finance.operating", self.operating()), ("finance.pretax", self.pretax()),
            ("finance.net", self.net()), ("finance.income", self.income()), ("finance.labor_all", self.labor()),
            ("finance.ratio", self.income().zip(self.labor()).and_then(|(i, l)| tenths(i, l))), ("reinvest.profit", self.prev_profit()), ("reinvest.base", self.reinvest_base()),
            ("reinvest.sum", Some(self.reinvested())), ("reinvest.short", self.reinvest_base().map(|b| (b - self.reinvested()).max(0))),
            ("plan.profit", self.profit()), ("plan.base", self.profit().map(|p| (p * 2 + 2) / 3)), ("dividend.limit", self.dividend_limit()),
            ("support.gov", Some(self.support_of("gov"))), ("support.priv", Some(self.support_of("priv"))), ("support.income", Some(self.support_income())),
            ("support.diff", self.b.n("finance.other_income").map(|o| o - self.support_income())), ("owners.sum", Some(self.shares())),
            ("local.ratio", self.b.n("local.main").zip(self.b.n("local.total")).and_then(|(m, t)| tenths(m, t))),
            ("local.suggest_income", self.f("finance.sales").zip(self.f("finance.other_income")).map(|(a, b)| a + b)),
            ("local.suggest_spending", self.f("finance.cogs").zip(self.f("finance.sga")).zip(self.f("finance.other_cost")).map(|((a, b), c)| a + b + c)),
        ] {
            put(k.into(), json!(v));
        }
        for col in PARTNER_SUMS {
            put(format!("partners.{col}"), json!(self.partner_sum(col)));
        }
        for (kind, _, _) in REINVEST {
            put(format!("reinvest.{kind}"), json!(self.b.of("reinvest").filter(|l| l.s("kind") == *kind).filter_map(|l| l.n("amount")).sum::<i64>()));
        }
        for (kind, _, _) in SUPPORT {
            put(format!("support.{kind}"), json!(self.b.of("support").filter(|l| l.s("kind") == *kind).filter_map(|l| l.n("amount")).sum::<i64>()));
        }
        Value::Object(out)
    }
}

pub fn role_count(m: &Line, role: &str) -> i64 {
    m.data["people"].as_array().into_iter().flatten().filter(|p| p["role"] == role).count() as i64
}
/// People of one target times how often, or how many months.
pub fn people(l: &Line, target: &Value, key: &str) -> i64 {
    target[key].as_i64().unwrap_or(0).saturating_mul(l.n("times").unwrap_or(1))
}
