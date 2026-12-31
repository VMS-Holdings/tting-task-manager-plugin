//! A made-up project to look around in: it ends with a difference that two lines explain.
use crate::bank;
use crate::project;
use crate::spend;
use crate::store::{self, Spending, tr};
use crate::undo::new_id;
use chrono::{Datelike, NaiveDate};
use plugin_kit::Env;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};

const GRANT: [i64; 3] = [12_500_000, 7_500_000, 5_000_000];
const BUDGETS: [[i64; 3]; 5] = [[5_000_000, 3_000_000, 2_000_000], [3_000_000, 2_000_000, 1_000_000], [2_000_000, 1_000_000, 1_000_000], [1_500_000, 1_000_000, 500_000], [1_000_000, 500_000, 500_000]];

enum What {
    In(&'static str, &'static str, i64),
    /// Its place among `sample.spendings`, its category and its funds.
    Spent(usize, usize, [i64; 3]),
    /// Left for the person to sort.
    Open(&'static str, i64),
}
use What::{In, Open, Spent};

const LINES: [(&str, What); 15] = [
    ("04-01", In("own", "own_in", 5_000_000)),
    ("04-03", In("grant", "grant_1", 12_500_000)),
    ("04-03", In("grant", "grant_2", 7_500_000)),
    ("04-10", Spent(0, 0, [1_500_000, 900_000, 600_000])),
    ("04-15", Spent(1, 1, [1_400_000, 900_000, 500_000])),
    ("05-02", Spent(2, 2, [1_800_000, 900_000, 900_000])),
    ("05-20", Spent(3, 3, [1_300_000, 800_000, 400_000])),
    ("06-12", Spent(4, 0, [1_500_000, 900_000, 600_000])),
    ("06-20", In("interest", "interest", 6_210)),
    ("07-03", Spent(5, 1, [1_500_000, 1_000_000, 400_000])),
    ("07-10", Open("refund", 82_800)),
    ("08-28", Spent(6, 0, [1_700_000, 1_000_000, 700_000])),
    ("09-10", Open("banner", -30_000)),
    ("09-15", Spent(7, 4, [900_000, 400_000, 500_000])),
    ("09-20", In("interest", "interest", 6_220)),
];

/// The project is over by the time it is looked at.
pub fn year(today: NaiveDate) -> i32 {
    if today.month() >= 10 { today.year() } else { today.year() - 1 }
}

pub fn load(c: &Connection, env: &Env, _: &Value) -> Rpc {
    if let Some(id) = db::one(c, "SELECT id FROM projects WHERE sample = 1 ORDER BY id LIMIT 1", [], |r| r.get::<_, i64>(0))? {
        return Ok(json!({ "ok": true, "project": id }));
    }
    let t = |key: &str| tr(env, &format!("sample.{key}"), &[]);
    let words = |key: &str| t(key).split('|').map(|x| x.trim().to_string()).collect::<Vec<_>>();
    let (categories, texts, parties) = (words("categories"), words("spendings"), words("parties"));
    let word = |all: &[String], n: usize| all.get(n).cloned().unwrap_or_else(|| (n + 1).to_string());
    let y = year(store::today());
    let budgets: Vec<Value> = BUDGETS.iter().enumerate().map(|(n, b)| json!({ "name": word(&categories, n), "budget": b })).collect();
    let fields = json!({ "name": t("project"), "region": t("region"), "org": t("org"), "year": y, "start": format!("{y}-04-01"), "end": format!("{y}-09-30"), "national": "none", "contract": "subsidy", "escrow": false, "grant": GRANT });
    let made = project::save(c, env, &json!({ "fields": fields, "categories": budgets }))?;
    let id = store::int(&made, "id")?;
    c.execute("UPDATE projects SET sample = 1 WHERE id = ?1", [id])?;
    let account: i64 = db::one(c, "SELECT id FROM accounts WHERE project = ?1", [id], |r| r.get(0))?.ok_or_else(store::gone)?;
    let kinds: Vec<i64> = store::categories(c, id)?.iter().map(|k| k.id).collect();

    let mut balance = 0;
    for (n, (day, what)) in LINES.iter().enumerate() {
        let on = format!("{y}-{day}");
        let (kind, memo, net, guess) = match what {
            In(kind, key, amount) => (*kind, t(key), *amount, None),
            Spent(at, _, a) => ("spend", word(&parties, *at), -a.iter().sum::<i64>(), None),
            Open(key, amount) => ("none", t(key), *amount, (*amount > 0).then(|| bank::refund_guess(&t(key)).to_string())),
        };
        balance += net;
        let line = new_id(c, "lines")?;
        let sql = "INSERT INTO lines (id, account, date, memo, money_in, money_out, balance, seq, kind, guess) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)";
        c.execute(sql, (line, account, &on, memo, net.max(0), (-net).max(0), balance, n as i64 + 1, kind, guess))?;
        if let Spent(at, category, amount) = what {
            let row = Spending {
                id: new_id(c, "spendings")?,
                rev: 1,
                project: id,
                line: Some(line),
                date: on,
                text: word(&texts, *at),
                party: word(&parties, *at),
                pay: "transfer".into(),
                number: String::new(),
                category: kinds[*category],
                amount: *amount,
                denied: [0; 3],
                opinion: String::new(),
            };
            spend::insert(c, &row)?;
        }
    }
    c.execute("INSERT INTO returns (id, project, kind) VALUES (?1, ?2, 'interest_own')", (new_id(c, "returns")?, id))?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "project": id }))
}

pub fn all(c: &Connection) -> Out<Vec<i64>> {
    Ok(db::all(c, "SELECT id FROM projects WHERE sample = 1 ORDER BY id", [], |r| r.get(0))?)
}

pub fn clear(c: &Connection, _: &Env, _: &Value) -> Rpc {
    let ids = all(c)?;
    for id in &ids {
        project::wipe(c, *id)?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "n": ids.len() }))
}
