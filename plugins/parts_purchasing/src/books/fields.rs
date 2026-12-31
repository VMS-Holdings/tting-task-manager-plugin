//! The columns people fill in: how each is read, checked and shown. Tables name their columns like the contract names its fields.
use crate::books::clock;
use crate::books::cx::{Cx, Row, fault, opt_id};
use crate::num;
use plugin_kit::rpc::{Fault, Out, user};
use plugin_kit::serde_json::{Map, Value, json};

pub enum Kind {
    /// The most characters.
    Text(usize),
    /// A text that may not be empty.
    Name(usize),
    Day,
    /// A day that has to be there: today without one.
    MustDay,
    /// The set of the locale file and its codes. The first is taken for an empty one, "" when that is allowed.
    Code(&'static str, &'static [&'static str]),
    Currency,
    /// More than 0.
    Qty,
    /// 0 or more, or empty.
    MaybeQty,
    Price,
    MaybePrice,
    /// A price taken off each unit.
    Off,
    Money,
    MaybeMoney,
    Pct,
    Rate,
    /// Days, 0 to the most.
    Days(i64),
    Flag,
    /// Further costs with a name each.
    Extras,
    /// An address of the web.
    Url,
}
use Kind::*;

pub type Spec = [(&'static str, Kind)];

pub const NUMBER_KINDS: &[&str] = &["own", "vendor", "impa", "issa", "maker", "barcode"];
pub const CLASSES: &[&str] = &["", "equipment", "spare", "consumable", "service"];
pub const DECLINES: &[&str] = &[
    "",
    "no_stock",
    "not_sold",
    "other_line",
    "unclear_spec",
    "not_in_area",
    "discontinued",
    "other",
];
pub const QUALITIES: &[&str] = &[
    "unknown",
    "genuine",
    "oem",
    "compatible",
    "brand_asked",
    "brand_other",
    "mixed",
];
pub const TERMS: &[&str] = &[
    "", "EXW", "CIP", "FCA", "CPT", "DPU", "DAP", "DDP", "FAS", "FOB", "CFR", "CIF",
];
pub const UNITS: &[&str] = &[
    "PCE", "EA", "SET", "BX", "KGM", "LTR", "MTR", "PR", "DZN", "CA", "DR", "BG", "BO", "CT", "PA",
    "SA", "ST", "CL", "NRL", "TNE", "LOT",
];
pub const CURRENCIES: &[&str] = &[
    "KRW", "USD", "EUR", "JPY", "CNY", "SGD", "GBP", "NOK", "DKK", "SEK", "AUD", "CAD", "CHF",
    "HKD", "THB",
];

pub const ITEM: &Spec = &[
    ("number", Text(80)),
    ("number_kind", Code("number_kind", NUMBER_KINDS)),
    ("name", Name(512)),
    ("spec", Text(500)),
    ("maker", Text(120)),
    ("gear", Text(120)),
    ("model", Text(120)),
    ("serial", Text(120)),
    ("unit", Name(10)),
    ("qty", Qty),
    ("memo", Text(1000)),
    ("hazard", Flag),
];

const EXTRAS_TOP: usize = 20;

fn label(cx: &Cx, key: &str) -> String {
    cx.t(&format!("field.{key}"))
}

fn wrong(cx: &Cx, why: &str, key: &str) -> Fault {
    fault(why, json!({ "field": label(cx, key) }))
}

pub fn text(cx: &Cx, key: &str, v: &Value, top: usize) -> Out<String> {
    let s = match v {
        Value::Number(n) => n.to_string(),
        v => v.as_str().unwrap_or_default().trim().to_string(),
    };
    if s.chars().count() > top {
        return Err(fault(
            "bad.long",
            json!({ "field": label(cx, key), "n": top }),
        ));
    }
    Ok(s)
}

pub fn day(cx: &Cx, key: &str, v: &Value) -> Out<Option<String>> {
    match v.as_str().map(str::trim) {
        None | Some("") => Ok(None),
        Some(s) => clock::day(s)
            .map(|d| Some(d.to_string()))
            .ok_or_else(|| wrong(cx, "bad.day", key)),
    }
}

pub fn code(cx: &Cx, key: &str, v: &Value, codes: &[&str]) -> Out<String> {
    match v.as_str().map(str::trim) {
        None | Some("") => Ok(codes[0].into()),
        Some(s) if codes.contains(&s) => Ok(s.into()),
        _ => Err(wrong(cx, "bad.choice", key)),
    }
}

pub fn currency(cx: &Cx, key: &str, v: &Value) -> Out<String> {
    let s = v.as_str().unwrap_or_default().trim().to_uppercase();
    if s.is_empty() || s.len() == 3 && s.bytes().all(|b| b.is_ascii_uppercase()) {
        Ok(s)
    } else {
        Err(wrong(cx, "bad.currency", key))
    }
}

/// A number of `places` decimals from 0 to `top`. None when empty.
pub fn number(cx: &Cx, key: &str, v: &Value, places: u32, top: i64) -> Out<Option<i64>> {
    if v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) {
        return Ok(None);
    }
    let n = num::read(v, places).ok_or_else(|| {
        if places == 0 {
            wrong(cx, "bad.whole", key)
        } else {
            fault(
                "bad.number",
                json!({ "field": label(cx, key), "n": places }),
            )
        }
    })?;
    if n < 0 {
        return Err(wrong(cx, "bad.minus", key));
    }
    if n > top {
        return Err(fault(
            "bad.top",
            json!({ "field": label(cx, key), "n": num::text(top.into(), places) }),
        ));
    }
    Ok(Some(n))
}

pub fn qty(cx: &Cx, key: &str, v: &Value) -> Out<Option<i64>> {
    number(cx, key, v, num::QTY, num::QTY_TOP)
}

fn extras(cx: &Cx, v: &Value, currency: &str) -> Out<Value> {
    let all = v.as_array().map_or(&[][..], Vec::as_slice);
    if all.len() > EXTRAS_TOP {
        return Err(fault("bad.many", json!({ "n": EXTRAS_TOP })));
    }
    let mut out = vec![];
    for x in all {
        let name = text(cx, "extras", &x["name"], 120)?;
        let amount = &x["amount"];
        let empty = amount.is_null() || amount.as_str().is_some_and(|s| s.trim().is_empty());
        if empty && name.is_empty() {
            continue;
        }
        let places = num::digits(currency);
        let n = if empty {
            Some(0)
        } else {
            num::read(amount, places)
        };
        let n = n.filter(|n| i128::from(n.abs()) <= num::MONEY_TOP);
        out.push(
            json!({ "name": name, "amount": n.ok_or_else(|| wrong(cx, "bad.amount", "extras"))? }),
        );
    }
    Ok(json!(Value::Array(out).to_string()))
}

fn read(cx: &Cx, key: &str, kind: &Kind, v: &Value, currency_of: &str) -> Out<Value> {
    let money = || number(cx, key, v, num::digits(currency_of), num::MONEY_TOP as i64);
    Ok(match kind {
        Text(top) => json!(text(cx, key, v, *top)?),
        Name(top) => {
            let s = text(cx, key, v, *top)?;
            if s.is_empty() {
                return Err(if key == "name" {
                    user("bad.name")
                } else {
                    wrong(cx, "bad.empty", key)
                });
            }
            json!(s)
        }
        Url => {
            let s = text(cx, key, v, 1000)?;
            if !s.is_empty() && !s.starts_with("https://") && !s.starts_with("http://") {
                return Err(user("bad.url"));
            }
            json!(s)
        }
        Day => json!(day(cx, key, v)?),
        MustDay => json!(day(cx, key, v)?.unwrap_or_else(|| cx.day.clone())),
        Code(_, codes) => json!(code(cx, key, v, codes)?),
        Currency => json!(currency(cx, key, v)?),
        Qty => match qty(cx, key, v)? {
            Some(n) if n > 0 => json!(n),
            _ => return Err(user("bad.qty")),
        },
        MaybeQty => json!(qty(cx, key, v)?),
        Price => json!(number(cx, key, v, num::PRICE, num::PRICE_TOP)?.unwrap_or(0)),
        MaybePrice | Off => json!(number(cx, key, v, num::PRICE, num::PRICE_TOP)?),
        Money => json!(money()?.unwrap_or(0)),
        MaybeMoney => json!(money()?),
        Pct => json!(number(cx, key, v, num::PCT, num::PCT_TOP)?),
        Rate => json!(number(cx, key, v, num::RATE, num::RATE_TOP)?.filter(|n| *n > 0)),
        Days(top) => json!(number(cx, key, v, 0, *top)?),
        Flag => json!(i64::from(v.as_bool().unwrap_or(v.as_i64() == Some(1)))),
        Extras => extras(cx, v, currency_of)?,
    })
}

fn extras_shown(row: &Row) -> Value {
    let cur = row.s("currency");
    row.j("extras").as_array().map_or(json!([]), |all| {
        all.iter().map(|x| json!({ "name": x["name"], "amount": num::money(x["amount"].as_i64().unwrap_or(0), cur) })).collect()
    })
}

/// One column as the contract writes it.
pub fn shown(kind: &Kind, key: &str, row: &Row) -> Value {
    let with = |places: u32| {
        row.o(key)
            .map_or(Value::Null, |n| json!(num::text(n.into(), places)))
    };
    match kind {
        Qty | MaybeQty => row.o(key).map_or(Value::Null, num::qty),
        Price | MaybePrice | Off => with(num::PRICE),
        Pct => with(num::PCT),
        Rate => with(num::RATE),
        Money | MaybeMoney => with(num::digits(row.s("currency"))),
        Flag => json!(row.on(key)),
        Extras => extras_shown(row),
        _ => row.v(key),
    }
}

pub fn view(spec: &Spec, row: &Row) -> Map<String, Value> {
    spec.iter()
        .map(|(key, kind)| (key.to_string(), shown(kind, key, row)))
        .collect()
}

/// Puts the given fields into `row`. What is not given stays, and what is new gets its first value.
pub fn merge(cx: &Cx, spec: &Spec, fields: &Value, row: &mut Row) -> Out<()> {
    let before = row.clone();
    for (key, kind) in spec {
        // An amount is kept in the smallest unit of its currency, so it is read again when that changes.
        let moved = matches!(kind, Money | MaybeMoney | Extras)
            && before.0.contains_key(*key)
            && before.s("currency") != row.s("currency");
        let given = match fields.get(*key) {
            Some(v) => v.clone(),
            None if moved => shown(kind, key, &before),
            None if row.0.contains_key(*key) => continue,
            None => Value::Null,
        };
        let v = read(cx, key, kind, &given, row.s("currency"))?;
        row.0.insert(key.to_string(), v);
    }
    Ok(())
}

/// A value for people, in the window that asks which of two to keep.
fn words(cx: &Cx, kind: &Kind, key: &str, row: &Row) -> String {
    let v = shown(kind, key, row);
    match kind {
        Code(set, _) if !row.s(key).is_empty() && *set != "terms" => {
            cx.t(&format!("enum.{set}.{}", row.s(key)))
        }
        Flag => cx.t(if row.on(key) { "field.yes" } else { "field.no" }),
        Pct if !v.is_null() => format!("{}%", v.as_str().unwrap_or_default()),
        Extras => {
            let all = v.as_array().cloned().unwrap_or_default();
            all.iter()
                .map(|x| {
                    format!(
                        "{} {}",
                        x["name"].as_str().unwrap_or(""),
                        x["amount"].as_str().unwrap_or("")
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        }
        _ => v.as_str().map_or_else(
            || {
                if v.is_null() {
                    String::new()
                } else {
                    v.to_string()
                }
            },
            String::from,
        ),
    }
}

/// The fields in which two versions of a row differ, for `conflict`.
pub fn differences(cx: &Cx, spec: &Spec, now: &Row, mine: &Row) -> Vec<Value> {
    let differ = spec.iter().filter(|(key, _)| now.v(key) != mine.v(key));
    differ
        .map(|(key, kind)| {
            json!({ "field": key, "label": format!("field.{key}"), "now": words(cx, kind, key, now), "mine": words(cx, kind, key, mine) })
        })
        .collect()
}

pub fn differ(field: &str, now: String, mine: String) -> Option<Value> {
    (now != mine).then(
        || json!({ "field": field, "label": format!("field.{field}"), "now": now, "mine": mine }),
    )
}

/// What a save finds.
pub enum Found {
    New,
    Here(Row),
    /// The answer instead of a saved document.
    Stop(Value),
}

/// Looks for the row a save is meant for. Without a version nobody has seen the row before: one that is gone is made anew.
pub fn find(cx: &Cx, table: &str, args: &Value, may_edit: impl Fn(&Row) -> bool) -> Out<Found> {
    let Some(id) = opt_id(args, "id") else {
        return Ok(Found::New);
    };
    Ok(match cx.row(table, id)? {
        None if args["ver"].is_null() => Found::New,
        None => Found::Stop(json!({ "gone": true })),
        Some(row) if !may_edit(&row) => {
            Found::Stop(json!({ "locked": { "state": row.v("state") } }))
        }
        Some(row) => Found::Here(row),
    })
}

/// `{ conflict }` when the row was changed since it was read and `rows` tells in what.
pub fn conflict(args: &Value, now: &Row, rows: Vec<Value>) -> Option<Value> {
    let seen = args["ver"].as_i64()?;
    (seen != now.n("ver") && !rows.is_empty())
        .then(|| json!({ "conflict": { "ver": now.v("ver"), "rows": rows } }))
}

/// The ship must not leave before it comes.
pub fn check_stay(row: &Row) -> Out<()> {
    match (row.d("eta"), row.d("etd")) {
        (Some(eta), Some(etd)) if etd < eta => Err(user("bad.stay")),
        _ => Ok(()),
    }
}
