//! Reads a text by simple rules, for when the model does not answer: the words of the screen's language, and nothing guessed.
use crate::edit::{TASK_NAME, same};
use crate::house::{KINDS, Task};
use crate::reader::{ROWS, Reading, suggested};
use crate::schedule::Line;
use crate::time::{AHEAD, plus, weekday};
use crate::words::{At, Found, Piece, Sense};
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::collections::HashMap;

const SHORT: usize = 2;

/// A room of the house or a new one, its kind and its name.
type Place = (Option<i64>, String, String);

/// A row of `bulk.read` while pieces of the text are still added to it.
struct Draft {
    room: Option<i64>,
    kind: String,
    room_name: String,
    name: String,
    every: Option<(i64, &'static str)>,
    usual: Option<(i64, String, i64)>,
    days: Vec<usize>,
    due: Option<Found>,
    members: Vec<i64>,
    rotate: bool,
}

pub fn bulk(r: &Reading, text: &str) -> Vec<Value> {
    let suggest = suggested();
    let chores: Vec<(String, (&String, &Value))> =
        suggest.as_object().into_iter().flatten().flat_map(|(kind, list)| list.as_array().into_iter().flatten().map(move |x| (r.chore(x), (kind, x)))).collect();
    let mut place: Option<Place> = None;
    let mut out: Vec<Draft> = vec![];
    for piece in r.words.cut(text) {
        let mut p = Piece::new(&r.words, &piece);
        let chore = p.names(&chores, At::Head).first().copied();
        let named = room(r, &mut p);
        let rotate = p.take_any("rotate", At::Any);
        let members = people(r, &mut p);
        let when = p.when(r.house.today, Sense::Ahead);
        let due = if when.until { when.on(r.house.today, Sense::Ahead) } else { when.day };
        let (every, mut days) = (when.every, when.weekdays);
        if due.is_some() {
            days.clear();
        }
        let named = named.filter(|(_, span)| !p.described(*span)).map(|(found, _)| found);
        let here = named.is_some();
        place = named.or(place);
        let (kind, room_name) = place.as_ref().map_or_else(|| r.whole_house(), |x| (x.1.clone(), x.2.clone()));
        let room = place.as_ref().map_or_else(|| r.room_for(&kind, &room_name), |x| x.0);
        let usual = chore.and_then(|(_, x)| {
            let of_kind = suggest[&kind].as_array().into_iter().flatten().find(|y| y["key"] == x["key"]);
            let x = of_kind.unwrap_or(x);
            Some((x["every"].as_i64()?, x["unit"].as_str()?.to_string(), x["effort"].as_i64()?))
        });
        let name = chore.map(|(_, x)| r.chore(x)).unwrap_or_else(|| match p.rest() {
            // "욕실 청소": what is left of it says little without the room.
            rest if here && !rest.is_empty() && rest.chars().count() <= SHORT => format!("{room_name} {rest}"),
            // "욕실은 토요일마다 민호가": the room itself is the task. A room alone is a heading for what follows.
            rest if here && rest.is_empty() && (every.is_some() || due.is_some() || !days.is_empty() || !members.is_empty()) => room_name.clone(),
            rest => rest,
        });
        if !name.is_empty() {
            out.push(Draft { room, kind, room_name, name, every, usual, days, due, members, rotate });
        } else if let Some(last) = out.last_mut().filter(|_| !here) {
            // "분리수거는 화, 목 돌아가면서": what comes after a comma still belongs to the same task.
            last.days.extend(days);
            last.members.extend(members);
            last.rotate |= rotate;
            last.every = last.every.or(every);
            last.due = last.due.or(due);
        }
    }
    out.into_iter().take(ROWS).map(|d| d.row(r)).collect()
}

impl Draft {
    fn row(mut self, r: &Reading) -> Value {
        self.days.sort_unstable();
        self.days.dedup();
        let once = self.due.is_some() && self.every.is_none();
        let mut check = vec![];
        if self.usual.is_none() {
            check.extend(["name", "effort"]);
        }
        let several = self.days.len() > 1;
        let (every, unit) = match (&self.every, &self.usual) {
            (Some((n, unit)), _) if (1..=999).contains(n) => (Some(*n), unit.to_string()),
            (Some(_), _) => (None, "week".to_string()),
            _ if several => (Some(1), "day".to_string()),
            (None, Some((n, unit, _))) if self.days.is_empty() => (Some(*n), unit.clone()),
            _ => (Some(1), "week".to_string()),
        };
        if !once && (every.is_none() || (self.every.is_none() && self.usual.is_none() && self.days.is_empty())) {
            check.push("every");
        }
        if once && !self.due.is_some_and(|d| d.sure && d.day.is_some()) {
            check.push("due");
        }
        self.members.sort_unstable();
        self.members.dedup();
        let due = self.due.and_then(|d| d.day).map(|d| d.to_string());
        let name: String = self.name.chars().take(TASK_NAME).collect();
        r.row(json!({ "room": self.room, "kind": self.kind, "room_name": self.room_name, "name": name, "type": if once { "once" } else { "repeat" },
            "every": every.filter(|_| !once), "unit": (!once).then_some(unit), "due": due.filter(|_| once), "effort": self.usual.map_or(1, |u| u.2),
            "days": (!once && !self.days.is_empty()).then_some(self.days), "members": self.members, "rotate": self.rotate && !once, "check": check }))
    }
}

/// The room named in a piece, one of the house or else a kind of room, and where it stood.
fn room(r: &Reading, p: &mut Piece) -> Option<(Place, (usize, usize))> {
    let own: Vec<(String, i64)> = r.house.rooms.iter().map(|x| (x.name.clone(), x.id)).collect();
    if let Some((id, span)) = p.name(&own, At::Head) {
        return r.house.room(id).map(|x| ((Some(x.id), x.kind.clone(), x.name.clone()), span));
    }
    let kinds: Vec<(String, &str)> = KINDS.iter().filter(|k| **k != "custom").map(|k| (r.kind(k), *k)).collect();
    let (kind, span) = p.name(&kinds, At::Head)?;
    let there = r.house.rooms.iter().find(|x| x.kind == kind);
    Some((there.map_or_else(|| (None, kind.to_string(), r.kind(kind)), |x| (Some(x.id), x.kind.clone(), x.name.clone())), span))
}

fn people(r: &Reading, p: &mut Piece) -> Vec<i64> {
    let names: Vec<(String, i64)> = r.house.members.iter().map(|m| (m.name.clone(), m.id)).collect();
    let mut found = p.names(&names, At::Whole);
    if p.speaker() {
        found.extend(r.me);
    }
    found
}

/// The tasks a piece names: by their whole name, else by a word that belongs to only one of them.
fn tasks<'h>(r: &'h Reading, p: &mut Piece, near: impl Fn(&Task) -> bool) -> Vec<&'h Task> {
    let mut names: Vec<(String, i64)> = vec![];
    for t in &r.house.tasks {
        if !names.iter().any(|(n, _)| same(n, &t.name)) {
            names.push((t.name.clone(), t.id));
        }
    }
    let whole = p.names(&names, At::Head);
    let before = p.clone();
    let room = room(r, p).and_then(|(place, _)| place.0);
    let all: Vec<&Task> = r.house.tasks.iter().collect();
    let here: Vec<&Task> = all.iter().filter(|t| room.is_none_or(|id| t.room == id)).copied().collect();
    let one = |all: Vec<&'h Task>| match all.as_slice() {
        [t] => Some(*t),
        _ => all.iter().find(|t| near(t)).copied(),
    };
    let named = whole.iter().filter_map(|id| r.house.task(*id));
    let mut out: Vec<&Task> = named.filter_map(|t| one(here.iter().filter(|x| same(&x.name, &t.name)).copied().collect())).collect();
    let mut hinted = guess(p.clone(), &here);
    if hinted.is_empty() && whole.is_empty() {
        // "le bureau" can be the desk of a task and not the room of that name.
        hinted = guess(before, &all);
    }
    for t in hinted {
        if !out.iter().any(|x| x.id == t.id) {
            out.push(t);
        }
    }
    out
}

