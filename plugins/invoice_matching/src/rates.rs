//! Exchange rates of the European Central Bank, over the internet. Only a day and two currencies are sent.
use crate::dates;
use crate::num::{self, Dec};
use crate::suppliers;
use crate::world;
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, lock, s, user};
use plugin_kit::serde_json::{Value, json};
use std::sync::Mutex;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);

type Get = fn(&str) -> Option<String>;
/// Tests put their own answer here.
pub static GET: Mutex<Get> = Mutex::new(fetch);

fn fetch(url: &str) -> Option<String> {
    ureq::AgentBuilder::new().timeout(WAIT).build().get(url).call().ok()?.into_string().ok()
}

/// The number after `"key":` as it is written. Reading it as a float would change it.
fn number(body: &str, key: &str) -> Option<Dec> {
    let rest = body.split_once(&format!("\"{key}\""))?.1.trim_start().strip_prefix(':')?.trim_start();
    let text: String = rest.chars().take_while(|c| c.is_ascii_digit() || ".eE+-".contains(*c)).collect();
    let (digits, power) = text.split_once(['e', 'E']).map_or((text.as_str(), 0), |(d, p)| (d, p.parse::<i32>().unwrap_or(99)));
    let scale = u32::try_from(power.checked_abs()?).ok().filter(|p| *p <= 20)?;
    let by = 10i128.checked_pow(scale)?;
    let d = Dec::of(digits)?;
    d.mul(if power < 0 { Dec::new(1, scale) } else { Dec::int(by) })
}

/// What one unit of `from` was in `into` on that day, and the day the rate is of.
fn on(day: &str, from: &str, into: &str) -> Out<(Dec, String)> {
    let failed = || user("error.rate_failed");
    let get = *lock(&GET);
    let body = get(&format!("https://api.frankfurter.dev/v1/{day}?base={from}&symbols={into}")).ok_or_else(failed)?;
    let rates = body.split_once("\"rates\"").ok_or_else(failed)?.1;
    let rate = number(rates, into).and_then(num::rate).ok_or_else(failed)?;
    let given = body.split_once("\"date\"").and_then(|(_, r)| r.split('"').nth(1)).filter(|d| dates::of(d).is_some()).ok_or_else(failed)?;
    Ok((rate, given.to_string()))
}

/// Waits for the internet, so never inside a transaction.
pub fn rate(app: &App, args: &Value) -> Rpc {
    let from = suppliers::currency(&s(args, "currency"))?;
    if from.is_empty() {
        return Err(user("error.currency"));
    }
    let today = dates::today();
    let day = dates::typed(&s(args, "date"), None)?.and_then(|d| dates::of(&d)).unwrap_or(today).min(today);
    let base = world::limits(&app.db()?)?.base;
    if from == base {
        return Ok(json!({ "rate": "1", "date": dates::iso(day) }));
    }
    let (rate, date) = on(&dates::iso(day), &from, &base)?;
    Ok(json!({ "rate": rate.to_string(), "date": date }))
}
