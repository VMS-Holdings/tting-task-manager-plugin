//! What two other plugins know: how many people were employed on the last day, and the sales of the year. Only offered, never put in.
use crate::store::{self, Filing};
use crate::{dates, view};
use plugin_kit::rpc::{Rpc, s};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(5);
/// What the app says when the other plugin cannot be asked at all. After anything else the last answer stays, with its day.
const NOT_THERE: [&str; 7] = ["is not installed", "is not running", "requires.plugins", "is not in range", "does not provide", "method not found", "not in the app"];

/// None: could not be asked this time. Some(None): there is nothing to offer.
type Offer = Option<Option<(i64, i64)>>;

/// What is in the `result` of a reading tool of another plugin.
fn ask(app: &App, until: Instant, plugin: &str, method: &str, args: Value) -> Result<Value, Offer> {
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(None);
    }
    let said = app.host.ask("host.plugins.call", json!({ "id": plugin, "method": method, "args": args }), left).map_err(|e| NOT_THERE.iter().any(|w| e.contains(w)).then_some(None))?;
    Ok(said["result"].clone())
}

/// How many worked there on the last day of the year, and how many have no first day written down.
fn staff(app: &App, f: &Filing, until: Instant) -> Offer {
    let v = match ask(app, until, "hr_records", "hr_records_own_staff", json!({})) {
        Ok(v) => v,
        Err(offer) => return offer,
    };
    let people = v["people"].as_array()?;
    let undated = people.iter().filter(|p| dates::parse(&s(p, "joined")).is_none()).count();
    let there = people.iter().filter(|p| dates::parse(&s(p, "joined")).is_some() && s(p, "joined") <= f.end && (p["left"].is_null() || s(p, "left") >= f.end)).count();
    Some((there + undated > 0).then_some((there as i64, undated as i64)))
}

fn sales(app: &App, f: &Filing, today: &str, until: Instant) -> Offer {
    let whole = f.end.as_str() < today && f.start.ends_with("-01") && dates::month_end(&f.end) && dates::plus(&dates::months(&f.start, 12), -1) == f.end;
    if !whole {
        return Some(None);
    }
    let (mut sum, mut count) = (0i64, 0i64);
    for n in 0..12 {
        let month = &dates::months(&f.start, n)[..7];
        let v = match ask(app, until, "sales_ledger", "sales_ledger_month_sales", json!({ "month": month })) {
            Ok(v) => v,
            Err(offer) => return offer,
        };
        if v["currency"] != "KRW" {
            return Some(None);
        }
        sum = sum.checked_add(v["supply"].as_i64()?)?;
        count += v["count"].as_i64()?;
    }
    Some((count > 0).then_some((sum, 0)))
}

pub fn offers(app: &App, id: i64) -> Rpc {
    let (f, today) = {
        let c = app.db()?;
        (store::filing(&c, id)?, dates::now(&c)?.0)
    };
    if f.sample || f.locked() {
        return Ok(json!({ "offers": [] }));
    }
    let until = Instant::now() + WAIT;
    let (staff, sales) = std::thread::scope(|scope| {
        let people = scope.spawn(|| staff(app, &f, until));
        let sales = sales(app, &f, &today, until);
        (people.join().unwrap_or(None), sales)
    });
    app.write(|c| {
        if store::filing(c, id).is_err() {
            return Ok(json!({ "offers": [] }));
        }
        for (item, plugin, offer) in [("staff_total", "hr_records", staff), ("sales", "sales_ledger", sales)] {
            match offer {
                Some(Some((value, more))) => {
                    c.execute("INSERT OR REPLACE INTO offers (filing, item, plugin, value, more, day) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![id, item, plugin, value, more, today])?;
                }
                Some(None) => {
                    c.execute("DELETE FROM offers WHERE filing = ?1 AND item = ?2", params![id, item])?;
                }
                None => {}
            }
        }
        Ok(json!({ "offers": view::offers_json(&app.env(), &store::offers(c, id)?) }))
    })
}

/// The deadlines another plugin may show, from `from` to `to`.
pub fn dates(app: &App, from: &str, to: &str) -> Rpc {
    let c = app.db()?;
    let today = dates::now(&c)?.0;
    let mut out = vec![];
    for f in store::filings(&c)?.into_iter().filter(|f| !f.sample && f.status == "draft") {
        let date = crate::rules::due(&f.end);
        if date.as_str() < from || date.as_str() > to || view::View::load(&c, f.id, &today)?.judge.verdict == "no" {
            continue;
        }
        out.push(json!({ "id": f.id, "kind": "disclosure_due", "title": app.t("dates.title", &[("year", f.year().to_string())]), "date": date }));
    }
    out.sort_by_key(|d| s(d, "date"));
    Ok(json!({ "dates": out }))
}

const STAGES: [i64; 3] = [1, 7, 30];
const FROM_HOUR: i64 = 9;

/// The reminders to send now, each once: `(locale key, vars)`.
pub fn due_now(app: &App) -> plugin_kit::rpc::Out<Vec<(&'static str, Value)>> {
    if app.setting("remind") == json!(false) {
        return Ok(vec![]);
    }
    let c = app.db()?;
    let (today, hour) = dates::now(&c)?;
    let mut out = vec![];
    if hour < FROM_HOUR {
        return Ok(out);
    }
    for f in store::filings(&c)?.into_iter().filter(|f| !f.sample && f.status == "draft") {
        let date = crate::rules::due(&f.end);
        let left = dates::between(&today, &date);
        let Some(stage) = STAGES.into_iter().find(|s| (0..=*s).contains(&left)) else { continue };
        let sent = db::one(&c, "SELECT reminded, reminded_due FROM filings WHERE id = ?1", [f.id], |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<String>>(1)?)))?;
        if sent.is_some_and(|(n, due)| due.as_deref() == Some(&date) && n.is_some_and(|n| n <= stage)) || view::View::load(&c, f.id, &today)?.judge.verdict == "no" {
            continue;
        }
        c.execute("UPDATE filings SET reminded = ?2, reminded_due = ?3 WHERE id = ?1", params![f.id, stage, date])?;
        out.push((if left == 0 { "notice.today" } else { "notice.due" }, json!({ "year": f.year(), "n": left, "date": date })));
    }
    Ok(out)
}
