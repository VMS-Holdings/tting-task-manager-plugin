//! Everything a calculation needs besides one month: the people, their terms, the items, the rates and the settings.
use crate::item::{self, Item, Kind, Rate};
use crate::rpc::{Out, Rpc, s, user, user_with};
use crate::say::{Say, hundredths, wire};
use crate::{calc, day, db};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The largest amount in one cell.
pub const MOST: i64 = 1_000_000_000;
pub const PEOPLE: usize = 1000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Staff {
    pub id: i64,
    pub name: String,
    pub number: String,
    pub dept: String,
    pub title: String,
    pub joined: String,
    pub left: Option<String>,
    #[serde(default)]
    pub sample: bool,
}

impl Staff {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "number": self.number, "dept": self.dept, "title": self.title, "joined": self.joined, "left": self.left, "sample": self.sample })
    }
}

/// What a person is paid from `since` on. Hours are in hundredths.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Terms {
    #[serde(default)]
    pub since: String,
    /// By the id of the item, in won.
    pub amounts: BTreeMap<i64, i64>,
    pub hours: i64,
    pub day_hours: i64,
    pub pension: bool,
    pub health: bool,
    pub employ: bool,
    pub pension_base: Option<i64>,
    pub health_base: Option<i64>,
    pub family: i64,
    /// Children of 8 to 20.
    pub kids: i64,
    /// Children up to 6.
    pub infants: i64,
    /// Percent of the income tax: 80, 100 or 120.
    pub tax: i64,
}

impl Default for Terms {
    fn default() -> Self {
        Terms {
            since: String::new(), amounts: BTreeMap::new(), hours: 20_900, day_hours: 800, pension: true, health: true, employ: true, pension_base: None, health_base: None,
            family: 1, kids: 0, infants: 0, tax: 100,
        }
    }
}

impl Terms {
    pub fn amount(&self, item: i64) -> i64 {
        self.amounts.get(&item).copied().unwrap_or(0)
    }

    pub fn json(&self) -> Value {
        json!({
            "since": self.since, "amounts": self.amounts, "hours": wire(self.hours), "day_hours": wire(self.day_hours), "pension": self.pension, "health": self.health, "employ": self.employ,
            "pension_base": self.pension_base, "health_base": self.health_base, "family": self.family, "kids": self.kids, "infants": self.infants, "tax": self.tax,
        })
    }

    /// Takes over the fields that are given, in the shape of `json`.
    pub fn change(&mut self, v: &Value, items: &[Item]) -> Out<()> {
        let won = |x: &Value| hundredths(x).filter(|n| n % 100 == 0 && (0..=MOST * 100).contains(n)).map(|n| n / 100);
        for (k, x) in v["amounts"].as_object().into_iter().flatten() {
            let id: i64 = k.parse().map_err(|_| user("error.no_item"))?;
            if !items.iter().any(|i| i.id == id && i.in_terms()) {
                return Err(user("error.no_item"));
            }
            match won(x) {
                Some(0) => drop(self.amounts.remove(&id)),
                Some(n) => drop(self.amounts.insert(id, n)),
                None if x.is_null() || x == "" => drop(self.amounts.remove(&id)),
                None => return Err(user("bad.amount")),
            }
        }
        let span = |k: &str, old: i64, from: i64, to: i64, bad: &str| match &v[k] {
            Value::Null => Ok(old),
            x => hundredths(x).filter(|n| (from..=to).contains(n)).ok_or_else(|| user(bad)),
        };
        self.hours = span("hours", self.hours, 100, 20_900, "bad.hours_month")?;
        self.day_hours = span("day_hours", self.day_hours, 25, 2_400, "bad.hours_day")?;
        for (k, on) in [("pension", &mut self.pension), ("health", &mut self.health), ("employ", &mut self.employ)] {
            *on = v[k].as_bool().unwrap_or(*on);
        }
        for (k, base) in [("pension_base", &mut self.pension_base), ("health_base", &mut self.health_base)] {
            match v.get(k) {
                None => {}
                Some(x) if x.is_null() || x == "" => *base = None,
                Some(x) => *base = Some(won(x).ok_or_else(|| user("bad.amount"))?),
            }
        }
        let count = |k: &str, old: i64| match &v[k] {
            Value::Null => Ok(old),
            x => hundredths(x).filter(|n| n % 100 == 0 && (0..=3000).contains(n)).map(|n| n / 100).ok_or_else(|| user("bad.family")),
        };
        (self.family, self.kids, self.infants) = (count("family", self.family)?, count("kids", self.kids)?, count("infants", self.infants)?);
        if self.family < 1 {
            return Err(user("bad.family"));
        }
        if self.kids + self.infants > self.family - 1 {
            return Err(user("bad.children"));
        }
        if let Some(n) = v["tax"].as_i64() {
            self.tax = Some(n).filter(|n| [80, 100, 120].contains(n)).ok_or_else(|| user("bad.tax_share"))?;
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub company: String,
    /// 1 to 28, or 0 for the last day.
    pub pay_day: i64,
    /// Paid in the month after.
    pub pay_next: bool,
    pub prorate: bool,
    /// Points out times below 1.5.
    pub check_times: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { company: String::new(), pay_day: 0, pay_next: false, prorate: true, check_times: true }
    }
}

impl Settings {
    pub fn load(c: &Connection) -> Out<Self> {
        Ok(serde_json::from_value(db::setting(c, "book")?).unwrap_or_default())
    }

