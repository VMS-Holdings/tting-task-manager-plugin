//! Text to paste elsewhere: how the project stands for a messenger, and the tasks as a table for a spreadsheet.
use crate::board::{Board, Task};
use crate::ctx::{Ctx, squeeze};
use crate::day::{self, Day};
use crate::fix::View;
use crate::forecast;

const DAYS: i64 = 7;

pub fn status(b: &Board, ctx: &Ctx) -> String {
    let view = View::of(b, &ctx.cal);
    let s = forecast::status(b, &view.g, ctx, &view.dates);
    let today = ctx.cal.today;
    let day = |d: Day| ("day", ctx.day(d));
    let mut head = vec![
        ctx.say("copy.head", &[("name", b.name.clone()), day(today)]),
        ctx.say("copy.progress", &[("percent", s.percent.to_string()), ("total", s.total.to_string()), ("done", s.done.to_string())]),
    ];
    head.extend(b.due.map(|d| ctx.say("copy.due", &[day(d)])));
    if let Some(d) = s.finish {
        let gap = s.gap.map(|n| format!(" ({})", ctx.gap(n))).unwrap_or_default();
        head.push(format!("{}{gap}", ctx.say("copy.finish", &[day(d)])));
    } else if s.all_done() {
        let last = s.last_done.map(|d| format!(" ({})", ctx.say("status.last_done", &[day(d)]))).unwrap_or_default();
        head.push(format!("{}{last}", ctx.say("status.all_done", &[])));
    }
    let row = |t: &Task, d: Day| {
        let who = t.person.and_then(|p| b.person(p)).map(|p| format!("{}, ", p.name)).unwrap_or_default();
        format!("- {} ({who}{})", t.title, ctx.day(d))
    };
    let list = |of: &dyn Fn(&Task) -> Option<Day>| {
        let mut all: Vec<(Day, String)> = b.live().filter_map(|t| of(t).map(|d| (d, row(t, d)))).collect();
        all.sort_by_key(|(d, _)| *d);
        all.into_iter().map(|(_, text)| text).collect::<Vec<_>>()
    };
    let recent = list(&|t| t.done_on.filter(|d| *d >= day::plus(today, -DAYS)));
    let next = list(&|t| t.due.filter(|d| !b.done(t) && *d >= today && *d <= day::plus(today, DAYS)));
    let spots = s.spots.iter().map(|s| format!("- {}", s.text)).collect();
    let mut out = head.join("\n");
    for (key, rows) in [("copy.recent", recent), ("copy.next", next), ("copy.spots", spots)] {
        if !rows.is_empty() {
            out = format!("{out}\n\n{}\n{}", ctx.say(key, &[]), rows.join("\n"));
        }
    }
    out
}

/// One cell, on one line. Typed by a person: a spreadsheet must not take it for a formula.
fn cell(s: &str) -> String {
    let s = squeeze(s);
    if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s }
}

pub fn table(b: &Board, ctx: &Ctx) -> String {
    let view = View::of(b, &ctx.cal);
    let date = |d: Option<Day>| d.map(day::write).unwrap_or_default();
    let row = |t: &Task| {
        let before: Vec<String> = view.g.before[&t.id].iter().filter_map(|p| b.task(*p).ok()).map(|p| p.title.clone()).collect();
        // Bare `3/5` turns into a date in a spreadsheet.
        let checks = t.ticks().and_then(|s| s.split_once('/').map(|(d, n)| ctx.say("board.checks", &[("done", d.into()), ("total", n.into())])));
        [
            cell(&b.stages[b.stage_at(t.stage)].name),
            cell(&t.title),
            cell(t.label.and_then(|l| b.label(l)).map_or("", |l| &l.name)),
            cell(t.person.and_then(|p| b.person(p)).map_or("", |p| &p.name)),
            date(t.start.or(t.due)),
            date(t.due),
            date(t.done_on),
            cell(&before.join(", ")),
            checks.unwrap_or_default(),
            cell(&t.blocked),
        ]
        .join("\t")
    };
    let head = ctx.list("copy.columns").join("\t");
    std::iter::once(head).chain(crate::state::ordered(b).into_iter().map(row)).collect::<Vec<_>>().join("\n")
}
