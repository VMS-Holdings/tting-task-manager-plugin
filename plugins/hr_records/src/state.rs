//! What the screen shows: the chart and the list on a day, one org, one person, and the list of moves.
use crate::app::App;
use crate::book::{Attrs, Book, COMPANY, Coming, Kind, Move, MonthRow, Org, Person, Ref, Status};
use crate::day::{self, Day};
use crate::rpc::{Out, Rpc, lock, s, user};
use crate::words::{Diff, Say};
use crate::{db, notice};
use chrono::Datelike;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const ROWS: usize = 200;

/// `date`, or today when it is left out.
fn on(args: &Value, today: Day) -> Out<Day> {
    match s(args, "date") {
        d if d.is_empty() => Ok(today),
        d => day::read(&d).ok_or(user("error.need")),
    }
}

pub fn date(d: Option<Day>) -> Value {
    json!(d.map(day::write))
}

pub fn list(diffs: &[Diff]) -> Value {
    diffs.iter().map(Diff::json).collect()
}

/// One person on one day.
struct Snap {
    here: bool,
    status: Status,
    attrs: Attrs,
}

fn snaps(book: &Book, d: Day) -> Vec<Snap> {
    book.people.iter().map(|p| Snap { here: book.here(p, d), status: book.status(p, d), attrs: book.attrs(p, d) }).collect()
}

/// Who is in each org, the lead first. Numbers are places in `book.people`.
fn direct(book: &Book, now: &[Snap]) -> HashMap<Option<i64>, Vec<usize>> {
    let mut out: HashMap<Option<i64>, Vec<usize>> = HashMap::new();
    for (n, x) in now.iter().enumerate().filter(|(_, x)| x.here) {
        out.entry(x.attrs.org).or_default().push(n);
    }
    for list in out.values_mut() {
        list.sort_by_key(|n| (!now[*n].attrs.lead, book.people[*n].joined, *n));
    }
    out
}

/// Parents before children, and children in their order.
pub fn top_down(book: &Book) -> Vec<&Org> {
    let mut under: HashMap<i64, Vec<&Org>> = HashMap::new();
    for o in &book.orgs {
        if let Some(p) = o.parent {
            under.entry(p).or_default().push(o);
        }
    }
    let mut out = vec![];
    let mut next: Vec<&Org> = book.org(COMPANY).into_iter().collect();
    while let Some(o) = next.pop() {
        out.push(o);
        next.extend(under.get(&o.id).into_iter().flatten().rev());
    }
    out
}

/// Values already used, the most used first.
fn used<'a>(all: impl Iterator<Item = &'a String>) -> Vec<&'a str> {
    let mut n: HashMap<&str, usize> = HashMap::new();
    all.filter(|v| !v.is_empty()).for_each(|v| *n.entry(v).or_default() += 1);
    let mut out: Vec<(&str, usize)> = n.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    out.into_iter().map(|(v, _)| v).collect()
}

fn values(book: &Book) -> Value {
    let live = || book.moves.iter().filter(|m| !m.canceled);
    json!({
        "post": used(book.people.iter().map(|p| &p.base.post).chain(live().filter_map(|m| m.set.post.as_ref()))),
        "rank": used(book.people.iter().map(|p| &p.base.rank).chain(live().filter_map(|m| m.set.rank.as_ref()))),
        "job": used(book.people.iter().map(|p| &p.base.job).chain(live().filter_map(|m| m.set.job.as_ref()))),
        "label": used(book.people.iter().flat_map(|p| &p.labels).chain(live().flat_map(|m| &m.labels))),
    })
}

fn months(book: &Book, rows: Vec<MonthRow>) -> Value {
    let names = |ids: &[i64]| ids.iter().filter_map(|p| book.person(*p)).map(|p| p.name.clone()).collect::<Vec<_>>();
    rows.iter().map(|m| json!({ "month": m.end.format("%Y-%m").to_string(), "total": m.total, "came": names(&m.came), "left": names(&m.left) })).collect()
}

fn coming(say: &Say, book: &Book, rows: Vec<Coming>) -> Value {
    rows.iter()
        .map(|x| {
            let diffs = match (x.id, x.kind) {
                (Some(r), _) => say.diffs_of(book, r),
                (None, "return") => back(say, book, x.person, x.date),
                _ => vec![],
            };
            let name = book.person(x.person).map(|p| &p.name);
            json!({ "date": day::write(x.date), "kind": x.kind, "person": x.person, "name": name, "id": x.id.map(Ref::id), "years": x.years, "diffs": list(&diffs) })
        })
        .collect()
}

