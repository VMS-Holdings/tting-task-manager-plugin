//! What is worth telling. Looked for once a day after the hour the person chose; `mark` keeps one thing from being told twice.
use crate::app::App;
use crate::dates::{self, Day};
use crate::db;
use crate::plan;
use crate::rpc::Out;
use crate::store::{Change, Item};
use crate::view::{Book, Prefs, Scope};
use chrono::{Days, NaiveDateTime};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;

const LISTED: usize = 200;
const KEPT_DAYS: u64 = 180;
const GROUP_DAYS: i64 = 60;

#[derive(Debug)]
pub struct Notice {
    pub mark: String,
    pub why: &'static str,
    pub item: Option<i64>,
    pub booking: Option<i64>,
    pub vessel: Option<i64>,
    pub port: Option<String>,
    pub n: Option<i64>,
    pub sample: bool,
}

/// The tick and the first screen both come here.
pub fn check(app: &App) -> Out<()> {
    if let Some((key, vars)) = daily(app)? {
        app.host.notify(&key, vars);
    }
    Ok(())
}

/// Fills the bell when it is time. Gives the one message of the day for the app: its key and what is put into it.
pub fn daily(app: &App) -> Out<Option<(String, Value)>> {
    let now = app.now();
    if !is_time(&app.db()?, now)? {
        return Ok(None);
    }
    app.edit(|x| {
        // Another process may have been first.
        if !is_time(x.c, now)? {
            return Ok(None);
        }
        db::put_setting(x.c, "notified_day", &json!(dates::write(x.today)))?;
        tell(x)
    })
}

fn is_time(c: &Connection, now: NaiveDateTime) -> Out<bool> {
    let prefs = Prefs::read(c)?;
    if !prefs.notify || now.format("%H:%M").to_string() < prefs.at {
        return Ok(false);
    }
    let last = db::setting(c, "notified_day")?;
    let Some(last) = last.as_str().and_then(dates::read) else {
        return Ok(true);
    };
    // A day far ahead was a wrong clock and must not silence the days until then.
    Ok(last < now.date() || last > now.date() + Days::new(2))
}

fn tell(x: &Change) -> Out<Option<(String, Value)>> {
    let b = x.book()?;
    let known: HashSet<String> = db::all(x.c, "SELECT mark FROM notices", [], |r| r.get(0))?
        .into_iter()
        .collect();
    let new: Vec<Notice> = find(&b)
        .into_iter()
        .filter(|n| !known.contains(&n.mark))
        .collect();
    for n in &new {
        add(x, n, x.today)?;
    }
    sweep(x, &b)?;
    if !new.is_empty() {
        db::bump(x.c)?;
    }
    let real: Vec<&Notice> = new.iter().filter(|n| !n.sample).collect();
    Ok(match real[..] {
        [] => None,
        [n] => {
            let why = if n.why == "days" && n.n == Some(0) {
                "today"
            } else {
                n.why
            };
            let item = n.item.and_then(|i| b.items.get(&i)).map(|i| b.title(i));
            Some((
                format!("notify.{why}"),
                json!({ "vessel": b.owner_name(n.vessel), "item": item.unwrap_or_default(), "n": n.n, "port": n.port }),
            ))
        }
        _ => Some(("notify.many".into(), json!({ "n": real.len() }))),
    })
}

pub fn add(x: &Change, n: &Notice, day: Day) -> Out<i64> {
    x.insert(
        "notices",
        &[
            ("mark", json!(n.mark)),
            ("why", json!(n.why)),
            ("item_id", json!(n.item)),
            ("booking_id", json!(n.booking)),
            ("vessel_id", json!(n.vessel)),
            ("port", json!(n.port)),
            ("n", json!(n.n)),
            ("day", json!(dates::write(day))),
            ("sample", json!(n.sample)),
        ],
    )
}

