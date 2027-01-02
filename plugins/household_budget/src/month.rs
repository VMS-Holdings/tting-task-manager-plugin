//! One month in numbers: sums, budgets, the comparison, the forecast, and the facts a look at the month is made of.
use crate::amount::Money;
use crate::ledger::{self, Budget, Entry};
use crate::rpc::Out;
use crate::{cats, day};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// The forecast swings too much in the first days.
const FORECAST_FROM: i64 = 3;
/// Fewer spending entries than this say nothing about a month.
pub const ENOUGH: usize = 5;

/// Rounded to a whole percent. Nothing spent, or money back, is 0.
pub fn percent(part: i64, whole: i64) -> i64 {
    if whole <= 0 || part <= 0 {
        return 0;
    }
    ((part as i128 * 200 + whole as i128) / (whole as i128 * 2)) as i64
}

fn spent<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> i64 {
    entries.into_iter().filter(|e| e.kind == "expense").map(|e| e.amount).sum()
}

fn by_category(entries: &[Entry]) -> HashMap<String, i64> {
    let mut sums = HashMap::new();
    for e in entries.iter().filter(|e| e.kind == "expense") {
        *sums.entry(e.category.clone()).or_insert(0) += e.amount;
    }
    sums
}

/// The entries that are no samples.
pub struct Own {
    pub income: i64,
    pub expense: i64,
    pub entries: usize,
}

impl Own {
    pub fn of(entries: &[Entry]) -> Self {
        let own: Vec<&Entry> = entries.iter().filter(|e| !e.sample).collect();
        Own { income: own.iter().filter(|e| e.kind == "income").map(|e| e.amount).sum(), entries: own.len(), expense: spent(own) }
    }
}

pub struct Month {
    pub name: String,
    /// Today's day of the month and the days of the month, when it is this month.
    pub now: Option<(i64, i64)>,
    pub entries: Vec<Entry>,
    pub spend: i64,
    pub income: i64,
    /// Expense categories with entries: the largest first.
    pub cats: Vec<(String, i64)>,
    /// The month before has entries of any kind.
    pub before_any: bool,
    /// What the spending is compared with: the month before, until the same day when this is the current month.
    pub before: i64,
    before_cats: HashMap<String, i64>,
    /// The whole month before, by category.
    pub last: HashMap<String, i64>,
    pub budgets: Vec<Budget>,
}

impl Month {
    pub fn read(c: &Connection, first: NaiveDate, today: NaiveDate) -> Out<Self> {
        let end = day::last_of(first);
        let now = (first <= today && today <= end).then(|| (today.day() as i64, end.day() as i64));
        let entries = ledger::between(c, first, end)?;
        let (from, to) = day::month_before(first);
        let before = ledger::between(c, from, to)?;
        let until = match now {
            Some((n, _)) => day::write((from + Duration::days(n - 1)).min(to)),
            None => day::write(to),
        };
        let same_days: Vec<Entry> = before.iter().filter(|e| e.date <= until).cloned().collect();
        let mut cats: Vec<(String, i64)> = by_category(&entries).into_iter().collect();
        cats.sort_by_key(|(id, n)| (-n, cats::rank(id)));
        Ok(Month {
            name: day::month_of(first),
            now,
            spend: spent(&entries),
            income: entries.iter().filter(|e| e.kind == "income").map(|e| e.amount).sum(),
            cats,
            before_any: !before.is_empty(),
            before: spent(&same_days),
            before_cats: by_category(&same_days),
            last: by_category(&before),
            budgets: ledger::budgets(c)?,
            entries,
        })
    }

    pub fn of(&self, target: &str) -> i64 {
        if target == "total" { self.spend } else { self.cats.iter().find(|x| x.0 == target).map_or(0, |x| x.1) }
    }

    pub fn budget(&self, target: &str) -> Option<i64> {
        self.budgets.iter().find(|b| b.target == target).map(|b| b.amount)
    }

    fn days_left(&self) -> Option<i64> {
        self.now.map(|(n, all)| all - n)
    }

    /// Spending at the end of the month when the days left go on like the days so far. Rent and bills do not repeat every day.
    pub fn forecast(&self) -> Option<i64> {
        let (n, all) = self.now.filter(|(n, _)| *n >= FORECAST_FROM)?;
        let today = format!("{}-{n:02}", self.name);
        let daily = spent(self.entries.iter().filter(|e| e.date <= today && e.category != "home")).max(0);
        Some(self.spend + (daily as f64 / n as f64 * (all - n) as f64).round() as i64)
    }

