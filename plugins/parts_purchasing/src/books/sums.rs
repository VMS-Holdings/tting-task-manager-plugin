//! What a quote or an order comes to. Both keep `currency, discount, discount_pct, packing, freight, extras` in the same columns.
use crate::books::cx::{Cx, Row};
use crate::books::fields::{self, Kind, Spec};
use crate::books::lines;
use crate::num;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};

pub const MONEY: &Spec = &[
    ("currency", Kind::Currency),
    ("discount", Kind::MaybeMoney),
    ("discount_pct", Kind::Pct),
    ("packing", Kind::Money),
    ("freight", Kind::Money),
    ("extras", Kind::Extras),
];

#[derive(Clone, Debug, Default)]
pub struct Sum {
    pub lines: i64,
    pub off: i64,
    pub total: i64,
}

/// What one line comes to.
pub fn line(row: &Row, currency: &str) -> Out<i64> {
    num::line(
        row.n("qty"),
        row.n("price"),
        row.o("discount"),
        row.o("discount_pct"),
        currency,
    )
    .ok_or_else(|| user("bad.too_big"))
}

pub fn add(amounts: impl IntoIterator<Item = i64>) -> Out<i64> {
    let all: i128 = amounts.into_iter().map(i128::from).sum();
    if all.abs() > num::MONEY_TOP {
        Err(user("bad.too_big"))
    } else {
        Ok(all as i64)
    }
}

/// The sum with what `head` adds and takes off.
pub fn sum(head: &Row, lines: i64) -> Out<Sum> {
    if head.o("discount").is_some() && head.o("discount_pct").is_some() {
        return Err(user("bad.two_discounts"));
    }
    let off = head
        .o("discount_pct")
        .map_or(head.n("discount"), |p| num::share(lines, p));
    if off > lines {
        return Err(user("bad.discount_over_total"));
    }
    let extras = head.j("extras");
    let extras = extras
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| x["amount"].as_i64().unwrap_or(0));
    let total = add([lines, head.n("packing"), head.n("freight"), -off]
        .into_iter()
        .chain(extras))?;
    if total < 0 {
        return Err(user("bad.total_minus"));
    }
    Ok(Sum { lines, off, total })
}

/// The rate to the base currency: 1 for itself, None when nobody gave one.
pub fn rate(currency: &str, base: &str, kept: Option<i64>) -> Option<i64> {
    if currency == base {
        Some(num::ONE)
    } else {
        kept.filter(|r| *r > 0)
    }
}

/// The `Sum` of the contract.
pub fn view(head: &Row, sum: &Sum, base: &str, kept: Option<i64>, day: Option<&str>) -> Value {
    let cur = head.s("currency");
    let rate = rate(cur, base, kept);
    let mut out = Value::Object(fields::view(MONEY, head));
    out["subtotal"] = num::money(sum.lines, cur);
    out["discount_amount"] = num::money(sum.off, cur);
    out["total"] = num::money(sum.total, cur);
    out["base"] = json!(base);
    out["total_base"] = json!(
        rate.and_then(|r| num::exchange(sum.total, cur, r, base))
            .map(|n| num::money(n, base))
    );
    out["rate"] = json!(rate.map(|r| num::text(r.into(), num::RATE)));
    out["rate_date"] = json!(day.filter(|_| cur != base));
    out
}

/// `totals`: the same sums before anything is saved. A line that cannot be counted says why and stays out.
pub fn preview(cx: &Cx, args: &Value) -> Rpc {
    let base = args["base"]
        .as_str()
        .map_or_else(|| cx.base(), |b| Ok(b.to_string()))?;
    let mut error = None;
    let mut told = |e: plugin_kit::rpc::Fault| error.get_or_insert(e.1).clone();
    let mut head = Row::default();
    if let Err(e) = fields::merge(cx, MONEY, &args["fields"], &mut head) {
        told(e);
    }
    for (key, _) in MONEY {
        head.0.entry(*key).or_insert(Value::Null);
    }
    if head.s("currency").is_empty() {
        head.put("currency", base.clone());
    }
    let currency = head.s("currency").to_string();
    let (mut rows, mut amounts) = (vec![], vec![]);
    for v in crate::books::cx::list(args, "lines") {
        let empty = v["price"].is_null() || v["price"] == "";
        let counted = if v["declined"].as_str().is_some_and(|d| !d.is_empty()) || empty {
            Ok(None)
        } else {
            one(cx, v, &currency).map(Some)
        };
        let (amount, why) = match counted {
            Ok(n) => (n, None),
            Err(e) => (None, Some(e.1)),
        };
        amounts.extend(amount);
        rows.push(json!({ "amount": amount.map(|n| num::money(n, &currency)), "error": why }));
    }
    let subtotal = add(amounts).unwrap_or_else(|e| {
        told(e);
        0
    });
    let all = sum(&head, subtotal).unwrap_or_else(|e| {
        told(e);
        Sum {
            lines: subtotal,
            off: 0,
            total: subtotal,
        }
    });
    let rate = fields::number(cx, "rate", &args["rate"], num::RATE, num::RATE_TOP).unwrap_or(None);
    let out = view(&head, &all, &base, rate, None);
    Ok(json!({ "lines": rows, "sum": out, "error": error }))
}

fn one(cx: &Cx, v: &Value, currency: &str) -> Out<i64> {
    let mut row = Row::default();
    row.put(
        "qty",
        fields::qty(cx, "qty", &v["qty"])?.ok_or_else(|| user("bad.qty"))?,
    );
    fields::merge(cx, lines::PRICED, v, &mut row)?;
    lines::check_price(&row)?;
    line(&row, currency)
}