/// Everything that could be told today, the most urgent first.
pub fn find(b: &Book) -> Vec<Notice> {
    let scope = b.scope(b.prefs.fleet);
    let on = |why: &str| !b.prefs.off.contains(&why);
    // The company belongs to no fleet and is never left out.
    let mine = |v: Option<i64>| v.is_none() || scope.has(v);
    let mut out = vec![];
    let mut items: Vec<&Item> = b
        .items
        .values()
        .filter(|i| i.is_left() && b.is_current(i) && mine(i.vessel))
        .collect();
    items.sort_by_key(|i| (i.due, i.id));
    for i in items {
        let Some(due) = i.due else { continue };
        let left = dates::left(b.today, due);
        let mut say = |why: &'static str, mark: String, n: Option<i64>| {
            if on(why) {
                out.push(Notice {
                    mark,
                    why,
                    item: Some(i.id),
                    booking: None,
                    vessel: i.vessel,
                    port: None,
                    n,
                    sample: i.sample,
                });
            }
        };
        if left < 0 {
            say("overdue", mark_of("overdue", i, due), None);
        } else if i.handled == "open" {
            let near = b.prefs.before.iter().filter(|t| **t >= left).min();
            if let Some(t) = near.filter(|_| b.open_booking(i.id).is_none()) {
                say(
                    "days",
                    format!("{}:{t}", mark_of("days", i, due)),
                    Some(left),
                );
            }
            // A window that was open when the item was written down is no news.
            let opened = |o: Day| o <= b.today && i.since.is_some_and(|s| s <= o);
            if i.opens.is_some_and(opened) {
                say("opens", mark_of("opens", i, due), None);
            }
        }
    }
    for k in b
        .bookings
        .values()
        .filter(|k| k.is_open() && mine(k.vessel))
    {
        let Some(attend) = k.attend else { continue };
        let why = match dates::left(b.today, attend) {
            1 => "attend",
            _ if k.attend_end.unwrap_or(attend) < b.today => "passed",
            _ => continue,
        };
        if on(why) {
            let mark = format!("{why}:{}:{}", k.id, dates::write(attend));
            out.push(Notice {
                mark,
                why,
                item: None,
                booking: Some(k.id),
                vessel: k.vessel,
                port: None,
                n: None,
                sample: k.sample,
            });
        }
    }
    if on("group") {
        for v in b
            .vessels_in(&Scope::all())
            .into_iter()
            .filter(|v| mine(Some(v.id)))
        {
            if let Some((port, can)) = plan::chance(b, v.id, GROUP_DAYS) {
                out.push(group(v.id, v.sample, port, &can));
            }
        }
    }
    out
}

pub fn mark_of(why: &str, i: &Item, due: Day) -> String {
    format!("{why}:{}:{}", i.id, dates::write(due))
}

pub fn group(vessel: i64, sample: bool, port: &crate::store::Port, can: &[i64]) -> Notice {
    Notice {
        mark: format!("group:{vessel}:{}:{}", port.id, dates::write(port.arrive)),
        why: "group",
        item: can.first().copied(),
        booking: None,
        vessel: Some(vessel),
        port: Some(port.port.clone()),
        n: Some(can.len() as i64),
        sample,
    }
}

struct Row {
    id: i64,
    why: String,
    item: Option<i64>,
    booking: Option<i64>,
    port: Option<String>,
    n: Option<i64>,
    day: String,
    read: bool,
}

fn rows(c: &Connection) -> Out<Vec<Row>> {
    let sql = "SELECT id, why, item_id, booking_id, port, n, day, read FROM notices ORDER BY day DESC, id DESC";
    Ok(db::all(c, sql, [], |r| {
        Ok(Row {
            id: r.get(0)?,
            why: r.get(1)?,
            item: r.get(2)?,
            booking: r.get(3)?,
            port: r.get(4)?,
            n: r.get(5)?,
            day: r.get(6)?,
            read: r.get(7)?,
        })
    })?)
}

fn oldest(today: Day) -> String {
    dates::write(today - Days::new(KEPT_DAYS))
}

impl Row {
    /// What it is about is still there, and it is not both read and old.
    fn is_shown(&self, b: &Book) -> bool {
        let there = self.item.is_none_or(|i| b.items.contains_key(&i))
            && self.booking.is_none_or(|k| b.bookings.contains_key(&k));
        there && !(self.read && self.day < oldest(b.today))
    }
}

/// An old notice of something still open keeps its mark, or it would come again.
fn sweep(x: &Change, b: &Book) -> Out<()> {
    for n in rows(x.c)?
        .iter()
        .filter(|n| n.read && n.day < oldest(x.today))
    {
        let item = n
            .item
            .and_then(|i| b.items.get(&i))
            .is_some_and(Item::is_left);
        let booking = n
            .booking
            .and_then(|k| b.bookings.get(&k))
            .is_some_and(|k| k.is_open());
        if !item && !booking {
            x.c.execute("DELETE FROM notices WHERE id = ?1", [n.id])?;
        }
    }
    Ok(())
}

pub fn list(c: &Connection, b: &Book) -> Out<Vec<Value>> {
    Ok(rows(c)?
        .iter()
        .filter(|n| n.is_shown(b))
        .take(LISTED)
        .map(|n| {
            let item = n.item.and_then(|i| b.items.get(&i)).map(|i| b.item_json(i));
            let booking = n.booking.and_then(|k| b.bookings.get(&k)).map(|k| b.booking_json(k));
            json!({ "id": n.id, "why": n.why, "item": item, "booking": booking, "port": n.port, "n": n.n, "date": n.day, "read": n.read })
        })
        .collect())
}

pub fn unread(c: &Connection, b: &Book) -> Out<i64> {
    Ok(rows(c)?.iter().filter(|n| !n.read && n.is_shown(b)).count() as i64)
}

pub fn read_all(c: &Connection) -> Out<()> {
    if c.execute("UPDATE notices SET read = 1 WHERE read = 0", [])? > 0 {
        db::bump(c)?;
    }
    Ok(())
}
