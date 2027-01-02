//! What the tools give other plugins: a month's sales in one sum, and what each customer owed on a day. The sample stays here.
use crate::cx::Cx;
use crate::rpc::{Rpc, s, user};
use crate::{day, db, owed, sample};
use serde_json::{Value, json};
use std::collections::HashMap;

pub fn month_sales(cx: &Cx, args: &Value) -> Rpc {
    let month = s(args, "month");
    let first = day::read(&format!("{month}-01")).ok_or_else(|| user("bad.date"))?;
    let until = day::last_of(first).min(cx.today);
    let sql = format!("SELECT count(*), coalesce(sum(supply), 0) FROM sales WHERE date BETWEEN ?1 AND ?2 AND {} IS NOT TRUE", sample::GOING);
    let (count, supply): (i64, i64) = cx.c.query_row(&sql, [day::write(first), day::write(until)], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(json!({ "month": month, "currency": cx.cur, "until": day::write(until), "count": count, "supply": supply }))
}

pub fn receivables(cx: &Cx, args: &Value) -> Rpc {
    let on = day::read(&s(args, "day")).ok_or_else(|| user("bad.date"))?;
    let books = owed::books_on(cx, on)?;
    let names: HashMap<i64, String> = db::all(cx.c, "SELECT id, name FROM customers", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let mut owing: Vec<(&i64, &owed::Book)> = books.iter().filter(|(_, b)| b.balance != 0).collect();
    owing.sort_by_key(|(id, b)| (-b.balance, **id));
    let row = |(id, b): (&i64, &owed::Book)| json!({ "id": id.to_string(), "name": names.get(id), "balance": b.balance, "oldest": b.open().map(|d| &d.date).min() });
    Ok(json!({ "day": day::write(on), "currency": cx.cur, "rows": owing.into_iter().map(row).collect::<Vec<_>>() }))
}
