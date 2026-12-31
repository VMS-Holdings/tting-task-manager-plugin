//! What the answers of an inspection come to: which questions are shown, what is still missing, points and measurements.
use crate::form::{num, round, sections};
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::HashSet;

fn array(v: &Value) -> impl DoubleEndedIterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

pub fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

// ---------- measurements ----------

/// `in`, `out` or `critical`. A value on a limit counts as the better side. None without any limit.
pub fn verdict(spec: &Value, value: f64) -> Option<&'static str> {
    let limit = |k: &str| spec[k].as_f64();
    let (min, low, high, max) = (limit("min"), limit("low"), limit("high"), limit("max"));
    let past = |lo: Option<f64>, hi: Option<f64>| lo.is_some_and(|x| value < x) || hi.is_some_and(|x| value > x);
    if min.or(low).or(high).or(max).is_none() {
        None
    } else if past(min, max) {
        Some("critical")
    } else if past(low, high) {
        Some("out")
    } else {
        Some("in")
    }
}

pub fn bad(verdict: &Value) -> bool {
    verdict == "out" || verdict == "critical"
}

fn rank(v: &Value) -> u8 {
    ["in", "out", "critical"].iter().position(|x| v == x).map_or(0, |i| i as u8 + 1)
}

/// The last reading of every sample, in the order of the samples.
pub fn last(answer: &Value) -> Vec<&Value> {
    let mut out: Vec<&Value> = vec![];
    for r in array(&answer["readings"]).rev() {
        if !out.iter().any(|x| x["sample"] == r["sample"]) {
            out.push(r);
        }
    }
    out.sort_by_key(|r| r["sample"].as_i64());
    out
}

/// The reading that decides about the question: the worst of the last ones, not counting skipped samples.
pub fn worst(answer: &Value) -> Option<&Value> {
    last(answer).into_iter().filter(|r| !r["value"].is_null()).max_by_key(|r| rank(&r["verdict"]))
}

/// What the person does next about a value outside the limits.
fn step(item: &Value, answer: &Value, has_action: bool) -> Option<&'static str> {
    let w = worst(answer).filter(|w| bad(&w["verdict"]))?;
    if !text(item, "help").is_empty() && answer["seen"].is_null() {
        Some("seen")
    } else if text(answer, "note").is_empty() {
        Some("note")
    } else if w["try"] == 1 {
        Some("again")
    } else {
        (!has_action).then_some("action")
    }
}

pub fn measured(item: &Value, answer: &Value, has_action: bool) -> Value {
    let last = last(answer);
    let values: Vec<f64> = last.iter().filter_map(|r| r["value"].as_f64()).collect();
    let most = |f: fn(f64, f64) -> f64| values.iter().copied().reduce(f).map(num);
    let avg = (!values.is_empty()).then(|| num(round(values.iter().sum::<f64>() / values.len() as f64, 6)));
    let by_sample: Map<String, Value> = last.iter().map(|r| (r["sample"].to_string(), (*r).clone())).collect();
    json!({ "verdict": worst(answer).map(|w| w["verdict"].clone()), "avg": avg, "min": most(f64::min), "max": most(f64::max),
        "skipped": last.len() - values.len(), "last": by_sample, "step": step(item, answer, has_action) })
}

// ---------- questions ----------

fn options<'a>(item: &'a Value, answer: &'a Value) -> impl Iterator<Item = &'a Value> {
    let value = &answer["value"];
    array(&item["options"]).filter(move |o| *value == o["id"] || array(value).any(|v| *v == o["id"]))
}

fn fires(item: &Value, answer: &Value, when: &Value) -> bool {
    if when["op"] == "is" {
        let on = |id: &Value| array(&when["options"]).any(|x| x == id);
        return if item["type"] == "check" { (answer["value"] == true) != on(&json!("off")) } else { options(item, answer).any(|o| on(&o["id"])) };
    }
    let (a, b) = (when["a"].as_f64().unwrap_or(0.0), when["b"].as_f64().unwrap_or(0.0));
    let holds = |v: f64| match when["op"].as_str() {
        Some("over") => v > a,
        Some("under") => v < a,
        _ => a <= v && v <= b,
    };
    if item["type"] == "measure" { last(answer).iter().filter_map(|r| r["value"].as_f64()).any(holds) } else { answer["value"].as_f64().is_some_and(holds) }
}

fn fired<'a>(item: &'a Value, answer: &'a Value) -> impl Iterator<Item = &'a Value> {
    array(&item["rules"]).filter(move |r| fires(item, answer, &r["when"]))
}

pub fn answered(item: &Value, answer: &Value) -> bool {
    match text(item, "type") {
        "measure" => last(answer).len() as i64 >= item["samples"].as_i64().unwrap_or(1),
        "photo" => array(&answer["photos"]).next().is_some(),
        _ => !answer["value"].is_null(),
    }
}