    /// What may go out each day that is left, by the total budget.
    pub fn a_day(&self) -> Option<i64> {
        let left = self.budget("total")? - self.spend;
        self.days_left().filter(|d| *d > 0 && left > 0).map(|d| left / d)
    }

    /// Budgets as the screen lists them: the total, then the most used.
    pub fn bars(&self) -> Vec<Value> {
        let mut rows: Vec<&Budget> = self.budgets.iter().collect();
        let used = |b: &Budget| self.of(&b.target).max(0) as f64 / b.amount as f64;
        rows.sort_by(|a, b| (b.target == "total").cmp(&(a.target == "total")).then(used(b).total_cmp(&used(a))).then(cats::rank(&a.target).cmp(&cats::rank(&b.target))));
        rows.iter()
            .map(|b| {
                let spent = self.of(&b.target);
                json!({ "target": b.target, "budget": b.amount, "spent": spent, "percent": percent(spent, b.amount), "left": b.amount - spent, "over": spent > b.amount, "sample": b.sample })
            })
            .collect()
    }

    pub fn shares(&self) -> Vec<Value> {
        // Money back can leave a category below zero: it has no share, and must not push the others over 100%.
        let whole = self.cats.iter().map(|x| x.1.max(0)).sum();
        self.cats.iter().map(|(id, n)| json!({ "id": id, "amount": n, "percent": (*n > 0).then(|| percent(*n, whole)) })).collect()
    }

    pub fn compare(&self) -> Value {
        if !self.before_any {
            return Value::Null;
        }
        let diff = self.spend - self.before;
        json!({ "before": self.before, "diff": diff, "percent": (self.before > 0).then(|| percent(diff.abs(), self.before)), "same_days": self.now.is_some() })
    }

    pub fn json(&self) -> Value {
        json!({ "month": self.name, "spend": self.spend, "income": self.income, "net": self.income - self.spend, "compare": self.compare(), "forecast": self.forecast(),
            "a_day": self.a_day(), "now": self.now.map(|(n, all)| json!({ "day": n, "days": all, "percent": percent(n, all) })), "bars": self.bars(), "cats": self.shares() })
    }

    pub fn spendings(&self) -> usize {
        self.entries.iter().filter(|e| e.kind == "expense").count()
    }

    pub fn facts(&self, money: &Money) -> Vec<Fact> {
        let mut out = vec![];
        if let (Some(total), Some(end)) = (self.budget("total"), self.forecast())
            && end > total
        {
            out.push(Fact::new("pace_over", json!({ "forecast": end, "budget": total, "over": end - total, "a_day": self.a_day() })).may("entries"));
        }
        let of_cat = |x: &&Budget| x.target != "total";
        let mut over: Vec<(&str, i64, i64)> =
            self.budgets.iter().filter(of_cat).map(|b| (b.target.as_str(), self.of(&b.target), b.amount)).filter(|(_, n, b)| n > b).collect();
        over.sort_by_key(|(id, n, b)| (b - n, cats::rank(id)));
        for (id, n, b) in over.iter().take(2) {
            out.push(Fact::new("category_over", json!({ "spent": n, "budget": b, "percent": percent(*n, *b), "over": n - b })).cat(id).may("entries"));
        }
        if let Some((n, all)) = self.now {
            let gone = n as f64 / all as f64;
            let ahead = |spent: i64, budget: i64| spent as f64 / budget as f64 - gone;
            let fast = self
                .budgets
                .iter()
                .filter(of_cat)
                .map(|b| (b, self.of(&b.target)))
                .filter(|(b, spent)| *spent <= b.amount && ahead(*spent, b.amount) >= 0.15)
                .max_by(|a, b| ahead(a.1, a.0.amount).total_cmp(&ahead(b.1, b.0.amount)));
            if let Some((b, spent)) = fast {
                let nums = json!({ "percent": percent(spent, b.amount), "gone": percent(n, all), "left": b.amount - spent });
                out.push(Fact::new("category_fast", nums).cat(&b.target).may("entries"));
            }
        }
        let small = money.of_won(10_000);
        let rises = self.cats.iter().filter_map(|(id, n)| {
            let before = *self.before_cats.get(id)?;
            (before > 0 && n - before >= small && (n - before) * 5 >= before).then_some((id, *n, before))
        });
        if let Some((id, n, before)) = rises.max_by_key(|(id, n, before)| (n - before, usize::MAX - cats::rank(id))) {
            out.push(Fact::new("category_rise", json!({ "spent": n, "before": before, "rise": n - before })).cat(id).may("entries"));
        }
        if let Some(f) = self.frequent() {
            out.push(f);
        }
        let bare = self.cats.iter().take(3).filter(|(id, n)| *n > 0 && self.budget(id).is_none());
        let advice = bare.filter_map(|(id, n)| self.last.get(id).filter(|last| **last >= small).map(|last| (id, n, last / small * small))).next();
        if let Some((id, n, suggest)) = advice {
            out.push(Fact::new("no_budget", json!({ "spent": n, "suggest": suggest })).cat(id).may("budget"));
        }
        if let (Some(total), Some(end)) = (self.budget("total"), self.forecast())
            && end <= total
        {
            out.push(Fact::new("pace_ok", json!({ "forecast": end, "budget": total, "left": total - end })));
        }
        out
    }