    pub fn pay_day_of(&self, month: &str) -> String {
        let month = if self.pay_next { day::shift(month, 1) } else { month.to_string() };
        if self.pay_day == 0 { day::last(&month).map(day::write).unwrap_or_default() } else { format!("{month}-{:02}", self.pay_day) }
    }
}

pub fn save_settings(c: &Connection, v: &Value) -> Rpc {
    let mut now = Settings::load(c)?;
    if v["company"].is_string() {
        now.company = clip(&s(v, "company"), 60);
    }
    if !v["pay_day"].is_null() {
        now.pay_day = v["pay_day"].as_i64().filter(|n| (0..=28).contains(n)).ok_or_else(|| user("bad.pay_day"))?;
    }
    for (k, on) in [("pay_next", &mut now.pay_next), ("prorate", &mut now.prorate), ("check_times", &mut now.check_times)] {
        *on = v[k].as_bool().unwrap_or(*on);
    }
    db::put_setting(c, "book", &json!(now))?;
    db::bump(c)?;
    Ok(json!(now))
}

pub struct Book {
    pub staff: Vec<Staff>,
    /// By person, the earliest first.
    pub terms: BTreeMap<i64, Vec<Terms>>,
    pub items: Vec<Item>,
    pub rates: Vec<Rate>,
    pub settings: Settings,
}

impl Book {
    pub fn load(c: &Connection) -> Out<Self> {
        let staff = db::all(c, "SELECT id, name, number, dept, title, joined, left_on, sample FROM staff ORDER BY id", [], |r| {
            Ok(Staff { id: r.get(0)?, name: r.get(1)?, number: r.get(2)?, dept: r.get(3)?, title: r.get(4)?, joined: r.get(5)?, left: r.get(6)?, sample: r.get(7)? })
        })?;
        let mut terms: BTreeMap<i64, Vec<Terms>> = BTreeMap::new();
        let rows = db::all(c, "SELECT staff, since, data FROM terms ORDER BY staff, since", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, db::json_at(r, 2)?)))?;
        for (who, since, data) in rows {
            let t: Terms = serde_json::from_value(data).unwrap_or_default();
            terms.entry(who).or_default().push(Terms { since, ..t });
        }
        Ok(Book { staff, terms, items: item::items(c)?, rates: item::rates(c)?, settings: Settings::load(c)? })
    }

    pub fn person(&self, id: i64) -> Option<&Staff> {
        self.staff.iter().find(|p| p.id == id)
    }

    pub fn item(&self, id: i64) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn code(&self, code: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.code == code)
    }

    /// The last terms that begin no later than the month.
    pub fn terms_at(&self, staff: i64, month: &str) -> Option<&Terms> {
        self.terms.get(&staff)?.iter().rev().find(|t| t.since.as_str() <= month)
    }

    pub fn rate_at(&self, month: &str) -> Rate {
        self.rates.iter().rev().find(|r| r.since.as_str() <= month).or(self.rates.first()).cloned().unwrap_or_default()
    }
}

