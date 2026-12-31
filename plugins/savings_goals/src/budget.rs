//! What the Household budget plugin says about last month. It is only read: nothing is saved until the person takes it.
use crate::app::App;
use crate::rpc::Rpc;
use crate::{day, db};
use chrono::{Datelike, Duration, NaiveDate};
use serde_json::{Value, json};
use std::time::Duration as Wait;

const PLUGIN: &str = "household_budget";
const METHOD: &str = "household_budget_month_total";
/// The words the app refuses with, and what a process without an app says.
const NOT_THERE: [&str; 6] = ["is not running", "requires.plugins", "is not in range", "does not provide", "method not found", "not in the app"];
const KEY: &str = "budget";

fn last_month(today: NaiveDate) -> String {
    day::month_of(today - Duration::days(today.day().into()))
}

/// The sums as they came, when they are of this month and whole.
fn sums(v: &Value, month: &str) -> Option<Value> {
    let (income, expense) = (v["income"].as_i64()?, v["expense"].as_i64()?);
    (v["month"] == month).then(|| json!({ "month": month, "currency": v["currency"], "income": income, "expense": expense }))
}

/// What was left of last month, as an amount to save each month. Null when there is nothing to suggest.
/// `read_on` is there only when the plugin did not answer in time and an earlier answer stands in.
pub fn suggestion(app: &App) -> Rpc {
    let today = app.today();
    let month = last_month(today);
    let answer = app.host.plugin(PLUGIN, METHOD, json!({ "month": month }), Wait::from_secs(5));
    let c = app.db()?;
    let (seen, read_on) = match answer {
        Ok(v) => {
            let seen = sums(&v["result"], &month);
            db::put_setting(&c, KEY, &seen.as_ref().map_or(Value::Null, |x| json!({ "sums": x, "read_on": day::write(today) })))?;
            (seen, Value::Null)
        }
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => {
            db::put_setting(&c, KEY, &Value::Null)?;
            (None, Value::Null)
        }
        Err(e) => {
            eprintln!("{PLUGIN} not read: {e}");
            let kept = db::setting(&c, KEY)?;
            (sums(&kept["sums"], &month), kept["read_on"].clone())
        }
    };
    let Some(seen) = seen else { return Ok(Value::Null) };
    let (income, expense) = (seen["income"].as_i64().unwrap_or(0), seen["expense"].as_i64().unwrap_or(0));
    let amount = income - expense;
    // A month without any spending is one that was not written down.
    if seen["currency"] != app.book(&c)?.money.cur || expense <= 0 || !(1..=crate::amount::TOP).contains(&amount) {
        return Ok(Value::Null);
    }
    Ok(json!({ "month": month, "income": income, "expense": expense, "amount": amount, "read_on": read_on }))
}
