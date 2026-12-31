//! What is saved, read at once: the goals with what is in them, the money not split yet, and every sum the screen and the tools show.
use crate::amount::{Money, TOP, of_lang};
use crate::cal::Month;
use crate::day;
use crate::db;
use crate::ledger::{self, Place};
use crate::rpc::{Out, fault, user};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::cmp::Reverse;

pub const KINDS: [&str; 9] = ["travel", "home", "car", "emergency", "event", "bill", "gadget", "study", "other"];
pub const NAME_MAX: usize = 40;
pub const MEMO_MAX: usize = 60;
/// Goals that are not ended.
pub const MOST: usize = 50;
/// The last month that can be picked, from this one.
pub const FAR: i64 = 600;

/// Rounded up. Nothing to share is 0.
pub fn share(rest: i64, parts: i64) -> i64 {
    if rest <= 0 || parts <= 0 { 0 } else { (rest - 1) / parts + 1 }
}

/// The numbers one goal is worked out from.
#[derive(Clone, Copy, Debug)]
pub struct Calc {
    pub now: Month,
    pub target: i64,
    pub due: Option<Month>,
    pub monthly: Option<i64>,
    pub held: i64,
    /// Put in this month, less what was moved out.
    pub put: i64,
    pub paused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    At(Month),
    Far,
}

impl Calc {
    /// Missing at the start of the month: putting in this month's share does not change what a month needs.
    fn rest(&self) -> i64 {
        (self.target - (self.held - self.put)).max(0)
    }

    pub fn left(&self) -> i64 {
        (self.target - self.held).max(0)
    }

    /// This month and the month it is due both count.
    pub fn months(&self) -> Option<i64> {
        self.due.map(|d| d.since(self.now) + 1)
    }

    pub fn done(&self) -> bool {
        self.held >= self.target
    }

    pub fn late(&self) -> bool {
        !self.done() && self.months().is_some_and(|n| n <= 0)
    }

    /// What this month was to take, from what was missing when it began.
    fn portion(&self) -> i64 {
        match self.months() {
            Some(n) => share(self.rest(), n),
            None => self.monthly.unwrap_or(0).min(self.rest()),
        }
    }

    /// What every month takes. Once more than this month's share is in, only the months after it are left to fill.
    pub fn need(&self) -> i64 {
        if self.done() {
            0
        } else if self.put <= self.portion() {
            self.portion()
        } else {
            self.months().map_or(self.monthly.unwrap_or(0).min(self.left()), |n| share(self.left(), n - 1))
        }
    }

    pub fn more(&self) -> i64 {
        if self.paused || self.late() { 0 } else { (self.need() - self.put).min(self.left()).max(0) }
    }

    pub fn percent(&self) -> i64 {
        (i128::from(self.held) * 100 / i128::from(self.target)).clamp(0, 100) as i64
    }

    pub fn reach(&self) -> Option<Reach> {
        let monthly = self.monthly.filter(|m| self.due.is_none() && *m > 0)?;
        let months = if self.put > self.portion() { 1 + share(self.left(), monthly) } else { share(self.rest(), monthly).max(1) };
        Some(if months > FAR { Reach::Far } else { Reach::At(self.now.plus(months - 1)) })
    }

    /// What a month takes from the next one on when nothing more goes in now.
    pub fn after_pause(&self) -> Option<i64> {
        self.months().filter(|n| *n > 1).map(|n| share(self.left(), n - 1))
    }

    pub fn state(&self) -> &'static str {
        if self.done() {
            "done"
        } else if self.late() {
            "late"
        } else if self.paused {
            "paused"
        } else if self.more() > 0 {
            "more"
        } else if self.due.is_some() {
            "on_time"
        } else {
            "slow"
        }
    }
}

fn reach_json(r: Option<Reach>) -> Value {
    match r {
        Some(Reach::At(m)) => json!({ "month": m.to_string() }),
        Some(Reach::Far) => json!({ "far": true }),
        None => Value::Null,
    }
}

#[derive(Clone, Debug)]
pub struct Goal {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub memo: String,
    pub start: i64,
    pub ended: Option<(String, i64)>,
    pub pos: i64,
    pub sample: bool,
    pub calc: Calc,
}