/// Tasks known by a word that no other of them has.
fn guess<'h>(mut p: Piece, among: &[&'h Task]) -> Vec<&'h Task> {
    let mut out: Vec<&Task> = vec![];
    for hint in p.hints() {
        let hits: Vec<&Task> = among.iter().filter(|t| hint.fits(&t.name)).copied().collect();
        if let [t] = hits.as_slice() {
            out.push(t);
        }
    }
    let names: Vec<(String, &Task)> = among.iter().map(|t| (t.name.clone(), *t)).collect();
    out.extend(p.shared(&names));
    out
}

/// Letters shown of words nothing came of.
const MISSED: usize = 160;

/// What people can still take on each day, and who has no time.
pub struct Spare {
    left: HashMap<(i64, NaiveDate), i64>,
    away: Vec<(i64, NaiveDate, NaiveDate)>,
}

impl Spare {
    pub fn new(r: &Reading, lines: &[Line]) -> Self {
        let mut left = HashMap::new();
        for m in &r.house.members {
            for n in 0..AHEAD {
                let day = plus(r.house.today, n as i64);
                let used: i64 = lines.iter().filter(|l| l.member == m.id && l.day == day).filter_map(|l| r.house.task(l.task)).map(|t| t.effort).sum();
                left.insert((m.id, day), m.points[weekday(day)] - used);
            }
        }
        Spare { left, away: vec![] }
    }

    pub fn is_away(&mut self, member: i64, first: NaiveDate, last: NaiveDate) {
        self.away.push((member, first, last));
    }

