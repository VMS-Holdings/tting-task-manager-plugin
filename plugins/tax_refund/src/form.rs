//! Checks what is to be saved, field by field. A wrong one is named by the key of the reason under `bad`.
use crate::day;
use crate::model::*;
use crate::store::{body_of, find, shape};
use serde_json::{Map, Value, json};

/// The papers of `doc.*`.
pub const DOCS: [&str; 9] = ["glasses", "academy", "uniform", "rent", "religious", "device", "parent", "disabled", "sme"];
const TRI: [&str; 3] = ["yes", "no", "unknown"];
const NOPE: [&str; 3] = ["rent", "parent", "sme"];

/// Reads the given fields over a body. A wrong one keeps what was there and is named with the reason.
struct Form<'a> {
    given: &'a Value,
    new: bool,
    zero: Value,
    out: Value,
    bad: Map<String, Value>,
}

/// A whole number, also when it came as `5.0`.
pub fn whole(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 1e15).map(|f| f as i64))
}

impl<'a> Form<'a> {
    fn wrong(&mut self, k: &str, why: &str) {
        self.bad.entry(k).or_insert_with(|| why.into());
    }

    /// The given value. An empty one becomes the default, unless `need` says why it may not be empty.
    fn take(&mut self, k: &str, need: Option<&str>) -> Option<&'a Value> {
        match (self.given.get(k).filter(|v| !v.is_null()), need) {
            (Some(v), _) => return Some(v),
            (None, Some(why)) if self.new || self.given.get(k).is_some() => self.wrong(k, why),
            (None, None) if self.given.get(k).is_some() => self.out[k] = self.zero[k].clone(),
            _ => {}
        }
        None
    }

    fn text(&mut self, k: &str, max: usize, need: bool) {
        let need = need.then_some("bad.required");
        let Some(v) = self.take(k, need) else { return };
        let text: String = v.as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect();
        match need {
            Some(why) if text.is_empty() => self.wrong(k, why),
            _ => self.out[k] = text.into(),
        }
    }

    fn number(&mut self, k: &str, need: Option<&str>, ok: impl Fn(i64) -> Result<(), &'static str>, not_a_number: &str) {
        let Some(v) = self.take(k, need) else { return };
        match whole(v).map(|n| (n, ok(n))) {
            Some((n, Ok(()))) => self.out[k] = n.into(),
            Some((_, Err(why))) => self.wrong(k, why),
            None => self.wrong(k, not_a_number),
        }
    }

    fn won(&mut self, k: &str, least: i64, need: bool) {
        let low = if least > 0 { "bad.amount_min" } else { "bad.amount" };
        let ok = |n| if n < least { Err(low) } else if n > TOP { Err("bad.too_big") } else { Ok(()) };
        self.number(k, need.then_some("bad.required"), ok, low);
    }

    fn within(&mut self, k: &str, from: i64, to: i64, why: &'static str, need: Option<&str>) {
        self.number(k, need, |n| if (from..=to).contains(&n) { Ok(()) } else { Err(why) }, why);
    }

    fn pick(&mut self, k: &str, of: &[&str], need: bool) {
        let Some(v) = self.take(k, need.then_some("bad.choose")) else { return };
        match v.as_str().filter(|v| of.contains(v)) {
            Some(v) => self.out[k] = v.into(),
            None => self.wrong(k, "bad.choose"),
        }
    }

    fn flag(&mut self, k: &str) {
        match self.take(k, None).map(Value::as_bool) {
            Some(Some(on)) => self.out[k] = on.into(),
            Some(None) => self.wrong(k, "bad.choose"),
            None => {}
        }
    }

    fn some_of(&mut self, k: &str, of: &[&str]) {
        let Some(v) = self.take(k, None) else { return };
        let list: Option<Vec<&str>> = v.as_array().and_then(|l| l.iter().map(|x| x.as_str().filter(|x| of.contains(x))).collect());
        match list {
            Some(mut list) => {
                list.sort_unstable();
                list.dedup();
                self.out[k] = json!(list);
            }
            None => self.wrong(k, "bad.choose"),
        }
    }

    fn months(&mut self) {
        for k in ["from", "to"] {
            if self.given.get(k).is_some() {
                self.within(k, 1, 12, "bad.months", Some("bad.months"));
            }
        }
        if !self.bad.contains_key("from") && !self.bad.contains_key("to") && self.out["from"].as_i64() > self.out["to"].as_i64() {
            self.wrong("to", "bad.months");
        }
    }

    fn full(&mut self, k: &str, there: usize, most: usize, why: &str) {
        if self.new && there >= most {
            self.bad.insert(k.into(), why.into());
        }
    }

    fn job(&mut self, d: &Data, id: Option<i64>) {
        self.text("name", 40, true);
        self.months();
        self.pick("pay_kind", &["annual", "month", "total"], false);
        self.won("pay", 0, true);
        self.pick("held_kind", &["month", "total"], false);
        for k in ["bonus", "pension", "health", "employment", "income_tax", "local_tax", "bonus_tax"] {
            self.won(k, 0, false);
        }
        // The box is hidden then: what was in it must not count.
        if self.out["pay_kind"] == "total" {
            self.out["bonus"] = Value::Null;
        }
        if self.out["held_kind"] == "total" {
            self.out["bonus_tax"] = Value::Null;
        }
        self.pick("sme", &["none", "youth", "other"], false);
        let sme: Sme = serde_json::from_value(self.out["sme"].clone()).unwrap_or_default();
        if sme != Sme::None && d.jobs.iter().any(|j| Some(j.id) != id && j.body.sme != Sme::None && j.body.sme != sme) {
            self.wrong("sme", "bad.sme_mixed");
        }
        self.full("name", d.jobs.len(), 20, "bad.jobs_full");
    }

    fn side(&mut self, d: &Data) {
        self.text("name", 40, false);
        self.within("month", 1, 12, "bad.months", Some("bad.required"));
        self.won("gross", 1, true);
        self.full("name", d.sides.len(), 200, "bad.sides_full");
    }

    fn family(&mut self, d: &Data, id: Option<i64>) {
        self.pick("relation", &["spouse", "child", "parent", "sibling"], true);
        self.text("name", 20, false);
        let spouse = self.out["relation"] == "spouse";
        self.within("birth_year", 1900, day::YEAR.into(), "bad.birth", None);
        if !spouse && self.out["birth_year"].is_null() {
            self.wrong("birth_year", "bad.required");
        }
        self.flag("disabled");
        self.pick("low_income", &TRI, false);
        self.pick("claimed", &TRI, false);
        self.pick("born", &["no", "first", "second", "third"], false);
        if self.out["relation"] != "child" {
            self.out["born"] = json!("no");
        }
        if spouse && !self.bad.contains_key("relation") && d.family.iter().any(|p| Some(p.id) != id && p.body.relation == Relation::Spouse) {
            self.wrong("relation", "bad.spouse_one");
        }
        self.full("relation", d.family.len(), 30, "bad.family_full");
    }

    fn spend(&mut self, d: &Data) {
        self.pick("category", &Cat::ALL.iter().map(|c| c.key()).collect::<Vec<_>>(), true);
        self.text("title", 60, false);
        self.won("amount", 1, true);
        self.won("refunded", 0, false);
        self.months();
        let cat = self.out["category"].as_str().and_then(Cat::read);
        if cat.is_some_and(Cat::only_me) {
            self.out["person"] = json!(ME);
        } else if let Some(who) = self.given.get("person") {
            // Someone removed since stays as they are until the person picks another.
            match whole(who).filter(|id| *id == ME || find(&d.family, *id).is_some() || (!self.new && self.out["person"] == *id)) {
                Some(id) => self.out["person"] = id.into(),
                None => self.wrong("person", "bad.choose"),
            }
        }
        let mine = self.out["person"] == ME;
        if cat != Some(Cat::Tuition) {
            self.out["stage"] = self.zero["stage"].clone();
        } else if self.given["stage"].is_string() {
            self.pick("stage", &["me", "school", "univ"], false);
            if (self.out["stage"] == "me") != mine && !self.bad.contains_key("person") {
                self.wrong("stage", "bad.stage");
            }
        } else if (self.out["stage"] == "me") != mine {
            self.out["stage"] = json!(if mine { "me" } else { "school" });
        }
        self.number("cap", None, |n| if [2000, 1800, 800, 600].contains(&n) { Ok(()) } else { Err("bad.choose") }, "bad.choose");
        if cat != Some(Cat::Mortgage) {
            self.out["cap"] = self.zero["cap"].clone();
        }
        self.full("category", d.spends.len(), 1000, "bad.spends_full");
    }

    fn todo(&mut self) {
        self.text("text", 80, true);
        if let Some(due) = self.take("due", None) {
            match due.as_str().map(str::trim) {
                Some("") => self.out["due"] = Value::Null,
                Some(d) if day::read(d).is_some() => self.out["due"] = d.into(),
                _ => self.wrong("due", "bad.date"),
            }
        }
        self.pick("category", &Cat::ALL.iter().map(|c| c.key()).collect::<Vec<_>>(), false);
        self.won("amount", 1, false);
        self.flag("done");
    }

    fn me(&mut self) {
        self.within("birth_year", 1900, day::YEAR.into(), "bad.birth", None);
        for k in ["disabled", "no_home", "householder", "rent_home_ok", "mortgage_home_ok", "single_parent", "woman", "side_big"] {
            self.pick(k, &TRI, false);
        }
        self.pick("married", &["no", "this_year", "before", "unknown"], false);
        self.won("side_expense", 0, false);
        self.within("side_rate", 0, 1000, "bad.rate", None);
        self.some_of("nope", &NOPE);
    }
}

