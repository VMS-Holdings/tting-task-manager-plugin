//! Public holidays of the ports from date.nager.at. Only the country and the year leave the computer.
use crate::doc::{Case, list, port, text};
use crate::num::DAY;
use crate::{begin, edit, num, store};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, from_str, json};
use plugin_kit::{App, db, now_ms};

const KEEP_MS: i64 = 30 * 86_400_000;
/// Days looked ahead for a port without an end.
const AHEAD: i64 = 90;

/// The answer of the service for a year: `Ok(None)` when it does not know the country.
pub type Get = fn(year: i64, country: &str) -> Result<Option<Value>, String>;

pub fn net(year: i64, country: &str) -> Result<Option<Value>, String> {
    if cfg!(test) {
        return Err("tests stay off the network".into());
    }
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(8)).build();
    match agent.get(&format!("https://date.nager.at/api/v3/PublicHolidays/{year}/{country}")).call() {
        Ok(r) if r.status() == 204 => Ok(None),
        Ok(r) => r.into_string().map_err(|e| e.to_string()).and_then(|t| from_str(&t).map_err(|e| e.to_string())).map(Some),
        Err(ureq::Error::Status(400 | 404, _)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn kept(c: &Connection, country: &str, year: i64) -> Out<Option<(Value, i64)>> {
    let row = db::one(c, "SELECT days, got_at FROM holidays WHERE country = ?1 AND year = ?2", (country, year), |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?;
    Ok(row.and_then(|(days, at)| Some((from_str(&days).ok()?, at))))
}

/// Date, name and whether only a part of the country rests.
fn tidy(answer: &Value) -> Value {
    let day = |h: &Value| {
        let public = h["types"].as_array().is_none_or(|t| t.iter().any(|t| t == "Public"));
        let date = h["date"].as_str().filter(|d| public && num::date(d).is_some())?;
        let name = h["localName"].as_str().or(h["name"].as_str()).unwrap_or_default();
        Some(json!({ "date": date, "name": name.chars().take(120).collect::<String>(), "part": h["global"] == false }))
    };
    answer.as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(day).collect()
}

/// First and last day to look at. Without dates it is this year, and nothing of it is chosen.
fn span(doc: &Value, id: &str) -> (i64, i64, bool) {
    let case = Case::of(doc);
    let Some(p) = case.ports.iter().find(|p| p.id == id) else { return (num::today(), num::today(), false) };
    let day = |t: i64| t.div_euclid(DAY);
    let from = p.start.or(begin::auto(p).map(|a| a.0)).or(p.nor).or(p.arrived).map(day);
    let to = p.end.map(|t| day(t - 1));
    match (from, to) {
        (Some(f), Some(t)) if t >= f && t - f <= crate::doc::MOST_DAYS => (p.nor.map_or(f, |n| day(n).min(f).max(f - 60)), t, true),
        (Some(f), _) => (f, f + AHEAD, true),
        (None, Some(t)) => (t, t, true),
        _ => {
            let year = crate::sof::year_of(num::today());
            let edge = |md: &str| num::day_of(&format!("{year}-{md}")).unwrap_or(0);
            (edge("01-01"), edge("12-31"), false)
        }
    }
}

pub fn load(app: &App, args: &Value, get: Get) -> Rpc {
    let id = store::id_of(args)?;
    let port_id = text(args, "port").to_string();
    let country = text(args, "country").trim().to_uppercase();
    if country.len() != 2 || !country.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(user("error.country"));
    }
    let c = app.db()?;
    let doc = store::load(&c, id)?.doc;
    port(&doc, &port_id).ok_or_else(|| user("error.gone"))?;
    let (from, to, chosen) = span(&doc, &port_id);
    let years: Vec<i64> = (crate::sof::year_of(from)..=crate::sof::year_of(to)).collect();
    let mut had: Vec<Option<(Value, i64)>> = years.iter().map(|y| kept(&c, &country, *y)).collect::<Out<_>>()?;
    drop(c);
    let now = now_ms();
    let (mut got, mut fresh) = ("net", vec![]);
    for (year, had) in years.iter().zip(&mut had) {
        if had.as_ref().is_some_and(|(_, at)| now - at < KEEP_MS) {
            continue;
        }
        match get(*year, &country) {
            Ok(Some(answer)) => {
                let days = tidy(&answer);
                fresh.push((*year, days.to_string()));
                *had = Some((days, now));
            }
            Ok(None) if had.is_none() => return Err(user("error.country")),
            Ok(None) => got = "kept",
            Err(e) => {
                eprintln!("holidays: {e}");
                got = if had.is_some() && got != "none" { "kept" } else { "none" };
            }
        }
    }
    let at = had.iter().flatten().map(|h| h.1).min();
    let found: Vec<Value> = had.iter().flatten().flat_map(|h| h.0.as_array().cloned().unwrap_or_default()).filter(|h| num::day_of(text(h, "date")).is_some_and(|d| (from..=to).contains(&d))).collect();
    if had.iter().all(Option::is_none) {
        got = "none";
    }
    let more = json!({ "got": got, "got_at": at });
    app.write(|c| {
        for (year, days) in &fresh {
            c.execute("INSERT INTO holidays (country, year, days, got_at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO UPDATE SET days = excluded.days, got_at = excluded.got_at", params![country, year, days, now])?;
        }
        store::change(c, id, |d| {
            edit::set(d, &[(format!("port/{port_id}/country"), json!(country))])?;
            let was = port(d, &port_id).map(|p| list(p, "holidays").to_vec()).unwrap_or_default();
            // What the person added or decided stays. Days of another country go when there are new ones.
            let mut days: Vec<Value> = was.iter().filter(|h| h["from"] != "net" || got == "none").cloned().collect();
            for h in &found {
                if days.iter().any(|x| x["date"] == h["date"]) {
                    continue;
                }
                let before = was.iter().find(|x| x["date"] == h["date"] && x["name"] == h["name"]).map(|x| x["on"].clone());
                days.push(json!({ "date": h["date"], "name": h["name"], "on": before.unwrap_or(json!(chosen && h["part"] != true)), "from": "net", "part": h["part"] }));
            }
            edit::set_holidays(d, &port_id, &json!(days))
        })?;
        Ok(crate::view::with(store::view(c, &app.env(), id)?, more))
    })
}
