//! One thing a text tells about an item, and the checks it goes through whoever read it: the model or the plain rules.
use crate::amount::Scan;
use crate::dec::{self, Dec, HUNDRED};
use crate::items::{Kind, NAME, PLACE, PRICE_PLACES, QTY_PLACES, RATE_PLACES, clip};
use crate::money::{self, CURRENCIES, TOP, places};
use crate::rpc::{opt, s};
use crate::trade::{Op, Side};
use crate::day;
use chrono::NaiveDate;
use serde_json::{Value, json};

/// What a text tells of one item. Amounts are in the usual notation of the currency.
#[derive(Clone, Debug)]
pub struct Reading {
    pub kind: Kind,
    pub name: String,
    pub place: String,
    pub cur: String,
    /// Tells the values as they are now, and not only what changed.
    pub set: bool,
    pub ops: Vec<Op>,
    pub qty: Option<Dec>,
    pub avg: Option<Dec>,
    pub price: Option<Dec>,
    pub cost: Option<Dec>,
    pub value: Option<Dec>,
    pub amount: Option<Dec>,
    pub rate: Option<Dec>,
    pub end_date: Option<String>,
    pub guessed: Vec<String>,
    pub computed: Vec<String>,
    pub check: Vec<String>,
    pub marks: Vec<Value>,
}

pub fn mark(list: &mut Vec<String>, name: &str) {
    if !list.iter().any(|x| x == name) {
        list.push(name.into());
    }
}

impl Reading {
    pub fn json(&self) -> Value {
        let d = |d: Option<Dec>| json!(dec::text(d));
        json!({ "kind": self.kind.id(), "name": self.name, "place": self.place, "currency": self.cur, "set": self.set, "ops": self.ops.iter().map(Op::json).collect::<Vec<_>>(),
            "qty": d(self.qty), "avg": d(self.avg), "price": d(self.price), "cost": d(self.cost), "value": d(self.value), "amount": d(self.amount), "rate": d(self.rate), "end_date": self.end_date,
            "guessed": self.guessed, "computed": self.computed, "check": self.check, "marks": self.marks })
    }

    pub fn read(v: &Value) -> Option<Reading> {
        let d = |k: &str| dec::of_json(&v[k]);
        let list = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
        Some(Reading {
            kind: Kind::read(v["kind"].as_str()?)?,
            name: s(v, "name"),
            place: s(v, "place"),
            cur: s(v, "currency"),
            set: v["set"] == true,
            ops: v["ops"].as_array()?.iter().filter_map(Op::read).collect(),
            qty: d("qty"),
            avg: d("avg"),
            price: d("price"),
            cost: d("cost"),
            value: d("value"),
            amount: d("amount"),
            rate: d("rate"),
            end_date: opt(v, "end_date"),
            guessed: list("guessed"),
            computed: list("computed"),
            check: list("check"),
            marks: v["marks"].as_array().cloned().unwrap_or_default(),
        })
    }

    /// Another kind chosen on the row: the one amount goes to the box the new kind has.
    pub fn turn(&mut self, kind: Kind, cur: &str) {
        self.cur = cur.into();
        if (self.kind == Kind::Invest) != (kind == Kind::Invest) {
            let worth = self.value.or(self.amount).or(self.cost).or_else(|| self.qty.zip(self.price.or(self.avg)).map(|(q, p)| dec::mul(q, p)));
            (self.qty, self.avg, self.price, self.cost, self.value, self.amount) = (None, None, None, None, None, None);
            if kind == Kind::Invest { self.value = worth } else { self.amount = worth }
        }
        self.kind = kind;
    }
}

pub struct Facts<'a> {
    /// What the lines the item was read from hold.
    pub scans: Vec<&'a Scan>,
    pub base: &'a str,
    pub lang: &'a str,
    pub today: NaiveDate,
}

impl Facts<'_> {
    fn has(&self, d: Dec) -> bool {
        self.scans.iter().any(|s| s.amounts.iter().any(|a| a.value == d.abs()))
    }

    fn has_day(&self, d: &str) -> bool {
        self.scans.iter().any(|s| s.days.iter().any(|x| x.date(self.today).map(day::write).as_deref() == Some(d)))
    }
}

/// Checks one item of an answer against the lines it says it came from.
pub fn check(v: &Value, f: &Facts) -> Reading {
    let mut r = Reading {
        kind: Kind::Other, name: clip(&s(v, "name"), NAME), place: clip(&s(v, "place"), PLACE), cur: s(v, "currency"), set: true, ops: vec![], qty: None, avg: None, price: None, cost: None,
        value: None, amount: None, rate: None, end_date: None, guessed: vec![], computed: vec![], check: vec![], marks: vec![],
    };
    for g in v["guessed"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        mark(&mut r.guessed, if g == "avg_price" { "avg" } else { g });
    }
    r.kind = Kind::read(&s(v, "kind")).unwrap_or_else(|| {
        mark(&mut r.guessed, "kind");
        Kind::Other
    });
    // Unwritten, it is the base currency: that is a rule, not a guess.
    if r.cur == f.base {
        r.guessed.retain(|g| g != "currency");
    }
    let main = if r.kind == Kind::Invest { "value" } else { "amount" };
    let written: Vec<&str> = f.scans.iter().flat_map(|s| s.amounts.iter().filter_map(|a| a.cur)).collect();
    let known = CURRENCIES.contains(&r.cur.as_str());
    if !known || (!written.is_empty() && !written.contains(&r.cur.as_str())) {
        if !known {
            r.cur = f.base.into();
        }
        mark(&mut r.check, main);
        r.marks.push(json!({ "key": "mark.currency", "vars": {} }));
    }
    numbers(&mut r, v, f);
    let side = Side::read(&s(v, "op")).map(|side| side.fit(r.kind));
    if let Some(side) = side {
        let given = r.amount.or(r.value).or(r.cost);
        let price = r.avg.or(r.price);
        r.ops = vec![Op { side, qty: r.qty, price, amount: given, all: v["all"] == true && [Side::Sell, Side::Minus].contains(&side) }];
        r.set = false;
        (r.qty, r.avg, r.price, r.cost, r.value, r.amount) = (None, None, None, None, None, None);
        return r;
    }
    if r.kind == Kind::Invest {
        fill(&mut r, v, f);
    }
    r
}