pub fn flagged(item: &Value, answer: &Value) -> bool {
    if item["type"] == "measure" { worst(answer).is_some_and(|w| bad(&w["verdict"])) } else { options(item, answer).any(|o| o["flag"] == true) }
}

/// Points got and the most there are, or none when the answer takes the question out of the count.
fn points(item: &Value, answer: &Value) -> Option<(f64, f64)> {
    let score = |o: &Value| o["score"].as_f64().unwrap_or(0.0);
    if options(item, answer).any(|o| o["na"] == true) {
        return None;
    }
    let got = options(item, answer).map(score).sum();
    let all = || array(&item["options"]).filter(|o| o["na"] != true).map(score);
    Some(match text(item, "type") {
        "choice" => (got, all().reduce(f64::max).unwrap_or(0.0)),
        "multi" => (got, all().filter(|x| *x > 0.0).sum()),
        "check" => (if answer["value"] == true { score(item) } else { 0.0 }, score(item).max(0.0)),
        "slider" if item["scored"] == true => (answer["value"].as_f64().unwrap_or(0.0), item["range"]["max"].as_f64().unwrap_or(0.0)),
        _ => (0.0, 0.0),
    })
}

/// `pct` is null when there is nothing to get.
pub fn score(got: f64, max: f64) -> Value {
    let (got, max) = (round(got, 2), round(max, 2));
    json!({ "got": num(got), "max": num(max), "pct": (max > 0.0).then(|| num(round(got / max * 100.0, 2))) })
}

fn missing(item: &Value, answer: &Value, has_action: bool) -> Option<&'static str> {
    let need = |k: &str| fired(item, answer).any(|r| r["need"][k] == true);
    let measure = item["type"] == "measure";
    let bad = measure && flagged(item, answer);
    if item["must"] == true && !answered(item, answer) {
        Some(if measure { "measure" } else { "answer" })
    } else if bad && !text(item, "help").is_empty() && answer["seen"].is_null() {
        Some("seen")
    } else if (bad || need("note")) && text(answer, "note").is_empty() {
        Some("note")
    } else if need("photo") && array(&answer["photos"]).next().is_none() {
        Some("photo")
    } else {
        (need("action") && !has_action).then_some("action")
    }
}

// ---------- the whole ----------

pub struct Shown<'a> {
    pub item: &'a Value,
    /// Empty on the first page.
    pub section: &'a str,
}

pub struct View<'a> {
    pub visible: Vec<Shown<'a>>,
    pub flagged: Vec<&'a Value>,
    /// Flagged questions with no action and no decision to go without one.
    pub undecided: Vec<&'a Value>,
    pub missing: Vec<(&'a Value, &'static str)>,
    pub locked: Vec<&'a str>,
    pub score: Value,
    pub sections: Map<String, Value>,
    pub done: usize,
    pub total: usize,
}

fn show<'a>(items: &'a Value, section: &'a str, answers: &'a Value, out: &mut Vec<Shown<'a>>) {
    for item in array(items) {
        out.push(Shown { item, section });
        for r in fired(item, &answers[text(item, "id")]) {
            show(&r["items"], section, answers, out);
        }
    }
}

/// The actions of a question that still exist.
pub fn live(answer: &Value, actions: &HashSet<i64>) -> Vec<i64> {
    array(&answer["actions"]).filter_map(Value::as_i64).filter(|id| actions.contains(id)).collect()
}

/// `data` of an inspection, with the ids of all actions there are.
pub fn view<'a>(data: &'a Value, actions: &HashSet<i64>) -> View<'a> {
    let (form, answers) = (&data["form"], &data["answers"]);
    let answer = |item: &Value| &answers[text(item, "id")];
    let mut visible = vec![];
    show(&form["cover"], "", answers, &mut visible);
    for x in sections(form) {
        show(&x["items"], text(x, "id"), answers, &mut visible);
    }
    let has = |item: &Value| !live(answer(item), actions).is_empty();
    let flagged_now: Vec<&Value> = visible.iter().map(|x| x.item).filter(|i| flagged(i, answer(i))).collect();
    let undecided = flagged_now.iter().copied().filter(|i| !has(i) && answer(i)["skipped"] != true).collect();
    let missing_now: Vec<(&Value, &str)> = visible.iter().filter_map(|x| Some((x.item, missing(x.item, answer(x.item), has(x.item))?))).collect();

    let (mut parts, mut locked, mut shut) = (Map::new(), vec![], false);
    let (mut done, mut total) = (0, 0);
    for x in sections(form) {
        let id = text(x, "id");
        let items: Vec<&Value> = visible.iter().filter(|v| v.section == id).map(|v| v.item).collect();
        let n = items.iter().filter(|i| answered(i, answer(i))).count();
        let mut part = sum(&items, answers);
        part["done"] = json!(n);
        part["total"] = json!(items.len());
        parts.insert(id.into(), part);
        (done, total) = (done + n, total + items.len());
        if shut {
            locked.push(id);
        }
        // Without a required question a gate would open before anything is answered.
        let held = |i: &&Value| flagged(i, answer(i)) || missing_now.iter().any(|(m, _)| m["id"] == i["id"]);
        let passed = !items.iter().any(held) && (n == items.len() || items.iter().any(|i| i["must"] == true));
        shut = shut || (x["gate"] == true && !passed && data["passed"][id].is_null());
    }
    let all: Vec<&Value> = visible.iter().map(|x| x.item).collect();
    View { score: sum(&all, answers), visible, flagged: flagged_now, undecided, missing: missing_now, locked, sections: parts, done, total }
}