/// One line without spaces at the ends, cut at `max` letters.
pub fn clip(text: &str, max: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// Names are the same with other spaces and capitals.
pub fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

// ---------- changes ----------

/// Adds a person, or changes the fields that are given. With `terms` it saves those from `terms.since` too.
pub fn save_staff(c: &Connection, v: &Value, sample: bool) -> Rpc {
    let book_staff = |id: i64| db::one(c, "SELECT id, name, number, dept, title, joined, left_on, sample FROM staff WHERE id = ?1", [id], |r| {
        Ok(Staff { id: r.get(0)?, name: r.get(1)?, number: r.get(2)?, dept: r.get(3)?, title: r.get(4)?, joined: r.get(5)?, left: r.get(6)?, sample: r.get(7)? })
    });
    let old = v["id"].as_i64().map(|id| book_staff(id)?.ok_or_else(|| user("error.no_staff"))).transpose()?;
    let new = old.is_none();
    let mut p = old.unwrap_or(Staff { sample, ..Staff::default() });
    for (k, field, max) in [("name", &mut p.name, 40), ("number", &mut p.number, 20), ("dept", &mut p.dept, 40), ("title", &mut p.title, 40)] {
        if let Some(text) = v[k].as_str() {
            if text.trim().chars().count() > max {
                return Err(user(format!("bad.{k}")));
            }
            *field = clip(text, max);
        }
    }
    if p.name.is_empty() {
        return Err(user("bad.name"));
    }
    if v["joined"].is_string() || new {
        p.joined = day::read(&s(v, "joined")).map(day::write).ok_or_else(|| user("bad.joined"))?;
    }
    match v.get("left") {
        None => {}
        Some(x) if x.is_null() || x == "" => p.left = None,
        Some(x) => p.left = Some(x.as_str().and_then(day::read).map(day::write).ok_or_else(|| user("bad.left"))?),
    }
    if p.left.as_ref().is_some_and(|l| *l < p.joined) {
        return Err(user("bad.left_early"));
    }
    if !p.number.is_empty() && db::count(c, "SELECT count(*) FROM staff WHERE number = ?1 AND id <> ?2", params![p.number, p.id])? > 0 {
        return Err(user_with("bad.number_same", json!({ "number": p.number })));
    }
    if new {
        if db::count(c, "SELECT count(*) FROM staff", [])? as usize >= PEOPLE {
            return Err(user_with("error.too_many_staff", json!({ "n": PEOPLE })));
        }
        c.execute(
            "INSERT INTO staff (name, number, dept, title, joined, left_on, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![p.name, p.number, p.dept, p.title, p.joined, p.left, p.sample],
        )?;
        p.id = c.last_insert_rowid();
    } else {
        c.execute("UPDATE staff SET name = ?2, number = ?3, dept = ?4, title = ?5, joined = ?6, left_on = ?7 WHERE id = ?1", params![p.id, p.name, p.number, p.dept, p.title, p.joined, p.left])?;
    }
    if v["terms"].is_object() {
        save_terms(c, p.id, &v["terms"])?;
    }
    db::bump(c)?;
    Ok(json!({ "id": p.id }))
}

/// Terms from a month on: the given fields over the terms that month had before. `was`: the month they began in until now.
pub fn save_terms(c: &Connection, staff: i64, v: &Value) -> Rpc {
    let book = Book::load(c)?;
    book.person(staff).ok_or_else(|| user("error.no_staff"))?;
    let since = s(v, "since");
    if day::first(&since).is_none() {
        return Err(user("bad.since"));
    }
    let was = s(v, "was");
    let of = |month: &str| book.terms.get(&staff).and_then(|all| all.iter().find(|t| t.since == month));
    if !was.is_empty() && of(&was).is_none() {
        return Err(user("error.no_terms"));
    }
    if !was.is_empty() && was != since && of(&since).is_some() {
        return Err(user("bad.since_same"));
    }
    let mut terms = of(&was).or_else(|| book.terms_at(staff, &since)).cloned().unwrap_or_default();
    terms.change(v, &book.items)?;
    if !was.is_empty() && was != since {
        c.execute("DELETE FROM terms WHERE staff = ?1 AND since = ?2", params![staff, was])?;
    }
    terms.since = since.clone();
    c.execute(
        "INSERT INTO terms (staff, since, data) VALUES (?1, ?2, ?3) ON CONFLICT (staff, since) DO UPDATE SET data = excluded.data",
        params![staff, since, json!(terms).to_string()],
    )?;
    db::bump(c)?;
    Ok(json!({ "since": since }))
}

pub fn delete_terms(c: &Connection, staff: i64, since: &str) -> Rpc {
    let n = c.execute("DELETE FROM terms WHERE staff = ?1 AND since = ?2", params![staff, since])?;
    db::bump(c)?;
    Ok(json!({ "n": n }))
}

/// Closed ledgers the person is in, and what would go with the person.
pub fn delete_check(c: &Connection, id: i64) -> Rpc {
    let p = Book::load(c)?.person(id).cloned().ok_or_else(|| user("error.no_staff"))?;
    let closed = db::count(c, "SELECT count(*) FROM ledgers, json_each(ledgers.frozen, '$.lines') AS l WHERE ledgers.frozen IS NOT NULL AND json_extract(l.value, '$.staff.id') = ?1", [id])?;
    let records = db::count(c, "SELECT (SELECT count(*) FROM records WHERE staff = ?1) + (SELECT count(*) FROM amounts WHERE staff = ?1)", [id])?;
    Ok(json!({ "name": p.name, "closed": closed, "records": records }))
}

pub fn delete_staff(c: &Connection, id: i64) -> Rpc {
    let check = delete_check(c, id)?;
    if check["closed"] != 0 {
        return Err(user("error.staff_closed"));
    }
    c.execute("DELETE FROM staff WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(check)
}

/// A whole month under the terms, with the rates of `month`.
pub fn estimate(book: &Book, v: &Value, month: &str, say: &Say) -> Rpc {
    let mut terms = v["staff"].as_i64().and_then(|id| book.terms_at(id, month)).cloned().unwrap_or_default();
    terms.change(&v["terms"], &book.items)?;
    let staff = Staff { joined: "1990-01-01".into(), ..Staff::default() };
    let l = calc::line(book, month, &book.settings.pay_day_of(month), &staff, Some(&terms), &calc::Entries::default());
    let hourly = l.hourly_step.iter().map(|x| say.step(x)).collect::<Vec<_>>();
    Ok(json!({ "pay": l.pay, "deduct": l.deduct, "net": l.net, "hourly": l.hourly, "hourly_step": hourly }))
}

/// The people for their own tab, with the terms of `month`.
pub fn people(book: &Book, month: &str, today: &str) -> Vec<Value> {
    let base = book.code("base").map_or(0, |i| i.id);
    book.staff
        .iter()
        .map(|p| {
            let t = book.terms_at(p.id, month);
            let fixed: i64 = t.map_or(0, |t| book.items.iter().filter(|i| i.active && i.pay && i.kind == Kind::Month && i.id != base).map(|i| t.amount(i.id)).sum());
            let left = p.left.as_deref().is_some_and(|l| l < today);
            let mut v = p.json();
            v["status"] = json!(if left { "left" } else if t.is_none() { "no_terms" } else { "here" });
            v["base"] = json!(t.map(|t| t.amount(base)));
            v["fixed"] = json!(t.map(|_| fixed));
            v["hourly"] = json!(t.map(|t| calc::hourly(book, t).0));
            v["family"] = json!(t.map(|t| t.family));
            v["terms"] = json!(book.terms.get(&p.id).into_iter().flatten().map(Terms::json).collect::<Vec<_>>());
            v
        })
        .collect()
}