/// A leave that ends by itself: 휴직(육아) → 재직.
fn back(say: &Say, book: &Book, person: i64, d: Day) -> Vec<Diff> {
    let was = book.person(person).map(|p| say.status(&book.status(p, day::plus(d, -1)))).unwrap_or_default();
    vec![Diff { f: "status", from: was, to: say.w("status.active") }]
}

/// Nothing yet but the company.
pub fn empty(book: &Book) -> bool {
    book.people.is_empty() && book.orgs.len() == 1
}

pub fn has_sample(book: &Book) -> bool {
    book.people.iter().any(|p| p.sample) || book.orgs.iter().any(|o| o.sample) || book.batches.iter().any(|b| b.sample)
}

pub struct Settings {
    pub auto: bool,
    pub prefix: String,
}

pub fn settings(c: &Connection) -> Out<Settings> {
    Ok(Settings { auto: db::setting(c, "auto")?.as_bool().unwrap_or(true), prefix: db::setting(c, "prefix")?.as_str().unwrap_or_default().into() })
}

pub fn state(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say, today) = (app.book(&c)?, app.say(), day::today());
    let d = on(args, today)?;
    let now = snaps(&book, d);
    let then = if d == today { vec![] } else { snaps(&book, today) };
    let (inside, before) = (direct(&book, &now), direct(&book, &then));
    let ids = |ns: Vec<usize>| ns.into_iter().map(|n| book.people[n].id).collect::<Vec<_>>();
    // Who is in an org on one day and not on the other.
    let came = |org: Option<i64>| {
        if d == today {
            return (vec![], vec![]);
        }
        let get = |m: &HashMap<Option<i64>, Vec<usize>>| m.get(&org).cloned().unwrap_or_default();
        let (a, b) = (get(&inside), get(&before));
        (ids(a.iter().copied().filter(|n| !b.contains(n)).collect()), ids(b.iter().copied().filter(|n| !a.contains(n)).collect()))
    };
    let lead = |m: &HashMap<Option<i64>, Vec<usize>>, x: &[Snap], org: i64| m.get(&Some(org)).and_then(|l| l.first().copied()).filter(|n| x[*n].attrs.lead);

    let orgs = top_down(&book);
    let mut paths: HashMap<i64, String> = HashMap::new();
    for o in &orgs {
        let up = o.parent.filter(|p| *p != COMPANY).and_then(|p| paths.get(&p));
        let path = up.map_or_else(|| o.name.clone(), |up| format!("{up} > {}", o.name));
        paths.insert(o.id, path);
    }
    let on_leave = |n: &usize| matches!(now[*n].status, Status::Leave(_));
    let mut sums: HashMap<i64, (usize, usize)> = HashMap::new();
    for o in orgs.iter().rev() {
        let mine = inside.get(&Some(o.id)).map(Vec::as_slice).unwrap_or_default();
        let sum = sums.entry(o.id).or_default();
        *sum = (sum.0 + mine.len(), sum.1 + mine.iter().filter(|n| on_leave(n)).count());
        let sum = *sum;
        if let Some(p) = o.parent {
            let up = sums.entry(p).or_default();
            *up = (up.0 + sum.0, up.1 + sum.1);
        }
    }
    let alone = inside.get(&None).cloned().unwrap_or_default();
    let company = sums.entry(COMPANY).or_default();
    *company = (company.0 + alone.len(), company.1 + alone.iter().filter(|n| on_leave(n)).count());
    let ever: HashSet<i64> = book.people.iter().filter_map(|p| p.base.org).chain(book.moves.iter().filter(|m| !m.canceled).filter_map(|m| m.set.org.flatten())).collect();

    let org_rows: Vec<Value> = orgs
        .iter()
        .map(|o| {
            let (total, leave) = sums.get(&o.id).copied().unwrap_or_default();
            let members = inside.get(&Some(o.id)).cloned().unwrap_or_default();
            let head = lead(&inside, &now, o.id);
            let (came, gone) = came(Some(o.id));
            json!({
                "id": o.id, "name": o.name, "parent": o.parent, "path": paths[&o.id], "about": o.about, "starts": date(o.starts), "ends": date(o.ends),
                "pos": o.pos, "on": o.on(d), "sample": o.sample, "used": ever.contains(&o.id),
                "lead": head.map(|n| json!({ "id": book.people[n].id, "name": book.people[n].name, "leave": on_leave(&n) })),
                "direct": members.len(), "total": total, "leave": leave, "members": ids(members), "came": came, "gone": gone,
                "lead_changed": d != today && head != lead(&before, &then, o.id),
            })
        })
        .collect();
    let people: Vec<Value> = book
        .people
        .iter()
        .zip(&now)
        .map(|(p, x)| {
            let exit = book.exit(p.id).map(|e| e.0);
            let mut marks = vec![];
            if d >= today {
                marks.extend(exit.filter(|e| *e >= d).map(|e| json!({ "k": "exit_planned", "date": day::write(e) })));
                marks.extend(book.live(p.id).filter(|m| m.kind == Kind::Leave && m.date > d).map(|m| json!({ "k": "leave_planned", "date": day::write(m.date) })));
            }
            let a = &x.attrs;
            json!({
                "id": p.id, "name": p.name, "number": p.number, "status": x.status.id(), "status_text": say.status(&x.status), "marks": marks,
                "org": a.org, "org_path": a.org.and_then(|o| paths.get(&o)), "lead": a.lead, "post": a.post, "rank": a.rank, "job": a.job, "work": a.work,
                "joined": day::write(p.joined), "tenure": book.tenure(p, d), "exit": date(exit), "email": p.email, "phone": p.phone,
                "probation": date(p.probation), "contract": date(p.contract), "sample": p.sample,
            })
        })
        .collect();
    let todo: Vec<Value> = book
        .todo(today)
        .iter()
        .map(|t| {
            let name = t.org.map(|o| say.org(&book, Some(o))).or_else(|| t.person.and_then(|p| book.person(p)).map(|p| p.name.clone()));
            json!({ "kind": t.kind, "org": t.org, "person": t.person, "name": name, "date": date(t.date) })
        })
        .collect();
    let (no_org_came, no_org_gone) = came(None);
    let set = settings(&c)?;
    let here = |x: &[Snap]| x.iter().filter(|x| x.here).count();
    Ok(json!({
        "rev": db::rev(&c)?, "today": day::write(today), "date": day::write(d), "empty": empty(&book), "sample": has_sample(&book),
        "input": db::setting(&c, "input")?, "reading": lock(&app.reading).is_some(), "draft": { "left": db::setting(&c, "draft")?["left"].as_u64().unwrap_or(0) },
        "settings": { "company": say.org(&book, Some(COMPANY)), "auto": set.auto, "prefix": set.prefix, "example": format!("{}{}001", set.prefix, today.year()) },
        "values": values(&book), "total": here(&now), "total_today": here(if d == today { &now } else { &then }),
        "dates": book.dates(today).iter().map(|(d, n)| json!({ "date": day::write(*d), "n": n })).collect::<Vec<_>>(),
        "orgs": org_rows, "no_org": ids(alone), "no_org_came": no_org_came, "no_org_gone": no_org_gone, "people": people,
        "todo": todo, "coming": coming(&say, &book, book.coming(today)), "months": months(&book, book.months(None, today)),
    }))
}