    /// Hands every line `from` has in those days to `to`, else to whoever has the most points left: one of the usual people,
    /// then anyone who is not limited or can do easy work.
    pub fn hand(&mut self, r: &Reading, lines: &[Line], moves: &mut Vec<Value>, (from, first, last): (i64, NaiveDate, NaiveDate), to: Option<i64>) {
        for l in lines.iter().filter(|l| l.member == from && l.day >= first && l.day <= last) {
            let Some(task) = r.house.task(l.task).filter(|_| !moves.iter().any(|m| m["row"] == l.id)) else { continue };
            let able = r.house.able(task);
            let here = |id: i64| id != from && !self.away.iter().any(|(m, a, b)| *m == id && *a <= l.day && l.day <= *b);
            let most = |usual: bool| {
                let others = r.house.members.iter().filter(|m| here(m.id) && if usual { able.contains(&m.id) } else { !m.limited || task.effort == 1 });
                others.max_by_key(|m| (self.left.get(&(m.id, l.day)).copied().unwrap_or(0), -m.id)).map(|m| m.id)
            };
            let Some(to) = to.filter(|id| *id != from).or_else(|| most(true)).or_else(|| most(false)) else { continue };
            *self.left.entry((to, l.day)).or_default() -= task.effort;
            moves.push(json!({ "row": l.id, "task": l.task, "member": from, "day": l.day.to_string(), "to": to, "to_day": l.day.to_string() }));
        }
    }
}

/// What was read in a sentence: lines to change, work that was done, and words nothing came of.
#[derive(Default)]
pub struct Told {
    pub moves: Vec<Value>,
    pub dones: Vec<Value>,
    pub missed: Vec<Value>,
}

/// `why` is `no_chore`, `nothing` (that person has nothing planned then) or `unclear`.
pub fn miss(words: &str, why: &str, member: Option<i64>) -> Value {
    json!({ "words": words.trim().chars().take(MISSED).collect::<String>(), "why": why, "member": member })
}

pub fn tell(r: &Reading, text: &str, lines: &[Line]) -> Told {
    let mut spare = Spare::new(r, lines);
    let mut told = Told::default();
    for piece in r.words.cut(text) {
        if let Err((why, member)) = hear(r, &piece, lines, &mut spare, &mut told) {
            told.missed.push(miss(&piece, why, member));
        }
    }
    told
}

fn hear(r: &Reading, piece: &str, lines: &[Line], spare: &mut Spare, told: &mut Told) -> Result<(), (&'static str, Option<i64>)> {
    let today = r.house.today;
    let last = plus(today, AHEAD as i64 - 1);
    let mut p = Piece::new(&r.words, piece);
    let who = people(r, &mut p);
    let mut future = p.clone();
    let back = p.when(today, Sense::Behind);
    let ahead = future.when(today, Sense::Ahead);
    let person = who.first().copied().or(r.me);
    let busy = p.take_any("busy", At::Any);
    let named = tasks(r, &mut p, |t| lines.iter().any(|l| l.task == t.id && Some(l.member) == person && l.day == today));
    let lost = if named.is_empty() && !busy && !back.until { "no_chore" } else { "unclear" };
    // What somebody does every week is no news about one day.
    if back.every.is_some() && !back.until {
        return Err((lost, None));
    }
    let dated = back.day.and_then(|f| f.day);
    let next = ahead.on(today, Sense::Ahead).and_then(|f| f.day).filter(|d| *d >= today && dated.is_none_or(|x| x >= today));
    let later = ahead.day.and_then(|f| f.day).is_some_and(|d| d > today && d <= last) && dated.is_none_or(|d| d > today);
    if !named.is_empty() {
        if let (Some(day), Some(to)) = (next.filter(|d| *d <= last), person)
            && p.take_any("will", At::Any)
        {
            let now: Vec<&Line> = named.iter().filter_map(|t| lines.iter().filter(|l| l.task == t.id && l.day >= today).min_by_key(|l| l.day)).collect();
            if now.is_empty() {
                return Err((lost, None));
            }
            told.moves.extend(
                now.iter()
                    .filter(|l| l.member != to || l.day != day)
                    .map(|l| json!({ "row": l.id, "task": l.task, "member": l.member, "day": l.day.to_string(), "to": to, "to_day": day.to_string() })),
            );
            return Ok(());
        }
        let found = back.on(today, Sense::Behind).filter(|_| !back.until && !later).ok_or((lost, None))?;
        told.dones.extend(named.iter().map(|t| r.done(t.id, person, found.day)));
        return Ok(());
    }
    // Without a limit it takes a word such as "busy": "Ben wiped the box on Monday" gives nothing to move.
    let (Some(from), Some(end), true) = (who.first().copied(), next, back.until || busy) else { return Err((lost, None)) };
    let (first, end) = (if back.until { today } else { end }, end.min(last));
    if !lines.iter().any(|l| l.member == from && l.day >= first && l.day <= end) {
        return Err(("nothing", Some(from)));
    }
    spare.is_away(from, first, end);
    spare.hand(r, lines, &mut told.moves, (from, first, end), None);
    Ok(())
}
