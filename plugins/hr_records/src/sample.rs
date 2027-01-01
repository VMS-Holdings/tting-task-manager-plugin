//! A made-up company to try things on, and taking it out again without touching what a person made.
use crate::app::App;
use crate::book::{Attrs, Book, COMPANY, Kind, Move, Org, Person, Set};
use crate::day::{self, Day};
use crate::edit::{self, Numbers};
use crate::rpc::{Out, Rpc, user};
use crate::state::{self, plain};
use crate::words::Say;
use crate::{db, draft};
use chrono::Datelike;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;

/// Orgs by their place in `sample.orgs`, and where each belongs. None: under the company.
const UNDER: [Option<usize>; 7] = [None, Some(0), Some(0), None, Some(3), Some(3), None];
const DEV: usize = 1;
const DESIGN: usize = 2;
const SALES: usize = 4;
const MARKETING: usize = 5;

/// Org, post (a post is a lead), rank, job, and how long ago they joined: years, months, days.
type Row = (Option<usize>, Option<usize>, Option<usize>, usize, (i32, i32, i64));
/// As everyone was hired, in the order of `sample.names`.
const PEOPLE: [Row; 15] = [
    (None, Some(0), None, 0, (6, 3, 10)),
    (Some(0), Some(1), Some(3), 1, (5, 2, 5)),
    (Some(DEV), Some(2), Some(2), 2, (4, 6, 12)),
    (Some(DEV), None, Some(0), 2, (2, 4, 8)),
    (Some(DEV), None, Some(0), 3, (0, 2, 10)),
    (Some(DESIGN), Some(2), Some(2), 4, (4, 1, 20)),
    (Some(DESIGN), None, Some(1), 4, (1, 9, 3)),
    (Some(3), Some(1), Some(3), 5, (5, 7, 15)),
    (Some(SALES), Some(2), Some(2), 6, (3, 0, -12)),
    (Some(SALES), None, Some(1), 6, (2, 8, 6)),
    (Some(SALES), None, Some(1), 6, (3, 5, 9)),
    (Some(MARKETING), None, Some(0), 7, (1, 2, 14)),
    (Some(6), Some(2), Some(2), 8, (4, 10, 2)),
    (Some(6), None, Some(0), 9, (1, 6, 18)),
    (Some(MARKETING), Some(2), Some(2), 7, (3, 1, 4)),
];
const ARA: usize = 3;
const JIHO: usize = 4;
const DASOM: usize = 6;
const EUNGYEOL: usize = 9;
const IAN: usize = 10;
const NAYUN: usize = 13;
const SION: usize = 14;
const NEWBIE: usize = 15;

struct Words {
    orgs: Vec<String>,
    names: Vec<String>,
    mails: Vec<String>,
    posts: Vec<String>,
    ranks: Vec<String>,
    jobs: Vec<String>,
}

fn words(say: &Say) -> Words {
    let list = |k: &str| say.w(&format!("sample.{k}")).split('|').map(|x| x.trim().to_string()).collect();
    Words { orgs: list("orgs"), names: list("names"), mails: list("mails"), posts: list("posts"), ranks: list("ranks"), jobs: list("jobs") }
}

fn at(list: &[String], n: usize) -> String {
    list.get(n).cloned().unwrap_or_default()
}

/// The first Monday from the third day on, and the last day of its month, or of the next when fewer than 7 days are left.
pub fn days(today: Day) -> (Day, Day) {
    let from = day::plus(today, 3);
    let first = day::plus(from, (7 - i64::from(from.weekday().num_days_from_monday())) % 7);
    let end = day::last_of_month(first);
    (first, if end < day::plus(first, 7) { day::last_of_month(day::plus(end, 1)) } else { end })
}

fn memo(say: &Say, w: &Words, today: Day) -> String {
    let (d1, d2) = days(today);
    let lang = say.lang.as_str();
    let gap = if matches!(lang, "ja" | "zh-Hans") { "" } else { " " };
    let written = match lang {
        "ko" | "ja" | "zh-Hans" => format!("{}{gap}{}", day::long(lang, today), day::weekday(lang, today)),
        _ => format!("{}, {}", day::weekday(lang, today), day::long(lang, today)),
    };
    let vars = [
        ("today", written), ("marketing", at(&w.orgs, MARKETING)), ("post", at(&w.posts, 2)), ("lead", at(&w.names, IAN)), ("d1", day::short(lang, d1)),
        ("mover", at(&w.names, DASOM)), ("design", at(&w.orgs, DESIGN)), ("job_new", at(&w.jobs, 10)), ("newbie", at(&w.names, NEWBIE)), ("dev", at(&w.orgs, DEV)),
        ("rank", at(&w.ranks, 0)), ("job_dev", at(&w.jobs, 2)), ("work", say.work("regular")), ("leaver", at(&w.names, EUNGYEOL)), ("d2", day::short(lang, d2)),
        ("junior", at(&w.names, JIHO)), ("rank_next", at(&w.ranks, 1)),
    ];
    say.t("sample.memo", &vars)
}

