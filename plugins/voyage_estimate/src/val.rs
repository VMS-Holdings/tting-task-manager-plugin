//! Reading and comparing the JSON a sheet is kept in.
use plugin_kit::serde_json::{Value, json};

/// Milliseconds of a day.
pub const DAY: f64 = 86_400_000.0;
static NONE: Value = Value::Null;

pub fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

pub fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

pub fn rows(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub fn find<'a>(list: &'a Value, id: &str) -> Option<&'a Value> {
    rows(list).iter().find(|r| r["id"] == id)
}

pub fn find_mut<'a>(list: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    list.as_array_mut()?.iter_mut().find(|r| r["id"] == id)
}

pub fn spot(list: &Value, id: &str) -> Option<usize> {
    rows(list).iter().position(|r| r["id"] == id)
}

pub fn list_mut<'a>(o: &'a mut Value, key: &str) -> &'a mut Vec<Value> {
    if !o[key].is_array() {
        o[key] = json!([]);
    }
    o[key].as_array_mut().expect("made above")
}

/// The value at a path of ids and names, or null.
pub fn at<'a>(body: &'a Value, path: &str) -> &'a Value {
    path.split('/').fold(body, |o, k| match o {
        Value::Array(_) => find(o, k).unwrap_or(&NONE),
        Value::Object(m) => m.get(k).unwrap_or(&NONE),
        _ => &NONE,
    })
}

/// The object that holds the last name of the path, and that name.
pub fn holder<'a, 'b>(body: &'a mut Value, path: &'b str) -> Option<(&'a mut Value, &'b str)> {
    let (dir, last) = path.rsplit_once('/').unwrap_or(("", path));
    let mut o = body;
    for k in dir.split('/').filter(|k| !k.is_empty()) {
        o = if o.is_array() { find_mut(o, k)? } else { o.get_mut(k)? };
    }
    Some((o, last))
}

/// Whether two values are the same to a person: 14 and 14.0, or nothing written down in two ways.
pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(_), Value::Number(_)) => {
            let (x, y) = (n(a), n(b));
            x == y || (x - y).abs() <= 1e-12 * x.abs().max(y.abs())
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.iter().all(|(k, v)| same(v, y.get(k).unwrap_or(&NONE))) && y.iter().all(|(k, v)| x.contains_key(k) || v.is_null()),
        _ => a == b,
    }
}

/// `1234567.8` with `digits` decimals as `1,234,567.80`, half away from zero.
pub fn money(x: f64, digits: usize) -> String {
    let m = 10f64.powi(digits as i32);
    let r = (x.abs() * m * (1.0 + f64::EPSILON)).round() / m;
    let s = format!("{r:.digits$}");
    let (whole, rest) = s.split_at(s.find('.').unwrap_or(s.len()));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{}{out}{rest}", if x < 0.0 && r > 0.0 { "-" } else { "" })
}