impl Goal {
    pub fn active(&self) -> bool {
        self.ended.is_none()
    }

    fn group(&self) -> (u8, &'static str) {
        match self.calc.state() {
            "late" => (0, "look"),
            "more" => (1, "more"),
            "done" => (3, "done"),
            _ => (2, "ok"),
        }
    }

    /// The soonest first, then the order of the list. Goals without a month come last.
    pub fn turn(&self) -> (bool, Option<Month>, i64) {
        (self.calc.due.is_none(), self.calc.due, self.pos)
    }

    /// The field a person can change, as it is saved.
    pub fn field(&self, name: &str) -> Value {
        match name {
            "name" => json!(self.name),
            "kind" => json!(self.kind),
            "target" => json!(self.calc.target),
            "due" => json!(self.calc.due.map(|d| d.to_string())),
            "monthly" => json!(self.calc.monthly),
            "memo" => json!(self.memo),
            "start" => json!(self.start),
            _ => Value::Null,
        }
    }
}

pub struct Book {
    pub money: Money,
    pub today: NaiveDate,
    pub now: Month,
    pub rev: i64,
    pub capacity: Option<i64>,
    pub pool: i64,
    /// In the order of the list, the ended ones too.
    pub goals: Vec<Goal>,
}

pub fn currency(c: &Connection, lang: &str) -> Out<String> {
    let kept = db::setting(c, "currency")?;
    Ok(kept.as_str().unwrap_or_else(|| of_lang(lang)).to_string())
}

impl Book {
    pub fn read(c: &Connection, lang: &str, today: NaiveDate) -> Out<Self> {
        let now = Month::of(today);
        let sums = ledger::sums(c, now)?;
        let goals = db::all(
            c,
            "SELECT id, name, kind, target, due, monthly, memo, paused, ended_on, ended_held, pos, sample FROM goals ORDER BY pos, id",
            [],
            |r| {
                let id = r.get(0)?;
                let month = |i: usize| r.get::<_, Option<String>>(i).map(|m| m.as_deref().and_then(Month::read));
                let of = sums.goals.get(&id).copied().unwrap_or_default();
                Ok(Goal {
                    id,
                    name: r.get(1)?,
                    kind: r.get(2)?,
                    memo: r.get(6)?,
                    start: of.start,
                    ended: r.get::<_, Option<String>>(8)?.map(|d| (d, r.get::<_, Option<i64>>(9).ok().flatten().unwrap_or(0))),
                    pos: r.get(10)?,
                    sample: r.get(11)?,
                    calc: Calc { now, target: r.get(3)?, due: month(4)?, monthly: r.get(5)?, held: of.held, put: of.put, paused: month(7)? == Some(now) },
                })
            },
        )?;
        let money = Money { cur: currency(c, lang)?, lang: lang.to_string() };
        Ok(Book { money, today, now, rev: db::rev(c)?, capacity: db::setting(c, "capacity")?.as_i64(), pool: sums.pool, goals })
    }

    /// Changes when anything saved or the month changes: what was worked out before is then out of date.
    pub fn token(&self) -> String {
        format!("{}-{}", self.rev, self.now)
    }

    pub fn active(&self) -> impl Iterator<Item = &Goal> {
        self.goals.iter().filter(|g| g.active())
    }

    pub fn get(&self, id: i64) -> Out<&Goal> {
        self.goals.iter().find(|g| g.id == id).ok_or_else(|| user("error.gone"))
    }

    pub fn live(&self, id: i64) -> Out<&Goal> {
        self.get(id).and_then(|g| if g.active() { Ok(g) } else { Err(user("error.gone")) })
    }

    pub fn needed(&self) -> i64 {
        self.active().map(|g| g.calc.need()).sum()
    }

    /// What this month still takes, with what is in already.
    pub fn more(&self) -> i64 {
        self.active().map(|g| g.calc.more()).sum()
    }

    pub fn short(&self) -> Option<i64> {
        self.capacity.map(|cap| self.needed() - cap)
    }

    pub fn held(&self, place: Place) -> i64 {
        match place {
            Place::Out => i64::MAX,
            Place::Pool => self.pool,
            Place::Goal(id) => self.goals.iter().find(|g| g.id == id).map_or(0, |g| g.calc.held),
        }
    }