/// Is this the memo of the sample? A few corrected lines do not make it another one.
pub fn is_memo(c: &Connection, book: &Book, text: &str) -> Out<bool> {
    if !state::has_sample(book) {
        return Ok(false);
    }
    let memo = db::setting(c, "sample_memo")?;
    let known: HashSet<String> = memo.as_str().unwrap_or_default().lines().map(plain).filter(|l| !l.is_empty()).collect();
    let lines: Vec<String> = text.lines().map(plain).filter(|l| !l.is_empty()).collect();
    Ok(!lines.is_empty() && lines.iter().filter(|l| known.contains(*l)).count() * 2 >= lines.len())
}

pub fn load(app: &App) -> Rpc {
    let (say, today) = (app.say(), day::today());
    let w = words(&say);
    app.write(|c| {
        if !state::empty(&app.book(c)?) {
            return Err(user("error.not_empty"));
        }
        let before: Option<String> = db::one(c, "SELECT name FROM orgs WHERE id = 1", [], |r| r.get(0))?;
        db::put_setting(c, "company_before", &json!(before))?;
        c.execute("UPDATE orgs SET name = ?1 WHERE id = 1", [say.w("sample.company")])?;
        let mut orgs = vec![];
        for (n, up) in UNDER.iter().enumerate() {
            let parent = up.map_or(COMPANY, |u| orgs[u]);
            orgs.push(edit::put_org(c, &Org { id: 0, name: at(&w.orgs, n), parent: Some(parent), about: String::new(), starts: None, ends: None, pos: n as i64, batch: None, sample: true })?);
        }

        let back = |months: i32| day::plus_months(today, -months);
        let hired = |(y, m, d): (i32, i32, i64)| if d < 0 { day::plus_months(day::plus(today, -d), -(y * 12 + m)) } else { day::plus(day::plus_months(today, -(y * 12 + m)), -d) };
        let mut order: Vec<usize> = (0..PEOPLE.len()).collect();
        order.sort_by_key(|n| (hired(PEOPLE[*n].4), *n));
        let mut numbers = Numbers::new(&state::settings(c)?.prefix, std::iter::empty());
        let mut given = vec![None; PEOPLE.len()];
        order.into_iter().for_each(|n| given[n] = numbers.give(hired(PEOPLE[n].4)));
        let list = edit::put_batch(c, &say.w("sample.batch_list"), "", day::now_ms(), true)?;
        let mut people = vec![];
        for (n, (org, post, rank, job, ago)) in PEOPLE.iter().enumerate() {
            let base = Attrs {
                org: Some(org.map_or(COMPANY, |o| orgs[o])), lead: post.is_some(), post: post.map(|p| at(&w.posts, p)).unwrap_or_default(),
                rank: rank.map(|r| at(&w.ranks, r)).unwrap_or_default(), job: at(&w.jobs, *job), work: "regular".into(),
            };
            people.push(edit::put_person(c, &Person {
                id: 0, name: at(&w.names, n), number: given[n].clone(), joined: hired(*ago), base, email: format!("{}@example.com", at(&w.mails, n)), phone: String::new(),
                probation: (n == JIHO).then(|| day::plus(today, 20)), contract: None, memo: String::new(), labels: vec![], quote: String::new(), edited: false,
                batch: Some(list), sample: true,
            })?);
        }

        let none = Set::default();
        let moved = Set { org: Some(Some(orgs[MARKETING])), job: Some(at(&w.jobs, 7)), ..none.clone() };
        let past = [
            ("batch_promotion", ARA, Kind::Change, back(8), Set { rank: Some(at(&w.ranks, 1)), ..none.clone() }, None, Some("label_promotion")),
            ("batch_transfer", IAN, Kind::Change, back(5), moved, None, Some("label_transfer")),
            ("batch_exit", SION, Kind::Exit, back(3), none.clone(), None, None),
            ("batch_leave", NAYUN, Kind::Leave, back(2), none, Some(day::plus_months(today, 4)), None),
        ];
        for (title, who, kind, date, set, until, label) in past {
            let noon = date.and_hms_opt(3, 0, 0).map_or_else(day::now_ms, |t| t.and_utc().timestamp_millis());
            let batch = edit::put_batch(c, &say.w(&format!("sample.{title}")), "", noon, true)?;
            edit::put_move(c, &Move {
                id: 0, batch, person: people[who], kind, date, set, leave: if kind == Kind::Leave { "child".into() } else { String::new() }, until,
                reason: String::new(), title: String::new(), body: String::new(), labels: label.map(|l| say.w(&format!("sample.{l}"))).into_iter().collect(),
                quote: String::new(), edited: false, canceled: false,
            })?;
        }
        let memo = memo(&say, &w, today);
        db::put_setting(c, "sample_memo", &json!(memo))?;
        db::put_setting(c, "input", &json!({ "text": memo, "date": day::write(today) }))?;
        Ok(json!({ "ok": true, "memo": memo }))
    })
}