/// For the widget, which stands on the desktop: only how many, and nobody's name.
pub fn counts(app: &App) -> Rpc {
    let c = app.db()?;
    let (book, today) = (app.book(&c)?, day::today());
    Ok(json!({
        "rev": db::rev(&c)?, "today": day::write(today), "empty": empty(&book), "sample": has_sample(&book), "total": book.people.iter().filter(|p| book.here(p, today)).count(),
        "todo": book.todo(today).len(), "coming": book.coming(today).len(), "waiting": db::setting(&c, "draft")?["left"].as_u64().unwrap_or(0),
    }))
}

/// Shares of the total, the largest first.
fn shares(values: Vec<String>) -> Value {
    let all = values.len().max(1);
    let mut n: HashMap<String, usize> = HashMap::new();
    values.into_iter().for_each(|v| *n.entry(v).or_default() += 1);
    let mut out: Vec<(String, usize)> = n.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out.into_iter().map(|(name, n)| json!({ "name": name, "n": n, "percent": (n as f64 * 100.0 / all as f64).round() as i64 })).collect()
}

pub fn org(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say, today) = (app.book(&c)?, app.say(), day::today());
    let id = args["id"].as_i64().filter(|o| book.org(*o).is_some()).ok_or(user("error.gone"))?;
    let d = on(args, today)?;
    let inside = book.under(id);
    let crowd = book.crowd(Some(id), d);
    let now: Vec<Attrs> = book.people.iter().filter(|p| crowd.contains(&p.id)).map(|p| book.attrs(p, d)).collect();
    let near = |x: &Coming| {
        let Some(p) = book.person(x.person) else { return false };
        [day::plus(x.date, -1), x.date].iter().any(|d| id == COMPANY || book.org_on(p, *d).is_some_and(|o| inside.contains(&o)))
    };
    Ok(json!({
        "id": id, "jobs": shares(now.iter().map(|a| a.job.clone()).collect()), "ranks": shares(now.iter().map(|a| a.rank.clone()).collect()),
        "months": months(&book, book.months(Some(id), today)), "coming": coming(&say, &book, book.coming(today).into_iter().filter(near).collect()),
    }))
}