    /// Fails with how much is missing when `amount` cannot leave `place`.
    pub fn can_give(&self, place: Place, amount: i64) -> Out<()> {
        let held = self.held(place);
        if amount <= held {
            return Ok(());
        }
        Err(match place {
            Place::Pool => fault("error.pool_short", json!({ "amount": amount - held })),
            _ => fault("error.held_short", json!({ "amount": amount - held, "held": held })),
        })
    }

    pub fn can_take(&self, place: Place, amount: i64) -> Out<()> {
        if place != Place::Out && self.held(place).saturating_add(amount) > TOP { Err(user("error.money_top")) } else { Ok(()) }
    }

    /// The goal that would change places with this one: only the order among goals due in the same month matters.
    pub fn neighbor(&self, g: &Goal, by: i64) -> Option<&Goal> {
        let same = self.active().filter(|o| o.id != g.id && o.calc.due == g.calc.due);
        if by < 0 { same.filter(|o| o.pos < g.pos).max_by_key(|o| o.pos) } else { same.filter(|o| o.pos > g.pos).min_by_key(|o| o.pos) }
    }

    /// As the list shows them.
    pub fn shown(&self) -> Vec<&Goal> {
        let mut out: Vec<&Goal> = self.active().collect();
        out.sort_by_key(|g| (g.group().0, g.turn()));
        out
    }

    pub fn ended(&self) -> Vec<&Goal> {
        let mut out: Vec<&Goal> = self.goals.iter().filter(|g| !g.active()).collect();
        out.sort_by_key(|g| Reverse((g.ended.as_ref().map(|e| e.0.clone()), g.id)));
        out
    }

    pub fn goal_json(&self, g: &Goal) -> Value {
        let k = &g.calc;
        json!({
            "id": g.id, "name": g.name, "kind": g.kind, "target": k.target, "due": k.due.map(|d| d.to_string()), "monthly": k.monthly, "memo": g.memo, "start": g.start,
            "held": k.held, "put": k.put, "left": k.left(), "over": (k.held - k.target).max(0), "percent": k.percent(), "need": k.need(), "more": k.more(),
            "months_left": k.months(), "reach": reach_json(k.reach()), "paused": k.paused, "after_pause": k.after_pause(), "state": k.state(), "group": g.group().1,
            "can_pause": !k.done() && !k.late(), "can_up": self.neighbor(g, -1).is_some(), "can_down": self.neighbor(g, 1).is_some(), "sample": g.sample,
        })
    }

    pub fn ended_json(g: &Goal) -> Value {
        json!({ "id": g.id, "name": g.name, "kind": g.kind, "target": g.calc.target, "ended_on": g.ended.as_ref().map(|e| &e.0), "ended_held": g.ended.as_ref().map(|e| e.1), "sample": g.sample })
    }

    pub fn json(&self, c: &Connection) -> Out<Value> {
        let records = ledger::count(c)?;
        let sample = json!({ "goals": self.goals.iter().filter(|g| g.sample).count(), "records": ledger::sample_rows(c)? });
        let draft = db::setting(c, "draft")?;
        Ok(json!({
            "rev": self.rev, "today": day::write(self.today), "month": self.now.to_string(), "currency": self.money.cur, "places": self.money.places(),
            "currencies": crate::amount::CURRENCIES, "currency_free": self.goals.is_empty() && !ledger::any(c)?, "empty": self.goals.is_empty() && !ledger::any(c)?,
            "capacity": self.capacity, "pool": self.pool, "saved": self.active().map(|g| g.calc.held).sum::<i64>(), "needed": self.needed(), "more": self.more(), "short": self.short(),
            "late": self.active().filter(|g| g.calc.late()).count(), "sample": sample,
            "goals": self.shown().into_iter().map(|g| self.goal_json(g)).collect::<Vec<_>>(), "ended": self.ended().into_iter().map(Self::ended_json).collect::<Vec<_>>(),
            "records": records, "max_due": self.now.plus(FAR).to_string(),
            "draft": { "text": draft["text"].as_str().unwrap_or_default(), "preview": draft["preview"] },
        }))
    }