    /// The memo that came back most often, by what it cost.
    fn frequent(&self) -> Option<Fact> {
        let mut groups: HashMap<String, Vec<&Entry>> = HashMap::new();
        for e in self.entries.iter().filter(|e| e.kind == "expense" && e.amount > 0 && !e.memo.is_empty()) {
            groups.entry(ledger::same(&e.memo)).or_default().push(e);
        }
        let sum = |g: &[&Entry]| g.iter().map(|e| e.amount).sum::<i64>();
        let (key, group) = groups.into_iter().filter(|(_, g)| g.len() >= 4).max_by(|a, b| sum(&a.1).cmp(&sum(&b.1)).then(b.0.cmp(&a.0)))?;
        let mut f = Fact::new("frequent", json!({ "count": group.len(), "sum": sum(&group) })).cat(&group[0].category).may("entries");
        f.memo = Some((key, group[0].memo.clone()));
        Some(f)
    }
}

#[derive(Clone, Debug)]
pub struct Fact {
    pub kind: &'static str,
    pub category: Option<String>,
    /// How the memo is compared, and how it is written.
    pub memo: Option<(String, String)>,
    /// Amounts in the smallest unit, percents and counts.
    pub nums: Value,
    /// What a person can do about it: look at the entries, or set a budget.
    pub action: Option<&'static str>,
}

/// The numbers of a fact that are not money.
const COUNTS: [&str; 3] = ["percent", "gone", "count"];

impl Fact {
    fn new(kind: &'static str, nums: Value) -> Self {
        Fact { kind, category: None, memo: None, nums, action: None }
    }

    fn cat(mut self, id: &str) -> Self {
        self.category = Some(id.into());
        self
    }

    fn may(mut self, action: &'static str) -> Self {
        self.action = Some(action);
        self
    }

    pub fn id(&self) -> String {
        self.category.as_ref().filter(|_| self.memo.is_none()).map_or_else(|| self.kind.into(), |c| format!("{}:{c}", self.kind))
    }

    /// Whether an entry is behind this fact.
    pub fn holds(&self, e: &Entry) -> bool {
        e.kind == "expense" && self.category.as_deref() == Some(e.category.as_str()) && self.memo.as_ref().is_none_or(|(key, _)| ledger::same(&e.memo) == *key)
    }

    /// For an assistant: amounts in the usual notation.
    pub fn plain(&self, money: &Money) -> Value {
        let mut out = Map::from_iter([("id".to_string(), json!(self.id())), ("kind".into(), json!(self.kind))]);
        if let Some(c) = &self.category {
            out.insert("category".into(), json!(c));
        }
        if let Some((_, memo)) = &self.memo {
            out.insert("memo".into(), json!(memo));
        }
        for (k, v) in self.nums.as_object().into_iter().flatten() {
            let v = match v.as_i64() {
                Some(n) if !COUNTS.contains(&k.as_str()) => money.plain(n),
                _ => v.clone(),
            };
            out.insert(k.clone(), v);
        }
        Value::Object(out)
    }
}