fn sum(items: &[&Value], answers: &Value) -> Value {
    let (got, max) = items.iter().filter_map(|i| points(i, &answers[text(i, "id")])).fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    score(got, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form;

    fn choice(rules: Value) -> Value {
        json!({ "ask": "Q", "type": "choice", "must": true, "rules": rules, "options": [{ "id": "y", "text": "Yes", "score": 1 },
            { "id": "n", "text": "No", "flag": true }, { "id": "x", "text": "N/A", "na": true }] })
    }

    fn data(sections: Value, answers: Value) -> Value {
        json!({ "form": form::check(&json!({ "pages": [{ "sections": sections }] })).unwrap().unwrap(), "answers": answers })
    }

    fn result(d: &Value) -> (f64, f64, Option<f64>) {
        let x = view(d, &HashSet::new()).score;
        (x["got"].as_f64().unwrap(), x["max"].as_f64().unwrap(), x["pct"].as_f64())
    }

    #[test]
    fn points_of_fourteen_questions() {
        let q = json!([{ "items": vec![choice(json!([])); 14] }]);
        let of = |answers: Value| result(&data(q.clone(), answers));
        let v = |x: &str| json!({ "value": x });
        assert_eq!(of(json!({})), (0.0, 14.0, Some(0.0)));
        assert_eq!(of(json!({ "i1": v("y") })), (1.0, 14.0, Some(7.14)));
        assert_eq!(of(json!({ "i1": v("y"), "i2": v("n") })), (1.0, 14.0, Some(7.14)));
        assert_eq!(of(json!({ "i1": v("y"), "i3": v("x") })), (1.0, 13.0, Some(7.69)));
        assert_eq!(of(json!({ "i1": { "value": null }, "i3": v("x") })), (0.0, 13.0, Some(0.0)));
        let all: Map<String, Value> = (1..=14).map(|n| (format!("i{n}"), v("x"))).collect();
        assert_eq!(of(json!(all)), (0.0, 0.0, None));
    }

    #[test]
    fn points_of_the_other_kinds() {
        let opt = |id: &str, score: f64| json!({ "id": id, "text": id, "score": score });
        let items = json!([{ "items": [
            { "id": "m", "ask": "Q", "type": "multi", "options": [opt("a", 2.0), opt("b", 3.0), opt("c", -2.0)] },
            { "id": "k", "ask": "Q", "type": "check", "score": 0.5 },
            { "id": "l", "ask": "Q", "type": "slider", "scored": true, "range": { "min": 0, "max": 5, "step": 1 } }] }]);
        let of = |a: Value| result(&data(items.clone(), a));
        assert_eq!(of(json!({ "m": { "value": ["a", "b"] }, "k": { "value": true }, "l": { "value": 4 } })), (9.5, 10.5, Some(90.48)));
        assert_eq!(of(json!({ "m": { "value": ["c"] } })), (-2.0, 10.5, Some(-19.05)));
        assert_eq!((score(-2.0, 5.0)["pct"].clone(), score(7.0, 14.0)["pct"].to_string(), score(1.0, -1.0)["pct"].clone()), (json!(-40), "50".into(), Value::Null));
    }

    #[test]
    fn verdicts_at_the_edges() {
        let spec = json!({ "low": 9.8, "high": 10.2, "min": 9.5, "max": 10.5 });
        for (v, want) in [(10.1, "in"), (10.3, "out"), (10.6, "critical"), (10.2, "in"), (9.8, "in"), (10.5, "out"), (9.5, "out"), (9.499999, "critical"), (0.0, "critical")] {
            assert_eq!(verdict(&spec, v), Some(want), "{v}");
        }
        assert_eq!((verdict(&json!({ "high": -1 }), -5.0), verdict(&json!({ "high": -1 }), 0.0)), (Some("in"), Some("out")));
        assert_eq!((verdict(&json!({ "target": 3 }), 9.0), verdict(&Value::Null, 9.0)), (None, None));
    }

    #[test]
    fn worst_of_the_last_readings_decides() {
        let r = |sample: i64, value: Value, verdict: Value, n: i64| json!({ "sample": sample, "value": value, "verdict": verdict, "try": n });
        let mut a = json!({ "note": "", "readings": [r(1, json!(10), json!("in"), 1), r(2, json!(10.4), json!("out"), 1), r(3, Value::Null, Value::Null, 1)] });
        let item = json!({ "type": "measure", "samples": 3, "help": "Again" });
        let m = measured(&item, &a, false);
        assert_eq!((&m["verdict"], &m["avg"], &m["min"], &m["max"], &m["skipped"], &m["step"]), (&json!("out"), &json!(10.2), &json!(10), &json!(10.4), &json!(1), &json!("seen")));
        assert!(answered(&item, &a) && flagged(&item, &a));
        a["seen"] = json!(1);
        assert_eq!(measured(&item, &a, false)["step"], "note");
        a["note"] = json!("n");
        assert_eq!(measured(&item, &a, false)["step"], "again");
        a["readings"].as_array_mut().unwrap().push(r(2, json!(10.1), json!("in"), 2));
        assert_eq!(measured(&item, &a, false)["step"], Value::Null);
        assert!(!flagged(&item, &a));
        let none = json!({ "readings": [r(1, Value::Null, Value::Null, 1)] });
        assert_eq!(measured(&item, &none, false)["verdict"], Value::Null);
    }

    #[test]
    fn hidden_questions_do_not_count_and_rules_ask_for_more() {
        let rule = |items: Value| json!([{ "when": { "op": "is", "options": ["n"] }, "need": { "note": true, "action": true }, "items": items }]);
        let third = choice(json!([]));
        let q = choice(rule(json!([choice(rule(json!([choice(rule(json!([third])))])))])));
        let v = |x: &str| json!({ "value": x, "note": "n", "actions": [7] });
        let d = |answers: Value| data(json!([{ "items": [q.clone()] }]), answers);
        let n = |answers: Value| view(&d(answers), &HashSet::from([7])).visible.len();
        assert_eq!((n(json!({})), n(json!({ "i1": v("y"), "i2": v("n") })), n(json!({ "i1": v("n"), "i2": v("n"), "i3": v("n") }))), (1, 1, 4));
        assert_eq!(result(&d(json!({ "i1": v("y"), "i2": v("y") }))), (1.0, 1.0, Some(100.0)));
        let bare = d(json!({ "i1": { "value": "n", "note": "n", "actions": [9] }, "i2": { "value": "y" } }));
        assert_eq!(view(&bare, &HashSet::from([7])).missing[0].1, "action");
        assert!(view(&bare, &HashSet::from([9])).missing.is_empty());
    }

    #[test]
    fn numbers_and_checks_fire_rules() {
        let on = |op: &str, a: f64, b: f64, v: f64| fires(&json!({ "type": "number" }), &json!({ "value": v }), &json!({ "op": op, "a": a, "b": b }));
        assert!(on("over", 5.0, 0.0, 5.1) && !on("over", 5.0, 0.0, 5.0) && on("under", 5.0, 0.0, 4.9) && !on("under", 5.0, 0.0, 5.0));
        assert!(on("between", 1.0, 5.0, 1.0) && on("between", 1.0, 5.0, 5.0) && !on("between", 1.0, 5.0, 5.01));
        let check = |value: Value, options: Value| fires(&json!({ "type": "check" }), &json!({ "value": value }), &json!({ "op": "is", "options": options }));
        assert!(check(json!(true), json!([])) && !check(Value::Null, json!([])) && check(Value::Null, json!(["off"])));
    }

    #[test]
    fn a_gate_holds_what_comes_after_it() {
        let q = json!([{ "gate": true, "items": [choice(json!([]))] }, { "items": [choice(json!([]))] }, { "items": [choice(json!([]))] }]);
        let locked = |answers: Value, passed: Value| {
            let mut d = data(q.clone(), answers);
            d["passed"] = passed;
            view(&d, &HashSet::new()).locked.len()
        };
        assert_eq!(locked(json!({}), json!({})), 2);
        assert_eq!(locked(json!({ "i1": { "value": "n" } }), json!({})), 2);
        assert_eq!(locked(json!({ "i1": { "value": "y" } }), json!({})), 0);
        assert_eq!(locked(json!({ "i1": { "value": "n" } }), json!({ "s1": { "why": "w" } })), 0);
    }
}
