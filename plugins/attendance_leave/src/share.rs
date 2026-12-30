//! What other plugins may ask for: the time one month came to, for each person. Reasons, notes, names of leaves and clock times stay here.
use crate::app::App;
use crate::book::{Book, Kind, Staff};
use crate::day::{self, DAY};
use crate::form::number;
use crate::hr;
use crate::judge::{Cell, Line, Month};
use crate::link::{self, Link};
use crate::record::Records;
use crate::rpc::{Fault, Rpc};

use chrono::NaiveDateTime;
use serde_json::{Value, json};

/// From 22:00 to 06:00, on the day the work began or the next.
const NIGHTS: [(i64, i64); 2] = [(0, 360), (1320, DAY + 360)];

fn at_night(x: &Cell) -> bool {
    x.rec.and_then(|r| r.came.zip(r.went)).is_some_and(|(came, went)| NIGHTS.iter().any(|(from, to)| came < *to && went > *from))
}

fn days<'a>(cells: impl Iterator<Item = (&'a Cell<'a>, i64)>) -> Vec<Value> {
    cells.filter(|(_, minutes)| *minutes > 0).map(|(x, minutes)| json!({ "day": day::write(x.day), "minutes": minutes })).collect()
}

fn person(l: &Line, links: &[Link]) -> Value {
    let on = || l.cells.iter().filter(|x| x.state != "out");
    let leave = |other: bool| on().flat_map(|x| &x.leaves).filter(|v| (v.kind == Kind::Other) == other).map(|v| v.kind.covers()).sum::<i64>();
    let from = links.iter().find(|k| k.staff == l.staff.id).map(|k| json!({ "plugin": hr::PLUGIN, "id": k.theirs, "name": k.name }));
    json!({
        "id": l.staff.id.to_string(), "name": l.staff.name, "joined": day::write(l.staff.joined), "from": from, "worked": l.sum.worked,
        "overtime": days(on().filter(|x| x.workday && x.leaves.is_empty()).map(|x| (x, x.extra))),
        "day_off_work": days(on().filter(|x| !x.workday).map(|x| (x, x.worked.unwrap_or(0)))),
        "leave": number(leave(false)), "other_leave": number(leave(true)), "absent": number(l.sum.absent), "missing": l.sum.missing,
        "leave_worked": on().filter(|x| !x.leaves.is_empty() && (x.extra > 0 || x.state == "leave_work")).count(), "nights": on().filter(|x| at_night(x)).count(),
    })
}

pub fn month_work(app: &App, v: &Value, now: NaiveDateTime) -> Rpc {
    let month = v["month"].as_str().and_then(day::read_month).ok_or(Fault(-32602, "month must be YYYY-MM".into()))?;
    let (first, last) = (day::month_start(month), day::month_end(month));
    let c = app.db()?;
    let mut b = Book::load(&c)?;
    b.staff.retain(|s: &Staff| !s.sample);
    b.leaves.retain(|l| !l.sample);
    b.holidays.retain(|_, (_, sample)| !*sample);
    let r = Records::own(&c, first, last)?;
    let links = link::all(&c, hr::PLUGIN)?;
    let until = r.each().map(|x| x.day).max();
    let lines = Month::of(&b, &r, first, now).lines;
    Ok(json!({ "month": day::write_month(first), "until": until.map(day::write), "people": lines.iter().map(|l| person(l, &links)).collect::<Vec<_>>() }))
}