fn numbers(r: &mut Reading, v: &Value, f: &Facts) {
    let invest = r.kind == Kind::Invest;
    let p = places(&r.cur);
    let top = dec::major(TOP, p);
    let mut take = |key: &str, field: &'static str, to: u32| {
        let given = dec::of_json(&v[key]).filter(|d| !d.is_zero() || field != "qty")?;
        let d = dec::round(given.abs(), to);
        let odd = given < Dec::ZERO && r.kind != Kind::Loan;
        if d > top || odd || !f.has(given) {
            mark(&mut r.check, field);
        }
        (d <= top).then_some(d)
    };
    if invest {
        r.qty = take("qty", "qty", QTY_PLACES);
        r.avg = take("avg_price", "avg", PRICE_PLACES);
        r.price = take("price", "price", PRICE_PLACES);
        r.cost = take("cost", "cost", p);
        r.value = take("value", "value", p);
        // One bare amount of an investment is what it is worth.
        if r.value.is_none() && r.cost.is_none() && r.qty.is_none() {
            r.value = take("amount", "value", p);
        } else {
            r.amount = take("amount", "value", p);
        }
    } else {
        r.amount = take("amount", "amount", p);
    }
    if [Kind::Cash, Kind::Loan].contains(&r.kind) {
        r.rate = dec::of_json(&v["rate"]).filter(|d| *d >= Dec::ZERO && *d <= HUNDRED).map(|d| dec::round(d, RATE_PLACES));
        if r.rate.is_some_and(|d| !f.has(d)) {
            mark(&mut r.check, "rate");
        }
    }
    if r.kind != Kind::Other {
        r.end_date = opt(v, "end_date").filter(|d| day::read(d).is_some());
        if r.end_date.as_ref().is_some_and(|d| !f.has_day(d)) {
            mark(&mut r.check, "end_date");
        }
    }
}

/// Works out the numbers of an investment that the text leaves to be worked out, and tells when the written ones do not fit together.
fn fill(r: &mut Reading, v: &Value, f: &Facts) {
    let p = places(&r.cur);
    let told = dec::of_json(&v["profit_rate"]);
    let (cost, value, avg, price) = (r.cost, r.value, r.avg, r.price);
    if let (None, Some(value)) = (r.cost, r.value) {
        let by_profit = dec::of_json(&v["profit"]).and_then(|p| value.checked_sub(p));
        let by_rate = || told.filter(|t| *t > -HUNDRED).and_then(|t| value.checked_div(Dec::ONE + t / HUNDRED));
        r.cost = by_profit.or_else(by_rate).map(|d| dec::round(d, p)).filter(|d| *d >= Dec::ZERO);
    }
    if let Some(q) = r.qty {
        let per = |whole: Option<Dec>| whole.and_then(|w| w.checked_div(q)).map(|d| dec::round(d, PRICE_PLACES));
        r.price = r.price.or_else(|| per(r.value));
        r.avg = r.avg.or_else(|| per(r.cost));
        for (name, was, now) in [("price", price, r.price), ("avg", avg, r.avg)] {
            if was.is_none() && now.is_some() {
                mark(&mut r.computed, name);
            }
        }
        if let (Some(price), Some(value)) = (price, value) {
            let made = dec::round(dec::mul(q, price), p);
            if (made - value).abs() > dec::mul(value.abs(), Dec::new(1, 2)) {
                mark(&mut r.check, "qty");
                mark(&mut r.check, "price");
                let show = |d: Dec| money::show_dec(d, &r.cur, p, f.lang);
                r.marks.push(json!({ "key": "mark.mismatch", "vars": { "qty": money::write(q, 0, f.lang), "price": show(price), "made": show(made), "wrote": show(value) } }));
            }
        }
    } else if cost.is_none() && r.cost.is_some() {
        mark(&mut r.computed, "cost");
    }
    let known = if r.qty.is_some() { avg.zip(price) } else { cost.zip(value) };
    if let (Some((from, to)), Some(told)) = (known.filter(|x| !x.0.is_zero()), told) {
        let made = (to - from).checked_div(from).map(|d| dec::round(dec::mul(d, HUNDRED), 2)).unwrap_or_default();
        if (made - told).abs() > Dec::ONE {
            let fields = if r.qty.is_some() { ["avg", "price"] } else { ["cost", "value"] };
            fields.iter().for_each(|x| mark(&mut r.check, x));
            r.marks.push(json!({ "key": "mark.gain_mismatch", "vars": { "made": money::write(made, 0, f.lang), "wrote": money::write(told, 0, f.lang) } }));
        }
    }
}
