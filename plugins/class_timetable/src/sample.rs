//! A made-up semester to look around with. Everything in it counts as made up, so clearing it is deleting the semester.
use crate::course::{self, Course, Time};
use crate::day::{LAST_MINUTE, Now, plus, weekday};
use crate::item::{self, Item};
use crate::rpc::Out;
use crate::semester::{self, Semester};
use crate::text::Texts;
use rusqlite::Connection;

/// It is week 6 on the day it is filled in.
const WEEKS_BEFORE: i64 = 5;

pub fn find(c: &Connection) -> Out<Option<Semester>> {
    Ok(semester::list(c)?.into_iter().find(|s| s.sample))
}

/// Opens the one that is there, or makes it. Gives its id and whether it is new.
pub fn load(c: &Connection, texts: &Texts, lang: &str, now: &Now) -> Out<(i64, bool)> {
    if let Some(s) = find(c)? {
        semester::choose(c, s.id)?;
        return Ok((s.id, false));
    }
    let t = |key: &str| if key.is_empty() { String::new() } else { texts.t(lang, &format!("sample.{key}"), &[]) };
    let s = Semester { name: t("semester"), sample: true, ..Semester::usual(plus(now.day, -7 * WEEKS_BEFORE)) };
    let s = Semester { id: semester::save(c, &s)?, ..s };
    semester::choose(c, s.id)?;

    let mut all: Vec<Course> = vec![];
    let mut add = |name: &str, room: &str, teacher: &str, credits: Option<f64>, times: &[(i64, i64, i64)]| -> Out<i64> {
        let times = times.iter().map(|&(day, start, end)| Time { day, start, end, room: t(room) }).collect();
        let one = Course { name: t(name), teacher: t(teacher), credits, times, ..course::blank(&s, &all) };
        let one = Course { id: course::save(c, &one)?, ..one };
        let id = one.id;
        all.push(one);
        Ok(id)
    };
    let sea = add("sea", "sea_room", "sea_teacher", Some(3.0), &[(1, 600, 720), (3, 600, 660)])?;
    let color = add("color", "color_room", "color_teacher", Some(3.0), &[(2, 780, 900), (4, 780, 840)])?;
    let stats = add("stats", "stats_room", "stats_teacher", Some(3.0), &[(1, 840, 930), (3, 840, 930)])?;
    let writing = add("writing", "writing_room", "writing_teacher", Some(2.0), &[(5, 600, 720)])?;
    add("earth", "", "earth_teacher", Some(1.0), &[])?;
    add("guitar", "guitar_room", "", None, &[(4, 1080, 1200)])?;

    let soon = plus(now.day, 5);
    let quiz_day = plus(soon, (3 - weekday(soon)).rem_euclid(7));
    let task = |title: &str, course: i64, days: Option<i64>, time: Option<i64>| Item { title: t(title), course: Some(course), date: days.map(|n| plus(now.day, n)), time, ..Item::blank(s.id) };
    let quiz = Item {
        kind: "exam".into(),
        date: Some(quiz_day),
        end: Some(890),
        place: t("stats_room"),
        scope: t("quiz_scope"),
        weight: Some(15.0),
        ..task("quiz", stats, None, Some(840))
    };
    let quiz = item::save(c, &quiz)?;
    for one in [
        task("essay", writing, Some(-1), Some(LAST_MINUTE)),
        Item { kind: "prep".into(), end: Some(1080), prep_of: Some(quiz), ..task("stats_prep", stats, Some(1), Some(1020)) },
        Item { weight: Some(10.0), ..task("shell", sea, Some(2), Some(LAST_MINUTE)) },
        task("wheel", color, Some(4), Some(1080)),
        Item { done_at: Some(now.ms), ..task("about_me", writing, Some(-6), None) },
        task("library", sea, None, None),
    ] {
        item::save(c, &one)?;
    }
    Ok((s.id, true))
}

pub fn clear(c: &Connection) -> Out<()> {
    while let Some(s) = find(c)? {
        semester::delete(c, s.id)?;
    }
    Ok(())
}