// ---------- moves as rows ----------

fn row_state(d: Day, today: Day, canceled: bool) -> &'static str {
    if canceled { "canceled" } else if d > today { "planned" } else { "done" }
}

pub fn hire_row(say: &Say, book: &Book, today: Day, p: &Person) -> Value {
    json!({
        "id": Ref::Hire(p.id).id(), "from_move": null, "batch": p.batch, "batch_title": p.batch.and_then(|b| book.batch(b)).map(|b| &b.title),
        "person": p.id, "name": p.name, "kind": "hire", "date": day::write(p.joined), "state": row_state(p.joined, today, false),
        "diffs": [say.hired(book, &p.base).json()], "set": p.base.json(), "leave": "", "until": null, "reason": "", "title": "", "body": "",
        "labels": p.labels, "quote": p.quote, "edited": p.edited, "noop": false,
    })
}

pub fn move_row(say: &Say, book: &Book, today: Day, m: &Move) -> Value {
    let diffs = say.diffs(book, m);
    json!({
        "id": Ref::Move(m.id).id(), "from_move": null, "batch": m.batch, "batch_title": book.batch(m.batch).map(|b| &b.title),
        "person": m.person, "name": book.person(m.person).map(|p| &p.name), "kind": m.kind.id(), "date": day::write(m.date),
        "state": row_state(m.date, today, m.canceled), "diffs": list(&diffs), "set": m.set.json(), "leave": m.leave, "until": date(m.until),
        "reason": m.reason, "title": m.title, "body": m.body, "labels": m.labels, "quote": m.quote, "edited": m.edited,
        "noop": m.kind == Kind::Change && diffs.is_empty(),
    })
}

/// The return that follows from the last day of a leave. It has no id of its own.
fn back_row(say: &Say, book: &Book, today: Day, leave: &Move, d: Day) -> Value {
    json!({
        "id": null, "from_move": Ref::Move(leave.id).id(), "batch": leave.batch, "batch_title": book.batch(leave.batch).map(|b| &b.title),
        "person": leave.person, "name": book.person(leave.person).map(|p| &p.name), "kind": "return", "date": day::write(d),
        "state": row_state(d, today, false), "diffs": list(&back(say, book, leave.person, d)), "set": {}, "leave": "", "until": null, "reason": "",
        "title": "", "body": "", "labels": [], "quote": "", "edited": false, "noop": false,
    })
}

/// From joining to what is planned, by day.
fn history(say: &Say, book: &Book, today: Day, p: &Person) -> Vec<(Day, Value)> {
    let mut out = vec![(p.joined, hire_row(say, book, today, p))];
    out.extend(book.live(p.id).map(|m| (m.date, move_row(say, book, today, m))));
    out.extend(book.returns(p.id).into_iter().filter_map(|(d, id)| Some((d, back_row(say, book, today, book.get(id)?, d)))));
    out.sort_by_key(|(d, _)| *d);
    out
}

pub fn person(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say, today) = (app.book(&c)?, app.say(), day::today());
    let p = args["id"].as_i64().and_then(|p| book.person(p)).ok_or(user("error.gone"))?;
    let status = book.status(p, today);
    let same: Vec<Value> = book
        .people
        .iter()
        .filter(|x| x.id != p.id && x.name == p.name)
        .map(|x| {
            let org = match book.status(x, today) {
                Status::Left => say.w("status.left"),
                _ => book.org_on(x, today.max(x.joined)).map_or_else(|| say.w("chart.no_org"), |o| say.org(&book, Some(o))),
            };
            json!({ "id": x.id, "org": org })
        })
        .collect();
    let rows = history(&say, &book, today, p);
    Ok(json!({
        "person": {
            "id": p.id, "name": p.name, "number": p.number, "joined": day::write(p.joined), "email": p.email, "phone": p.phone,
            "probation": date(p.probation), "contract": date(p.contract), "memo": p.memo, "sample": p.sample, "same": same,
        },
        "now": book.attrs(p, today).json(), "status": status.id(), "status_text": say.status(&status), "tenure": book.tenure(p, today),
        "exit": date(book.exit(p.id).map(|e| e.0)), "planned": rows.iter().filter(|(d, _)| *d > today).map(|(_, r)| r).collect::<Vec<_>>(),
        "history": rows.iter().map(|(_, r)| r).collect::<Vec<_>>(), "moves": book.live(p.id).count(),
    }))
}

