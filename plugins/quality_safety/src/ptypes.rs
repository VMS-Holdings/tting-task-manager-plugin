//! What each kind of permit asks for until the person changes it in the settings.
use crate::store::Cx;
use plugin_kit::serde_json::{Value, json};

pub const KINDS: &[&str] = &["isolation", "confined", "hot", "high", "dig", "live"];

struct Kind {
    key: &'static str,
    /// Points where energy is cut off must be named.
    points: bool,
    extra: &'static [(&'static str, bool)],
    /// Minutes between two readings.
    every: Option<i64>,
    /// Hours.
    max: i64,
}

const TABLE: &[Kind] = &[
    Kind { key: "isolation", points: true, extra: &[], every: None, max: 12 },
    Kind { key: "confined", points: true, extra: &[("vent", false), ("watch", true), ("rescue", true)], every: Some(60), max: 8 },
    Kind { key: "hot", points: false, extra: &[("watch", true), ("work", false)], every: Some(60), max: 8 },
    Kind { key: "high", points: false, extra: &[("height", true), ("fall", true)], every: None, max: 12 },
    Kind { key: "dig", points: false, extra: &[("depth", true), ("wall", false)], every: Some(240), max: 12 },
    Kind { key: "live", points: false, extra: &[("volt", true), ("why", true)], every: None, max: 4 },
];

pub fn defaults(cx: &Cx) -> Value {
    let mut out = json!({});
    for k in TABLE {
        let key = |name: &str| format!("ptype.{}.{name}", k.key);
        let extra: Vec<Value> = k.extra.iter().map(|(name, must)| {
            let mut x = json!({ "key": name, "label": cx.t(&key(name), &[]), "must": must });
            if (k.key, *name) == ("hot", "work") {
                x["options"] = json!(cx.list("ptype.hot.works"));
            }
            x
        }).collect();
        out[k.key] = json!({ "point": if k.points { "must" } else { "may" }, "extra": extra, "checks": cx.list(&key("checks")),
            "reading": k.every.map(|every| json!({ "label": cx.t(&key("reading"), &[]), "every": every })), "test": cx.t(&key("test"), &[]), "max": k.max });
    }
    out
}
