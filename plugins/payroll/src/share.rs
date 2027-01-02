//! What other plugins may ask for: what a month's pay came to, in one sum. Names, one person's pay and how many there are stay here.
use crate::app::App;
use crate::book::Book;
use crate::rpc::{Rpc, s, user};
use crate::{day, ledger};
use serde_json::{Value, json};

pub fn month_pay(app: &App, v: &Value) -> Rpc {
    let month = s(v, "month");
    day::last(&month).ok_or_else(|| user("bad.month"))?;
    let c = app.db()?;
    let (state, pay) = match ledger::find(&c, &month)?.filter(|l| !l.sample) {
        None => ("none", None),
        Some(l) if !l.closed() => ("open", None),
        Some(l) => {
            let sheet = ledger::sheet(&c, &Book::load(&c)?, &l)?;
            let paid: Vec<i64> = sheet.lines.iter().filter(|l| !l.staff.sample && l.pay != 0).map(|l| l.pay).collect();
            match paid[..] {
                [] => ("none", None),
                [_] => ("one_person", None),
                _ => ("closed", Some(paid.iter().sum::<i64>())),
            }
        }
    };
    Ok(json!({ "month": month, "currency": "KRW", "state": state, "pay": pay }))
}
