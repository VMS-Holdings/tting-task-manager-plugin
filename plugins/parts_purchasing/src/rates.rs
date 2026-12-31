//! Exchange rates of the day from api.frankfurter.dev. Only the names of the currencies are sent.
use crate::books;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};
use std::io::Read;
use std::thread;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(6);
/// Decimals of a stored rate.
const DECIMALS: usize = 10;

/// The answer to one currency against the base, as it came.
pub type Get = fn(&str, &str) -> Result<String, String>;

fn net(from: &str, to: &str) -> Result<String, String> {
    let url = format!("https://api.frankfurter.dev/v1/latest?base={from}&symbols={to}");
    let reply = ureq::AgentBuilder::new()
        .timeout(WAIT)
        .build()
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?;
    let mut text = String::new();
    reply
        .into_reader()
        .take(64 * 1024)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    Ok(text)
}

/// What stands behind `"key":`, up to the next comma or brace.
fn behind<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let at = text.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = text[at..].trim_start().strip_prefix(':')?.trim_start();
    Some(rest[..rest.find([',', '}'])?].trim())
}

/// The rate in ten-billionths and its day. Read as text: a number of JSON would be rounded on the way.
pub fn read(answer: &str, to: &str) -> Option<(i64, String)> {
    let day = behind(answer, "date")?.trim_matches('"').to_string();
    day.parse::<chrono::NaiveDate>().ok()?;
    let rates = &answer[answer.find("\"rates\"")?..];
    let (whole, part) = behind(rates, to).map(|n| n.split_once('.').unwrap_or((n, "")))?;
    if whole.is_empty()
        || whole.len() > 8
        || !(whole.bytes().chain(part.bytes())).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let kept: String = part
        .chars()
        .chain("0000000000".chars())
        .take(DECIMALS)
        .collect();
    let up = i64::from(part.as_bytes().get(DECIMALS).is_some_and(|b| *b >= b'5'));
    let rate = format!("{whole}{kept}").parse::<i64>().ok()? + up;
    (rate > 0).then_some((rate, day))
}

fn table(app: &App, c: &Connection, id: &Value) -> Out<Value> {
    books::run(
        &app.env(),
        c,
        "compare",
        &json!({ "id": id, "charges": true, "picks": [], "cheapest": false }),
    )
}

pub fn fetch(app: &App, args: &Value) -> Rpc {
    fetch_with(app, args, net)
}

pub fn fetch_with(app: &App, args: &Value, get: Get) -> Rpc {
    let (id, again) = (&args["id"], args["again"] == true);
    let had = table(app, &app.db()?, id)?;
    let base = had["base"].as_str().unwrap_or_default().to_string();
    let name = |c: &str| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase());
    let rows = had["rates"].as_array().into_iter().flatten();
    let wanted: Vec<&str> = rows
        .filter(|r| r["by_hand"] != true && (again || r["rate"].is_null()))
        .filter_map(|r| r["currency"].as_str())
        .filter(|c| name(c) && *c != base)
        .collect();
    if wanted.is_empty() || !name(&base) {
        return Ok(json!({ "rates": had["rates"] }));
    }
    let found: Vec<(&str, i64, String)> = thread::scope(|scope| {
        let runs: Vec<_> = wanted
            .iter()
            .map(|c| (*c, scope.spawn(|| get(c, &base))))
            .collect();
        runs.into_iter()
            .filter_map(|(c, run)| {
                let answer = run
                    .join()
                    .unwrap_or_else(|_| Err("stopped".into()))
                    .inspect_err(|e| eprintln!("rates: {e}"))
                    .ok()?;
                read(&answer, &base).map(|(rate, day)| (c, rate, day))
            })
            .collect()
    });
    if found.is_empty() {
        return Err(user("error.rates"));
    }
    app.write(|c| {
        let now = if again { "WHERE by_hand = 0" } else { "WHERE 0" };
        for (currency, rate, day) in &found {
            // The person may have written one in the meantime: that one stays.
            c.execute(
                &format!(
                    "INSERT INTO rates (quote_request_id, currency, rate, date, by_hand) VALUES (?1, ?2, ?3, ?4, 0)
                     ON CONFLICT (quote_request_id, currency) DO UPDATE SET rate = excluded.rate, date = excluded.date {now}"
                ),
                (id.as_i64(), currency, rate, day),
            )?;
        }
        db::bump(c)?;
        Ok(json!({ "rates": table(app, c, id)?["rates"] }))
    })
}