/// The org is gone: nobody leads nothing.
fn without(p: &mut Person, moves: &mut [&mut Move], gone: &HashSet<i64>) -> bool {
    let lost = |o: Option<i64>| o.is_some_and(|o| gone.contains(&o));
    let mut hit = false;
    if lost(p.base.org) {
        (p.base.org, p.base.lead, hit) = (None, false, true);
    }
    let mut now = p.base.clone();
    for m in moves.iter_mut().filter(|m| m.kind == Kind::Change && !m.canceled) {
        if lost(m.set.org.flatten()) {
            (m.set.org, hit) = (Some(None), true);
        }
        m.set.apply(&mut now);
        if hit && now.org.is_none() && now.lead {
            (m.set.lead, now.lead) = (Some(false), false);
        }
    }
    hit
}

pub fn clear(app: &App, args: &Value) -> Rpc {
    app.change(args["dry"] == json!(true), |c| {
        let mut book = app.book(c)?;
        let gone: HashSet<i64> = book.orgs.iter().filter(|o| o.sample).map(|o| o.id).collect();
        let made_up: Vec<i64> = book.people.iter().filter(|p| p.sample).map(|p| p.id).collect();

        for p in &made_up {
            edit::drop_person(c, *p)?;
        }
        let mut moved = 0;
        let mut moves = std::mem::take(&mut book.moves);
        moves.sort_by_key(|m| (m.date, m.id));
        for p in book.people.iter_mut().filter(|p| !p.sample) {
            let mut mine: Vec<&mut Move> = moves.iter_mut().filter(|m| m.person == p.id).collect();
            if without(p, &mut mine, &gone) {
                moved += 1;
                edit::save_person(c, p)?;
                mine.iter().try_for_each(|m| edit::save_move(c, m))?;
            }
        }
        let mut names: HashSet<String> = book.orgs.iter().filter(|o| !o.sample && o.parent == Some(COMPANY)).map(|o| o.name.clone()).collect();
        let last = book.children(COMPANY).map(|o| o.pos + 1).max().unwrap_or(0);
        let mut lifted = 0;
        for (place, o) in (last..).zip(book.orgs.iter().filter(|o| !o.sample && o.parent.is_some_and(|p| gone.contains(&p)))) {
            // Two orgs under the company cannot have the same name.
            let name = std::iter::once(o.name.clone()).chain((2..).map(|n| format!("{} ({n})", o.name))).find(|n| !names.contains(n)).unwrap_or_default();
            c.execute("UPDATE orgs SET parent = 1, name = ?2, pos = ?3 WHERE id = ?1", (o.id, &name, place))?;
            names.insert(name);
            lifted += 1;
        }
        for o in state::top_down(&book).into_iter().rev().filter(|o| o.sample) {
            c.execute("DELETE FROM orgs WHERE id = ?1", [o.id])?;
        }
        c.execute("UPDATE batches SET info = '[]' WHERE sample = 1", [])?;
        edit::sweep(c)?;
        c.execute("UPDATE batches SET sample = 0", [])?;

        let company = db::one(c, "SELECT name FROM orgs WHERE id = 1", [], |r| r.get::<_, String>(0))?.unwrap_or_default();
        if company == app.say().w("sample.company") {
            c.execute("UPDATE orgs SET name = ?1 WHERE id = 1", [db::setting(c, "company_before")?.as_str().unwrap_or_default()])?;
        }
        let mut draft = db::setting(c, "draft")?;
        if let Some(rows) = draft["rows"].as_array_mut() {
            rows.retain(|r| r["sample"] != json!(true) && !r["person"].as_i64().is_some_and(|p| made_up.contains(&p)));
            let left = rows.len();
            draft["left"] = json!(left);
            db::put_setting(c, "draft", &if left == 0 { draft::emptied(&draft) } else { draft })?;
        }
        if is_memo(c, &book, db::setting(c, "input")?["text"].as_str().unwrap_or_default())? {
            db::put_setting(c, "input", &Value::Null)?;
        }
        for key in ["sample_memo", "company_before"] {
            db::put_setting(c, key, &Value::Null)?;
        }
        Ok(json!({ "people": made_up.len(), "moved": moved, "orgs": lifted }))
    })
}