pub fn at(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say) = (app.book(&c)?, app.say());
    let d = on(args, day::today())?;
    let one = |p: &Person| {
        let a = book.attrs(p, d);
        json!({ "id": p.id, "name": p.name, "attrs": a.json(), "org_path": a.org.map(|o| say.path(&book, o)), "status": book.status(p, d).id() })
    };
    let ids = args["ids"].as_array().cloned().unwrap_or_default();
    Ok(json!({ "people": ids.iter().filter_map(|p| book.person(p.as_i64()?)).map(one).collect::<Vec<_>>() }))
}

/// For looking up what a person typed: no spaces, no capitals.
pub fn plain(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

pub fn moves(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say, today) = (app.book(&c)?, app.say(), day::today());
    let (state, kind, label, find) = (s(args, "state"), s(args, "kind"), s(args, "label"), plain(&s(args, "find")));
    let from = day::read(&s(args, "from")).unwrap_or_else(|| day::plus_months(today, -12));
    let to = day::read(&s(args, "to"));
    let limit = args["limit"].as_u64().map_or(ROWS, |n| n as usize);
    let inside = args["org"].as_i64().map(|o| book.under(o));
    let wanted = |d: Day, k: &str, canceled: bool, labels: &[String], person: i64| {
        let now = row_state(d, today, canceled);
        (if state.is_empty() || state == "live" { !canceled } else { state == now })
            && (kind.is_empty() || kind == k)
            && d >= from
            && to.is_none_or(|t| d <= t)
            && (label.is_empty() || labels.contains(&label))
            && (find.is_empty() || book.person(person).is_some_and(|p| plain(&p.name).contains(&find)))
    };
    let touches = |orgs: [Option<i64>; 2]| inside.as_ref().is_none_or(|i| orgs.iter().flatten().any(|o| i.contains(o)));
    enum Found<'a> {
        Hire(&'a Person),
        Move(&'a Move),
        Back(&'a Move),
    }
    let mut found: HashMap<i64, Vec<(Day, i64, Found)>> = HashMap::new();
    let mut add = |batch: i64, d: Day, order: i64, f| found.entry(batch).or_default().push((d, order, f));
    for p in &book.people {
        if let Some(b) = p.batch.filter(|_| wanted(p.joined, "hire", false, &p.labels, p.id) && touches([p.base.org, None])) {
            add(b, p.joined, 0, Found::Hire(p));
        }
        for (d, leave) in book.returns(p.id).into_iter().filter(|(d, _)| wanted(*d, "return", false, &[], p.id) && touches([book.org_on(p, *d), None])) {
            if let Some(m) = book.get(leave) {
                add(m.batch, d, m.id, Found::Back(m));
            }
        }
    }
    for m in book.moves.iter().filter(|m| wanted(m.date, m.kind.id(), m.canceled, &m.labels, m.person)) {
        let (a, b) = if inside.is_some() { book.around(m) } else { Default::default() };
        if touches([a.org, b.org]) {
            add(m.batch, m.date, m.id, Found::Move(m));
        }
    }
    let total: usize = found.values().map(Vec::len).sum();
    let mut batches: Vec<_> = found.into_iter().collect();
    batches.sort_by_key(|(b, rows)| std::cmp::Reverse((rows.iter().map(|r| r.0).max(), *b)));
    let mut left = limit;
    let mut out = vec![];
    for (id, mut rows) in batches {
        let Some(b) = book.batch(id).filter(|_| left > 0) else { continue };
        rows.sort_by_key(|(d, order, _)| (*d, *order));
        rows.truncate(left);
        left -= rows.len();
        let rows: Vec<Value> = rows
            .iter()
            .map(|(d, _, f)| match f {
                Found::Hire(p) => hire_row(&say, &book, today, p),
                Found::Move(m) => move_row(&say, &book, today, m),
                Found::Back(m) => back_row(&say, &book, today, m, *d),
            })
            .collect();
        let (has_notice, stale) = (!b.notice.is_null(), notice::stale(&say, &book, b));
        out.push(json!({ "id": b.id, "title": b.title, "note": b.note, "at": b.at, "sample": b.sample, "has_notice": has_notice, "stale": stale, "rows": rows }));
    }
    Ok(json!({ "batches": out, "total": total, "more": total > limit }))
}
