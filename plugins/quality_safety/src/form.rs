//! The shape of a checklist: pages, sections, questions with their rules. Everything that is saved goes through `check`.
use crate::store::{TEXT_MAX, fit, title};
use plugin_kit::rpc::{Out, s, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashSet;

const ITEMS_MAX: usize = 200;
const ASK_MAX: usize = 500;
const HELP_MAX: usize = 1000;
/// Questions shown by an answer, inside questions shown by an answer.
pub const DEPTH_MAX: usize = 3;
pub const TYPES: &[&str] = &["choice", "multi", "check", "text", "number", "slider", "date", "signature", "photo", "measure"];
pub const COLORS: &[&str] = &["green", "red", "blue", "yellow", "gray"];
/// The limits of a measurement from low to high, and the text that names each.
const LIMITS: [(&str, &str); 5] = [("min", "field.min"), ("low", "field.low"), ("target", "field.goal"), ("high", "field.high"), ("max", "field.max")];

/// A whole number without its `.0`, so that it reads the same everywhere.
pub fn num(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 { json!(v as i64) } else { json!(v) }
}

pub fn round(v: f64, places: i32) -> f64 {
    let by = 10f64.powi(places);
    (v * by).round() / by
}

fn array(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn invalid<T>() -> Out<T> {
    Err(user("error.invalid"))
}

/// A number, or nothing for an empty field.
fn number(v: &Value) -> Out<Option<f64>> {
    match v {
        Value::Null => Ok(None),
        Value::String(t) if t.trim().is_empty() => Ok(None),
        _ => v.as_f64().filter(|x| x.is_finite()).map(|x| Some(round(x, 6))).ok_or_else(|| user("error.number")),
    }
}

fn points(v: &Value) -> Out<Value> {
    let x = number(v)?.unwrap_or(0.0);
    if x.abs() > 100.0 || (round(x, 2) - x).abs() > 1e-9 { invalid() } else { Ok(num(x)) }
}

/// The field that does not fit: each limit has to lie between its neighbours, and a critical one needs the plain one beside it.
fn misplaced(spec: &[Option<f64>; 5]) -> Option<&'static str> {
    let [min, low, target, high, max] = *spec;
    let above = |a: Option<f64>, b: Option<f64>| a.zip(b).is_some_and(|(a, b)| a > b);
    let bad = [
        min.is_some() && (low.is_none() || above(min, low)),
        above(low, target),
        false,
        above(target, high) || above(low, high),
        max.is_some() && (high.is_none() || above(high, max)),
    ];
    bad.iter().position(|b| *b).map(|i| LIMITS[i].1)
}

struct Reader {
    /// Every id in what came in, so that a new one never takes the id of a question further down.
    taken: HashSet<String>,
    used: HashSet<String>,
    count: usize,
    spec: Option<Value>,
}

fn collect(v: &Value, out: &mut HashSet<String>) {
    match v {
        Value::Object(o) => {
            out.extend(o.get("id").and_then(Value::as_str).map(String::from));
            o.values().for_each(|x| collect(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| collect(x, out)),
        _ => {}
    }
}

impl Reader {
    fn id(&mut self, v: &Value, letter: char) -> String {
        let given = s(v, "id");
        let fine = (1..=40).contains(&given.len()) && given.chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c));
        if fine && self.used.insert(given.clone()) {
            return given;
        }
        let new = (1..).map(|n| format!("{letter}{n}")).find(|x| !self.taken.contains(x) && !self.used.contains(x)).unwrap_or_default();
        self.used.insert(new.clone());
        new
    }

    fn items(&mut self, v: &Value, depth: usize) -> Out<Vec<Value>> {
        array(v).map(|x| self.item(x, depth)).collect()
    }

    fn item(&mut self, v: &Value, depth: usize) -> Out<Value> {
        self.count += 1;
        if self.count > ITEMS_MAX {
            return Err(user("error.many"));
        }
        let id = self.id(v, 'i');
        let ask = fit(&s(v, "ask"), ASK_MAX)?;
        let kind = s(v, "type");
        if ask.is_empty() {
            return Err(user("error.required"));
        }
        if !TYPES.contains(&kind.as_str()) {
            return invalid();
        }
        let is = |k: &str| kind == k;
        let options = if is("choice") || is("multi") { options(&v["options"])? } else { vec![] };
        let range = if is("slider") { range(&v["range"])? } else { Value::Null };
        let spec = if is("measure") { self.spec(&v["spec"], &ask)? } else { Value::Null };
        let samples = v["samples"].as_i64().unwrap_or(1);
        if is("measure") && !(1..=50).contains(&samples) {
            return invalid();
        }
        let rules = self.rules(v, &kind, &options, depth)?;
        Ok(json!({ "id": id, "ask": ask, "type": kind, "must": v["must"] == true, "help": fit(&s(v, "help"), HELP_MAX)?, "options": options,
            "score": if is("check") { points(&v["score"])? } else { json!(0) }, "scored": is("slider") && v["scored"] == true, "range": range,
            "spec": spec, "samples": if is("measure") { samples } else { 1 }, "stock": is("text") && v["stock"] == true, "rules": rules }))
    }

    fn spec(&mut self, v: &Value, ask: &str) -> Out<Value> {
        let mut limits = [None; 5];
        let mut out = json!({ "unit": fit(&s(v, "unit"), 20)? });
        for (i, (key, _)) in LIMITS.iter().enumerate() {
            limits[i] = number(&v[key])?;
            out[key] = limits[i].map_or(Value::Null, num);
        }
        if let Some(field) = misplaced(&limits)
            && self.spec.is_none()
        {
            self.spec = Some(json!({ "ask": ask, "field": field }));
        }
        Ok(out)
    }

    fn rules(&mut self, v: &Value, kind: &str, options: &[Value], depth: usize) -> Out<Vec<Value>> {
        let picks = matches!(kind, "choice" | "multi" | "check");
        if !picks && !matches!(kind, "number" | "slider" | "measure") {
            return Ok(vec![]);
        }
        let mut out = vec![];
        for rule in array(&v["rules"]) {
            let w = &rule["when"];
            let op = s(w, "op");
            let when = if picks {
                let chosen: Vec<&str> = array(&w["options"]).filter_map(Value::as_str).filter(|x| kind == "check" || options.iter().any(|o| o["id"] == *x)).collect();
                if op != "is" || (chosen.is_empty() && kind != "check") {
                    return invalid();
                }
                json!({ "op": op, "options": chosen })
            } else {
                let (a, b) = (number(&w["a"])?, number(&w["b"])?);
                let fits = match op.as_str() {
                    "over" | "under" => a.is_some(),
                    "between" => a.zip(b).is_some_and(|(a, b)| a <= b),
                    _ => false,
                };
                if !fits {
                    return invalid();
                }
                json!({ "op": op, "a": a.map(num), "b": b.map(num) })
            };
            let need = json!({ "note": rule["need"]["note"] == true, "photo": rule["need"]["photo"] == true, "action": rule["need"]["action"] == true });
            if depth == DEPTH_MAX && array(&rule["items"]).next().is_some() {
                return invalid();
            }
            let items = self.items(&rule["items"], depth + 1)?;
            out.push(json!({ "when": when, "need": need, "items": items }));
        }
        Ok(out)
    }
}

fn options(v: &Value) -> Out<Vec<Value>> {
    let given: Vec<&Value> = array(v).collect();
    if !(2..=10).contains(&given.len()) {
        return invalid();
    }
    let taken: Vec<&str> = given.iter().filter_map(|o| o["id"].as_str()).collect();
    let mut out: Vec<Value> = vec![];
    for o in &given {
        let mut id = s(o, "id");
        if id.is_empty() || out.iter().any(|x| x["id"] == id.as_str()) {
            id = (1..).map(|n| format!("o{n}")).find(|x| !taken.contains(&x.as_str()) && !out.iter().any(|y| y["id"] == x.as_str())).unwrap_or_default();
        }
        let color = o["color"].as_str().filter(|c| COLORS.contains(c)).unwrap_or("gray");
        out.push(json!({ "id": id, "text": title(o, "text")?, "score": points(&o["score"])?, "color": color, "flag": o["flag"] == true, "na": o["na"] == true }));
    }
    Ok(out)
}

fn range(v: &Value) -> Out<Value> {
    let (min, max, step) = (number(&v["min"])?.unwrap_or(0.0), number(&v["max"])?.unwrap_or(10.0), number(&v["step"])?.unwrap_or(1.0));
    if min >= max || step <= 0.0 { invalid() } else { Ok(json!({ "min": num(min), "max": num(max), "step": num(step) })) }
}

/// The checklist with every field in place, or what is wrong with a measurement: the `vars` of `block.spec`.
pub fn check(v: &Value) -> Out<Result<Value, Value>> {
    let mut r = Reader { taken: HashSet::new(), used: HashSet::new(), count: 0, spec: None };
    collect(v, &mut r.taken);
    let cover = r.items(&v["cover"], 0)?;
    let on_cover = r.count;
    let mut pages = vec![];
    for p in array(&v["pages"]) {
        let id = r.id(p, 'p');
        let mut sections = vec![];
        for x in array(&p["sections"]) {
            let id = r.id(x, 's');
            sections.push(json!({ "id": id, "title": fit(&s(x, "title"), 200)?, "gate": x["gate"] == true, "items": r.items(&x["items"], 0)? }));
        }
        pages.push(json!({ "id": id, "title": fit(&s(p, "title"), 200)?, "sections": sections }));
    }
    if r.count == on_cover {
        return Err(user("error.required"));
    }
    if let Some(bad) = r.spec {
        return Ok(Err(bad));
    }
    Ok(Ok(json!({ "description": fit(&s(v, "description"), TEXT_MAX)?, "approval": v["approval"] == true, "cover": cover, "pages": pages })))
}

pub fn sections(form: &Value) -> impl Iterator<Item = &Value> {
    array(&form["pages"]).flat_map(|p| array(&p["sections"]))
}

/// Questions of the pages, without the first page and without those that an answer brings up.
pub fn size(form: &Value) -> usize {
    sections(form).map(|x| array(&x["items"]).count()).sum()
}

fn within<'a>(items: &'a Value, id: &str) -> Option<&'a Value> {
    array(items).find_map(|i| if i["id"] == id { Some(i) } else { array(&i["rules"]).find_map(|r| within(&r["items"], id)) })
}

