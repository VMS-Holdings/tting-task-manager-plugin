use crate::cx::Cx;
use crate::rpc::{Out, Rpc};
use crate::{chase, customers, day, db, draft, items, money, owed, prefs, sample};
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::collections::HashMap;

/// How much `now` is above `before`, in tenths of a percent. Nothing to compare with gives none.
pub fn change(now: i64, before: i64) -> Option<i64> {
    (before > 0).then(|| money::div((now as i128 - before as i128) * 1000, before as i128))
}

fn supply(cx: &Cx, from: NaiveDate, to: NaiveDate) -> Out<i64> {
    Ok(db::count(cx.c, "SELECT coalesce(sum(supply), 0) FROM sales WHERE date BETWEEN ?1 AND ?2", [day::write(from), day::write(to)])?)
}

/// What customers owe over all of them.
fn owing(books: &HashMap<i64, owed::Book>) -> Value {
    json!({
        "receivable": books.values().map(|b| b.balance.max(0)).sum::<i64>(),
        "prepaid": books.values().map(|b| (-b.balance).max(0)).sum::<i64>(),
        "overdue": books.values().map(owed::Book::overdue).sum::<i64>(),
        "overdue_customers": books.values().filter(|b| b.overdue() > 0).count(),
    })
}

fn empty(cx: &Cx) -> Out<bool> {
    Ok(db::count(cx.c, "SELECT EXISTS (SELECT 1 FROM customers) OR EXISTS (SELECT 1 FROM sales)", [])? == 0)
}

/// For the widget, which is always in sight: sums only, no names.
pub fn glance(cx: &Cx) -> Rpc {
    Ok(json!({
        "rev": db::rev(cx.c)?, "today": day::write(cx.today), "currency": cx.cur, "places": cx.places(), "empty": empty(cx)?, "sample": sample::now(cx)?["on"],
        "owing": owing(&owed::books(cx, None, None)?),
    }))
}

pub fn state(cx: &Cx) -> Rpc {
    let books = owed::books(cx, None, None)?;
    let first = day::first_of(cx.today);
    let (month, month_before) = (supply(cx, first, cx.today)?, supply(cx, day::months(first, -1), day::months(cx.today, -1))?);
    let paid = "SELECT coalesce(sum(CASE WHEN method <> 'adjust' THEN amount END), 0), coalesce(sum(CASE WHEN method = 'adjust' THEN amount END), 0)
                FROM payments WHERE date BETWEEN ?1 AND ?2";
    let (paid, adjusted): (i64, i64) = cx.c.query_row(paid, [day::write(first), day::write(cx.today)], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut top = owing(&books);
    (top["month"], top["month_before"], top["change"], top["paid"], top["adjusted"]) = (json!(month), json!(month_before), json!(change(month, month_before)), json!(paid), json!(adjusted));
    let newest = "SELECT id FROM drafts WHERE json_extract(made, '$.away') IS NULL ORDER BY id DESC LIMIT 1";
    let draft = match db::one(cx.c, newest, [], |r| r.get::<_, i64>(0))? {
        Some(id) => draft::get(cx, &json!({ "id": id }))?,
        None => Value::Null,
    };
    Ok(json!({
        "rev": db::rev(cx.c)?, "today": day::write(cx.today), "currency": cx.cur, "places": cx.places(), "currencies": money::CURRENCIES,
        "currency_open": prefs::currency_open(cx.c)?, "empty": empty(cx)?, "sample": sample::now(cx)?, "prefs": prefs::get(cx.c)?.json(), "top": top,
        "customers": customers::shown(cx, None, &books)?, "items": items::shown(cx)?, "draft": draft, "chase": chase::shown(cx)?,
    }))
}

pub fn rev(cx: &Cx) -> Rpc {
    Ok(json!({ "rev": db::rev(cx.c)?, "today": day::write(cx.today) }))
}
