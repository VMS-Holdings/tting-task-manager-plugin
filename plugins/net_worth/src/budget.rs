//! What the Household budget plugin has written down for the days between two records. It is shown beside the parts and never added to them.
use crate::app::App;
use crate::changes::{Changes, Fact};
use crate::rpc::Out;
use crate::{day, db};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::time::Duration;

const PLUGIN: &str = "household_budget";
const METHOD: &str = "household_budget_period_total";
/// The words the app refuses with. Any other fault is a plugin that is there and did not answer.
const NOT_THERE: [&str; 5] = ["is not running", "requires.plugins", "is not in range", "does not provide", "method not found"];
const KEY: &str = "budget";
const PERIODS: usize = 12;

#[derive(Clone, Debug)]
pub struct Budget {
    pub from: String,
    pub to: String,
    pub income: i64,
    pub expense: i64,
    /// Set when this is an earlier answer.
    pub read_on: Option<String>,
}

impl Budget {
    pub fn left(&self) -> i64 {
        self.income - self.expense
    }

    pub fn json(&self) -> Value {
        json!({ "from": self.from, "to": self.to, "income": self.income, "expense": self.expense, "left": self.left(), "read_on": self.read_on })
    }

    pub fn fact(&self) -> Fact {
        Fact { kind: "budget", sum: Some(self.left()), rows: vec![], rates: vec![], n: 0, act: "", ids: vec![] }
    }
}

/// Balances written on a day already hold what was spent that day, so the first day is left out and the last one counts.
/// Periods next to each other then share no day and miss none.
fn days(ch: &Changes) -> (String, String) {
    (day::write(ch.a.date + chrono::Duration::days(1)), day::write(ch.b.date))
}

fn is_of(v: &Value, (from, to): &(String, String)) -> bool {
    v["from"] == *from && v["to"] == *to
}

fn made_up(ch: &Changes) -> bool {
    ch.rows.iter().any(|(i, _)| i.sample)
}

fn seen(answers: &[Value], ch: &Changes) -> Option<Budget> {
    let (from, to) = days(ch);
    let v = answers.iter().find(|v| is_of(v, &(from.clone(), to.clone())))?;
    let told = v["entries"].as_i64()? > 0 && v["currency"] == ch.b.rates.base && !made_up(ch);
    told.then_some(Budget { from, to, income: v["income"].as_i64()?, expense: v["expense"].as_i64()?, read_on: v["read_on"].as_str().map(String::from) })
}

fn answers(c: &Connection) -> Out<Vec<Value>> {
    Ok(db::setting(c, KEY)?.as_array().cloned().unwrap_or_default())
}

pub fn kept(c: &Connection, ch: &Changes) -> Out<Option<Budget>> {
    Ok(seen(&answers(c)?, ch))
}

pub fn read(app: &App, ch: &Changes) -> Out<Option<Budget>> {
    if made_up(ch) {
        return Ok(None);
    }
    let of = days(ch);
    let answer = app.host.plugin(PLUGIN, METHOD, json!({ "from": of.0, "to": of.1 }), Duration::from_secs(5));
    let whole = |v: &Value| is_of(v, &of) && ["income", "expense", "entries"].iter().all(|k| v[*k].is_i64()) && v["currency"].is_string();
    let answer = answer.map(|mut v| v["result"].take()).and_then(|v| if whole(&v) { Ok(v) } else { Err("not the sums of these days".into()) });

    let mut c = app.db()?;
    let tx = c.transaction()?;
    let was = answers(&tx)?;
    let mut now = was.clone();
    let fresh = answer.is_ok();
    match answer {
        Ok(v) => {
            now.retain(|x| !is_of(x, &of));
            now.push(json!({ "from": of.0, "to": of.1, "currency": v["currency"], "income": v["income"], "expense": v["expense"], "entries": v["entries"], "read_on": day::write(app.ctx().today) }));
            now.drain(..now.len().saturating_sub(PERIODS));
        }
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => now.clear(),
        Err(e) => eprintln!("{PLUGIN} not read: {e}"),
    }
    if now != was {
        db::put_setting(&tx, KEY, &json!(now))?;
        let sums = |of: &[Value]| seen(of, ch).map(|b| (b.income, b.expense));
        if sums(&now) != sums(&was) {
            db::bump(&tx)?;
        }
    }
    tx.commit()?;
    Ok(seen(&now, ch).map(|b| if fresh { Budget { read_on: None, ..b } } else { b }))
}
