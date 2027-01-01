//! What other plugins may ask for. The sample is left out, and so are the names of people.
use crate::book::Book;
use crate::dates;
use plugin_kit::rpc::{Rpc, s};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{done, tell};
use std::collections::BTreeMap;

const MOST: usize = 500;

pub fn due(book: &Book, args: &Value) -> Rpc {
    let (from, to) = (s(args, "from"), s(args, "to"));
    if dates::day(&from).is_none() || dates::day(&to).is_none() || from > to {
        return Err(tell(
            "`from` and `to` must be days as YYYY-MM-DD, `from` not after `to`",
        ));
    }
    let mut found: Vec<_> = book
        .requests
        .iter()
        .filter(|r| {
            r.state != "solved"
                && !r.sample
                && (from.as_str()..=to.as_str()).contains(&r.due.as_str())
        })
        .collect();
    found.sort_by(|a, b| (&a.due, a.id).cmp(&(&b.due, b.id)));
    let more = found.len() > MOST;
    let dates: Vec<Value> = found.iter().take(MOST).filter_map(|r| Some(json!({ "id": format!("request_due:{}", r.id), "kind": "request_due", "date": r.due, "title": book.card(r.card)?.shop }))).collect();
    done(
        format!("{} due dates.", dates.len()),
        json!({ "dates": dates, "more": more }),
    )
}

pub fn month(book: &Book, args: &Value) -> Rpc {
    let month = s(args, "month");
    if month.len() != 7 || dates::day(&format!("{month}-01")).is_none() {
        return Err(tell("`month` must be YYYY-MM"));
    }
    let mut sums: BTreeMap<(i64, &str), (i64, usize)> = BTreeMap::new();
    for card in book
        .cards
        .iter()
        .filter(|c| c.place == "list" && !c.sample && c.day.starts_with(&month))
    {
        for line in card.splits.iter().filter(|l| l.state == "settled") {
            if let Some(project) = line.project {
                let sum = sums.entry((project, &card.currency)).or_default();
                sum.0 += line.amount;
                sum.1 += 1;
            }
        }
    }
    let rows: Vec<Value> = sums
        .into_iter()
        .filter_map(|((id, currency), (amount, count))| {
            let p = book.project(Some(id))?;
            Some(json!({ "id": p.id, "name": p.name, "number": p.number, "currency": currency, "amount": amount, "count": count }))
        })
        .collect();
    done(format!("{} sums.", rows.len()), json!({ "projects": rows }))
}