/// Reads `body` over what is saved. Gives the whole body, with the old value where a new one is wrong, and what is wrong.
pub fn look_over(kind: &str, d: &Data, saved: Option<Value>, id: Option<i64>, body: &Value) -> (Value, Map<String, Value>) {
    let Some(zero) = shape(kind, &Value::Null) else { return (json!({}), Map::from_iter([("kind".to_string(), json!("bad.choose"))])) };
    let mut f = Form { given: body, new: saved.is_none(), out: saved.unwrap_or_else(|| zero.clone()), zero, bad: Map::new() };
    match kind {
        "job" => f.job(d, id),
        "side" => f.side(d),
        "family" => f.family(d, id),
        "spend" => f.spend(d),
        "todo" => f.todo(),
        _ => f.me(),
    }
    if f.zero.get("docs").is_some() {
        f.some_of("docs", &DOCS);
    }
    (f.out, f.bad)
}

/// Whether `body` can be saved, and as what. With an `id` only the given fields are read, over the saved ones.
pub fn check(kind: &str, d: &Data, id: Option<i64>, body: &Value) -> Result<Value, Map<String, Value>> {
    let (out, bad) = look_over(kind, d, id.and_then(|id| body_of(d, kind, id)).or_else(|| (kind == "me").then(|| to(&d.me))), id, body);
    if bad.is_empty() { Ok(out) } else { Err(bad) }
}
