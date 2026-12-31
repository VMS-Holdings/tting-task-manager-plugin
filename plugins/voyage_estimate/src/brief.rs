//! What lists and searches need of a sheet, kept beside it.
use crate::calc::Calc;
use crate::val::{n, rows, text};
use plugin_kit::serde_json::{Value, json};

/// The names in the order they come, each once.
fn names<'a>(all: impl Iterator<Item = &'a Value>) -> String {
    let mut out: Vec<&str> = vec![];
    for t in all.map(text).filter(|t| !t.is_empty()) {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out.join(", ")
}

pub fn option(b: &Value, k: &Calc) -> Value {
    let cargo = rows(&b["cargo"]);
    let tc = &b["tc"];
    let is_tc = k.kind == "tc";
    let one = |own: String, other: &Value| if is_tc { text(other).to_string() } else { own };
    let account = one(names(cargo.iter().map(|c| &c["account"])), &tc["account"]);
    let load = one(names(cargo.iter().map(|c| &c["load"])), &tc["delivery"]);
    let discharge = one(names(cargo.iter().map(|c| &c["discharge"])), &tc["redelivery"]);
    let goods = if is_tc { String::new() } else { names(cargo.iter().map(|c| &c["name"])) };
    let all_ports = names(rows(&b["legs"]).iter().map(|l| &l["port"]));
    let vessel = text(&b["vessel"]["name"]);
    json!({
        "vessel": vessel, "vessel_id": b["vessel"]["id"], "account": account, "cargo": goods, "qty": k.qty, "unit": cargo.first().map_or("MT", |c| text(&c["unit"])), "load": load, "discharge": discharge,
        "daily": k.daily(), "hire": b["hire"], "profit": k.profit, "currency": b["currency"], "words": format!("{vessel} {account} {goods} {load} {discharge} {all_ports}").to_lowercase(),
    })
}

/// A row of a list: the columns, without what only the search needs.
pub fn row(brief: &Value, more: Value) -> Value {
    let mut v = brief.clone();
    if let Some(o) = v.as_object_mut() {
        o.remove("words");
        o.remove("vessel_id");
        o.remove("live");
        o.extend(more.as_object().cloned().unwrap_or_default());
    }
    v
}

/// Whether every word is in one of the texts.
pub fn fits(words: &str, texts: &str) -> bool {
    let texts = texts.to_lowercase();
    words.to_lowercase().split_whitespace().all(|w| texts.contains(w))
}

/// Sorts rows by a column; what is blank stays at the end either way.
pub fn sort(all: &mut [Value], key: impl Fn(&Value) -> Value, desc: bool) {
    all.sort_by(|a, b| {
        let (a, b) = (key(a), key(b));
        let blank = |v: &Value| v.is_null() || v == "";
        let turn = |o: std::cmp::Ordering| if desc { o.reverse() } else { o };
        match (blank(&a), blank(&b)) {
            (false, false) if a.is_number() => turn(n(&a).total_cmp(&n(&b))),
            (false, false) => turn(text(&a).to_lowercase().cmp(&text(&b).to_lowercase())),
            (x, y) => x.cmp(&y),
        }
    });
}

/// One page of a list: `offset` and `limit` of the arguments.
pub fn page(all: Vec<Value>, a: &Value, most: usize) -> Value {
    let offset = a["offset"].as_u64().unwrap_or(0) as usize;
    let limit = a["limit"].as_u64().map_or(most, |l| (l as usize).clamp(1, 500));
    let total = all.len();
    json!({ "rows": all.into_iter().skip(offset).take(limit).collect::<Vec<_>>(), "total": total, "more": offset + limit < total })
}