    /// Whether a goal with this name is there, apart from `but`.
    pub fn named(&self, name: &str, but: Option<i64>) -> Option<&Goal> {
        let key = name_key(name);
        self.active().find(|g| Some(g.id) != but && !key.is_empty() && name_key(&g.name) == key)
    }
}

/// Two names with the same key are taken for the same goal.
pub fn name_key(name: &str) -> String {
    name.split_whitespace().collect::<String>().to_lowercase()
}

pub fn clip(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect::<String>().trim().to_string()
}

/// What can be wrong in a field, as a text key.
pub fn wrong(field: &str, v: &Value, now: Month) -> Option<&'static str> {
    let amount = |least: i64| match v.as_i64() {
        Some(n) if n < least => Some("bad.amount"),
        Some(n) if n > TOP => Some("bad.amount_top"),
        Some(_) => None,
        None => Some("bad.amount"),
    };
    match field {
        "name" => v.as_str().is_none_or(|s| s.trim().is_empty()).then_some("bad.name"),
        "target" if v.is_null() => Some("bad.target"),
        "target" => amount(1),
        "monthly" if v.is_null() => None,
        "monthly" => amount(1),
        "start" if v.is_null() => None,
        "start" => amount(0),
        "due" if v.is_null() => None,
        "due" => match v.as_str().and_then(Month::read) {
            None => Some("bad.due"),
            Some(m) if m < now => Some("bad.due_past"),
            Some(m) if m.since(now) > FAR => Some("bad.due_far"),
            Some(_) => None,
        },
        "kind" => (!v.as_str().is_some_and(|k| KINDS.contains(&k))).then_some("error.bad_goal"),
        _ => None,
    }
}

/// What the fields of a goal would come to before they are saved.
pub fn preview(book: &Book, args: &Value) -> Out<Value> {
    let was = args["id"].as_i64().map(|id| book.live(id)).transpose()?;
    let mut bad = serde_json::Map::new();
    for field in ["target", "due", "monthly", "start"] {
        let kept = was.is_some_and(|g| g.field(field) == args[field]);
        if let Some(key) = wrong(field, &args[field], book.now).filter(|_| !kept) {
            bad.insert(field.into(), json!(key));
        }
    }
    let due = args["due"].as_str().and_then(Month::read);
    let start = args["start"].as_i64().unwrap_or(0);
    let (held, put, paused) = was.map_or((start, 0, false), |g| (g.calc.held + start - g.start, g.calc.put, g.calc.paused));
    if held < 0 && !bad.contains_key("start") {
        bad.insert("start".into(), json!("bad.start_low"));
    }
    let monthly = args["monthly"].as_i64().filter(|_| due.is_none());
    let exists = book.named(args["name"].as_str().unwrap_or_default(), was.map(|g| g.id)).is_some();
    let calc = args["target"].as_i64().filter(|_| bad.is_empty()).map(|target| Calc { now: book.now, target, due, monthly, held, put, paused });
    Ok(json!({
        "need": calc.map(|k| k.need()), "more": calc.map(|k| k.more()), "percent": calc.map(|k| k.percent()), "months_left": calc.and_then(|k| k.months()),
        "reach": reach_json(calc.and_then(|k| k.reach())), "exists": exists, "bad": bad,
    }))
}

/// What every month would take once the checked rows are saved.
pub fn sum_rows(book: &Book, args: &Value) -> Value {
    let mut after = book.needed();
    let items: Vec<Value> = args["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| {
            let ok = ["target", "due", "monthly", "start"].iter().all(|f| wrong(f, &i[*f], book.now).is_none());
            let due = i["due"].as_str().and_then(Month::read);
            let calc = i["target"].as_i64().filter(|_| ok).map(|target| Calc {
                now: book.now,
                target,
                due,
                monthly: i["monthly"].as_i64().filter(|_| due.is_none()),
                held: i["start"].as_i64().unwrap_or(0),
                put: 0,
                paused: false,
            });
            let need = calc.map(|k| k.need());
            after += need.filter(|_| i["on"].as_bool().unwrap_or(true)).unwrap_or(0);
            json!({ "need": need })
        })
        .collect();
    let capacity = args["capacity"].as_i64().or(book.capacity);
    json!({ "items": items, "before": book.needed(), "after": after, "over": capacity.is_some_and(|cap| after > cap) })
}
