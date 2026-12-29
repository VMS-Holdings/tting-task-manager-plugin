//! An item can change while a person has it open. What they did not touch follows the change; what both changed is theirs to settle.
use crate::items::Item;
use crate::rpc::s;
use serde_json::{Map, Value, json};

const TEXTS: [&str; 3] = ["name", "place", "memo"];
/// Counted together: they mean nothing apart when the way of counting changes.
const VALUES: [&str; 6] = ["amount", "qty", "avg", "price", "cost", "value"];
const DATED: [&str; 2] = ["rate", "end_date"];

/// The item as the boxes of the panel show it.
pub fn shown(i: &Item, lang: &str) -> Value {
    json!({ "name": i.name, "place": i.place, "memo": i.memo, "mode": i.mode(), "boxes": i.boxes(lang) })
}

pub struct Merged {
    pub item: Value,
    /// The boxes the person and someone else both changed, with what they say now. `mode` stands for all the values.
    pub clash: Map<String, Value>,
}

/// `mine`: the boxes as the person left them. `base`: as they were when shown. `now`: as they are.
pub fn merge(mine: &Value, base: &Value, now: &Value) -> Merged {
    let mut item = mine.clone();
    let mut clash = Map::new();
    let mut pick = |out: &mut Value, m: &Value, b: &Value, n: &Value, k: &str| {
        let (mine, base, theirs) = (s(m, k), s(b, k), s(n, k));
        if mine == base {
            out[k] = n[k].clone();
        } else if theirs != base && theirs != mine {
            clash.insert(k.into(), n[k].clone());
        }
    };
    TEXTS.iter().for_each(|k| pick(&mut item, mine, base, now, k));
    let boxes = |v: &Value| v["boxes"].clone();
    let (m, b, n) = (boxes(mine), boxes(base), boxes(now));
    let mode = |v: &Value| s(v, "mode");
    let differs = |x: &Value, y: &Value| VALUES.iter().any(|k| s(x, k) != s(y, k));
    DATED.iter().for_each(|k| pick(&mut item["boxes"], &m, &b, &n, k));
    if mode(mine) == mode(base) && mode(base) == mode(now) {
        VALUES.iter().for_each(|k| pick(&mut item["boxes"], &m, &b, &n, k));
    } else if mode(mine) == mode(base) && !differs(&m, &b) {
        item["mode"] = now["mode"].clone();
        VALUES.iter().for_each(|k| item["boxes"][*k] = n[*k].clone());
    } else if mode(now) != mode(base) || differs(&n, &b) {
        clash.insert("mode".into(), now["mode"].clone());
    }
    Merged { item, clash }
}