/// A question anywhere in the checklist.
pub fn find<'a>(form: &'a Value, id: &str) -> Option<&'a Value> {
    within(&form["cover"], id).or_else(|| sections(form).find_map(|x| within(&x["items"], id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(item: Value) -> Value {
        json!({ "pages": [{ "title": "P", "sections": [{ "title": "", "items": [item] }] }] })
    }

    fn spec(min: Value, low: Value, target: Value, high: Value, max: Value) -> Result<(), String> {
        let v = json!({ "ask": "D", "type": "measure", "samples": 5, "spec": { "min": min, "low": low, "target": target, "high": high, "max": max } });
        check(&one(v)).unwrap().map(|_| ()).map_err(|e| e["field"].as_str().unwrap().to_string())
    }

    #[test]
    fn limits_stand_in_order() {
        let (n, bad) = (Value::Null, |f: &str| Err(f.to_string()));
        assert_eq!(spec(json!(9.5), json!(9.8), json!(10), json!(10.2), json!(10.5)), Ok(()));
        assert_eq!(spec(json!(9.8), json!(9.8), json!(9.8), json!(9.8), json!(9.8)), Ok(()));
        assert_eq!(spec(n.clone(), n.clone(), n.clone(), json!(-1), n.clone()), Ok(()));
        assert_eq!(spec(json!(9.9), json!(9.8), json!(10), json!(10.2), n.clone()), bad("field.min"));
        assert_eq!(spec(n.clone(), json!(10.1), json!(10), json!(10.2), n.clone()), bad("field.low"));
        assert_eq!(spec(n.clone(), json!(3), n.clone(), json!(2), n.clone()), bad("field.high"));
        assert_eq!(spec(n.clone(), n.clone(), json!(10), json!(9), n.clone()), bad("field.high"));
        assert_eq!(spec(json!(1), n.clone(), n.clone(), n.clone(), n.clone()), bad("field.min"));
        assert_eq!(spec(n.clone(), json!(1), n.clone(), n.clone(), json!(5)), bad("field.max"));
    }

    #[test]
    fn keeps_ids_and_gives_new_ones() {
        let text = |id: Value| json!({ "id": id, "ask": "Q", "type": "text" });
        let v = json!({ "pages": [{ "sections": [{ "items": [text(Value::Null), text(json!("i1")), text(json!("i1")), text(json!("a b"))] }] }] });
        let f = check(&v).unwrap().unwrap();
        let ids: Vec<&str> = f["pages"][0]["sections"][0]["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["i2", "i1", "i3", "i4"]);
    }

    #[test]
    fn holds_the_bounds() {
        let err = |v: Value| check(&v).unwrap_err().1;
        assert_eq!(err(json!({ "cover": [{ "ask": "Q", "type": "text" }], "pages": [] })), "error.required");
        assert_eq!(err(one(json!({ "ask": " ", "type": "text" }))), "error.required");
        let many = |n: usize| json!({ "pages": [{ "sections": [{ "items": vec![json!({ "ask": "Q", "type": "text" }); n] }] }] });
        assert_eq!(size(&check(&many(200)).unwrap().unwrap()), 200);
        assert_eq!(err(many(201)), "error.many");
        let choice = |n: usize, score: f64| one(json!({ "ask": "Q", "type": "choice", "options": vec![json!({ "text": "A", "score": score }); n] }));
        for bad in [choice(1, 0.0), choice(11, 0.0), choice(2, 100.5), choice(2, 0.125)] {
            assert_eq!(err(bad), "error.invalid");
        }
        assert!(check(&choice(10, -99.25)).unwrap().is_ok());
        let deep = |n: usize| {
            let inner = |x: Value| json!({ "ask": "Q", "type": "number", "rules": [{ "when": { "op": "over", "a": 1 }, "need": {}, "items": [x] }] });
            one((0..n).fold(json!({ "ask": "Q", "type": "number" }), |x, _| inner(x)))
        };
        assert!(check(&deep(3)).unwrap().is_ok());
        assert_eq!(err(deep(4)), "error.invalid");
    }
}
