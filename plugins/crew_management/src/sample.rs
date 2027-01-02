//! Made-up ships and people to look around with. Every day counts from today, so the picture is the same whenever it is loaded.
use crate::book::Book;
use crate::cx::Cx;
use crate::db::{all, count, put_setting};
use crate::docs::escape;
use crate::rpc::{Out, Rpc};
use crate::rules::{RANKS, default_seats, iso, plus};
use crate::words::plain;
use crate::{files, people, stints, vessels};
use serde_json::{Value, json};

/// Days until (minus: since) somebody boarded, seat by seat. The second seat of the first ship is vacant.
const ON: [[i64; 17]; 2] = [
    [-51, 0, -148, -96, -180, -148, -148, -40, -170, -96, -148, -148, -148, -75, -148, -148, -30],
    [-116, -74, -128, -160, -110, -168, -92, -200, -116, -168, -60, -38, -168, -71, -168, -61, -30],
];
const VACANT: i64 = -214;
/// Ship, rank and the day the first of that rank is to leave. The first one is late.
const LEAVE: [(usize, &str, i64); 6] =
    [(0, "engineer2", -12), (0, "officer2", 18), (0, "ab", 18), (0, "cook", 24), (1, "engineer_chief", 33), (1, "officer3", 41)];
const CHANGE: i64 = 9;
const STAY: i64 = 182;
/// Who waits ashore, and the ship and seat number they left last. Nobody waits for the 3/O of the second ship.
const ASHORE: [(&str, usize, i64); 7] =
    [("officer1", 1, 1), ("officer2", 1, 1), ("officer2", 0, 1), ("engineer2", 1, 1), ("cook", 1, 1), ("engineer_chief", 1, 1), ("ab", 1, 3)];
/// The papers that ran out or will within a month: person, paper, days left, days since it was issued.
const SOON: [(usize, &str, i64, Option<i64>); 14] = [
    (1, "rights", -6, Some(371)),
    (8, "alcohol", -2, None),
    (12, "rights", 3, Some(362)),
    (15, "contract", 5, Some(177)),
    (7, "alcohol", 8, None),
    (7, "chemical", 8, None),
    (2, "contract", 11, Some(354)),
    (20, "safety", 14, None),
    (3, "rights", 15, Some(350)),
    (20, "contract", 15, Some(170)),
    (1, "alcohol", 16, Some(349)),
    (1, "chemical", 16, Some(349)),
    (35, "passport", 20, Some(3630)),
    // Fits the 2/O of the first ship, but this ends while aboard.
    (38, "medical", 23, Some(342)),
];
const WITH_COPY: [(usize, &str); 2] = [(1, "rights"), (20, "safety")];
const HISTORY: i64 = -548;

fn nation(i: usize) -> &'static str {
    match i {
        1..=8 | 17..=25 | 34..=37 => "KR",
        10 | 12 | 15 | 26 | 28 | 30 | 31 | 33 | 39 | 41 => "ID",
        _ => "PH",
    }
}

fn seats(rank: &str) -> i64 {
    if rank == "cadet" { 1 } else { default_seats(rank) }
}

fn seat_list() -> Vec<(&'static str, i64)> {
    RANKS.iter().flat_map(|r| (1..=seats(r.0)).map(|n| (r.0, n))).collect()
}

struct Man {
    id: i64,
    code: String,
    name: String,
    rank: &'static str,
    agency: String,
}

struct Load<'a, 'c> {
    x: &'a Cx<'c>,
    ships: Vec<(i64, String)>,
    men: Vec<Man>,
    agencies: Vec<String>,
    names: Vec<String>,
    names_en: Vec<String>,
    numbers: usize,
}

impl Load<'_, '_> {
    fn day(&self, n: i64) -> String {
        iso(plus(self.x.today, n))
    }

    fn man(&mut self, rank: &'static str) -> Out<usize> {
        let i = self.men.len();
        let name = self.names.get(i).cloned().unwrap_or_else(|| format!("Sample {}", i + 1));
        let name_en = self.names_en.get(i).cloned().unwrap_or_default();
        let agency = if self.agencies.is_empty() { String::new() } else { self.agencies[(i * 7) % self.agencies.len()].clone() };
        let code = people::next_code(self.x)?;
        let id = self.x.insert(
            "people",
            &[
                ("code", json!(code)),
                ("name", json!(name)),
                ("name_en", json!(name_en)),
                ("rank", json!(rank)),
                ("agency", json!(agency)),
                ("nationality", json!(nation(i + 1))),
                ("joined", json!(self.day(-900 - i as i64 * 23))),
                ("sample", json!(1)),
            ],
        )?;
        self.men.push(Man { id, code, name, rank, agency });
        Ok(i)
    }

    /// `off` with a day: over. Somebody only the past knows has no `man`.
    #[allow(clippy::too_many_arguments)]
    fn stay(
        &self,
        man: Option<usize>,
        past: Option<&(String, String)>,
        ship: usize,
        rank: &str,
        seat: i64,
        on: i64,
        due: Option<i64>,
        off: Option<i64>,
    ) -> Out<i64> {
        let who = man.map(|m| &self.men[m]);
        let (name, code) = who.map(|m| (m.name.clone(), m.code.clone())).or_else(|| past.cloned()).unwrap_or_default();
        let status = if off.is_some() {
            "done"
        } else if on > 0 {
            "planned"
        } else {
            "aboard"
        };
        let id = self.x.insert(
            "stints",
            &[
                ("person_id", json!(who.map(|m| m.id))),
                ("person_name", json!(name)),
                ("person_code", json!(code)),
                ("agency", json!(who.map_or("", |m| &m.agency))),
                ("vessel_id", json!(self.ships[ship].0)),
                ("vessel_name", json!(self.ships[ship].1)),
                ("rank", json!(rank)),
                ("seat", json!(seat)),
                ("on_date", json!(self.day(on))),
                ("due", json!(due.or(off).map(|d| self.day(d)))),
                ("off_date", json!(off.map(|d| self.day(d)))),
                ("status", json!(status)),
                ("sample", json!(1)),
            ],
        )?;
        for (kind, date) in [("on", (status != "planned").then_some(on)), ("off", off)] {
            if let Some(d) = date {
                self.x.insert(
                    "moves",
                    &[("stint_id", json!(id)), ("date", json!(self.day(d))), ("kind", json!(kind)), ("batch", json!("sample")), ("sample", json!(1))],
                )?;
            }
        }
        Ok(id)
    }

    fn cert(&mut self, types: &[(String, i64)], man: usize, key: &str, issued: Option<i64>, left: i64) -> Out<i64> {
        let Some(kind) = types.iter().find(|t| t.0 == key).map(|t| t.1) else { return Ok(0) };
        self.numbers += 1;
        self.x.insert(
            "certs",
            &[
                ("person_id", json!(self.men[man].id)),
                ("type_id", json!(kind)),
                ("issued", json!(issued.map(|d| self.day(d)))),
                ("expires", json!(self.day(left))),
                ("number", json!(format!("SAMPLE-{:03}", self.numbers))),
                ("sample", json!(1)),
            ],
        )
    }
}

/// A name no ship has yet.
fn free_name(book: &Book, name: &str) -> String {
    let taken = |n: &str| book.vessels.iter().any(|v| plain(&v.name) == plain(n));
    if taken(name) { (2..).map(|n| format!("{name} ({n})")).find(|n| !taken(n)).unwrap_or_default() } else { name.to_string() }
}

pub fn load(x: &Cx) -> Rpc {
    let there = |t: &str| count(x.c, &format!("SELECT COUNT(*) FROM {t} WHERE sample = 1"), []);
    if there("vessels")? > 0 && there("people")? > 0 {
        return Ok(json!({ "ok": true, "people": 0, "vessels": 0 }));
    }
    let book = Book::load(x)?;
    let (texts, lang) = (&x.env.texts, x.env.lang.as_str());
    let mut l = Load {
        x,
        ships: vec![],
        men: vec![],
        agencies: texts.list(lang, "sample.agencies"),
        names: texts.list(lang, "sample.people"),
        names_en: texts.list("en", "sample.people"),
        numbers: 0,
    };
    let all_seats: Vec<(&str, i64)> = RANKS.iter().map(|r| (r.0, seats(r.0))).collect();
    for key in ["sample.vessel1", "sample.vessel2"] {
        let name = free_name(&book, &x.t(key, &[]));
        let id = x.insert("vessels", &[("name", json!(name)), ("sample", json!(1))])?;
        vessels::put_seats(x, id, &all_seats)?;
        l.ships.push((id, name));
    }

    // Aboard now, then the two who come next, then those ashore. Their numbers are the places in `sample.people`.
    let list = seat_list();
    let mut on_day: Vec<i64> = vec![];
    for (ship, days) in ON.iter().enumerate() {
        for (&(rank, seat), &on) in list.iter().zip(days) {
            if ship == 0 && rank == "officer1" {
                continue;
            }
            let m = l.man(rank)?;
            on_day.push(on);
            let changes = ship == 0 && (rank == "bosun" || rank == "oiler1");
            let due = LEAVE.iter().find(|d| (d.0, d.1, 1) == (ship, rank, seat)).map(|d| d.2).or(changes.then_some(CHANGE));
            l.stay(Some(m), None, ship, rank, seat, on, due, None)?;
        }
    }
    for rank in ["bosun", "oiler1"] {
        let m = l.man(rank)?;
        l.stay(Some(m), None, 0, rank, 1, CHANGE, Some(CHANGE + STAY), None)?;
    }
    // The ones ashore left the seat that somebody of today took over the same day.
    let place = |rank: &str, seat: i64| list.iter().position(|s| *s == (rank, seat)).unwrap_or(0);
    let mut before: Vec<(usize, usize, usize)> = vec![(0, 1, 0), (2, 1, 3)];
    for (rank, ship, seat) in ASHORE {
        before.push((l.man(rank)?, ship, place(rank, seat)));
    }
    past(&l, &list, &before)?;
    stints::relink(x)?;
    papers(&mut l, &on_day)?;
    // The window about papers that run out shows once more.
    put_setting(x.c, "alert_seen", &Value::Null)?;
    Ok(json!({ "ok": true, "people": l.men.len(), "vessels": l.ships.len() }))
}

/// A year and a half of the first ship, and the last stay of those who are ashore.
fn past(l: &Load, list: &[(&'static str, i64)], before: &[(usize, usize, usize)]) -> Out<()> {
    let mut stays: Vec<(i64, i64, &str, i64)> = vec![];
    for (ship, days) in ON.iter().enumerate() {
        for (i, (&(rank, seat), &on)) in list.iter().zip(days).enumerate() {
            let mut end = if ship == 0 && rank == "officer1" { VACANT } else { on };
            let mut n = 0;
            if let Some((man, ..)) = before.iter().find(|b| (b.1, b.2) == (ship, i)) {
                let from = end - 172 - (i as i64 * 11) % 40;
                l.stay(Some(*man), None, ship, rank, seat, from, None, Some(end))?;
                end = from;
                n = 1;
            }
            while ship == 0 && end > HISTORY {
                let from = end - 120 - (i as i64 * 37 + n * 53) % 120;
                stays.push((from, end, rank, seat));
                end = from;
                n += 1;
            }
        }
    }
    // Nobody is in two seats at once.
    stays.sort();
    let mut men: Vec<((String, String), &str, i64, i64)> = vec![];
    for name in l.x.env.texts.list(&l.x.env.lang, "sample.past") {
        men.push(((name, people::next_code(l.x)?), "", 0, i64::MIN));
    }
    for (on, off, rank, seat) in stays {
        // The same name twice in a row in one seat, or straight from one seat into another, looks like a mistake.
        let free = men.iter_mut().filter(|m| m.3 <= on).min_by_key(|m| {
            let fresh = m.1.is_empty();
            let same_class = fresh || crate::rules::officer(m.1) == crate::rules::officer(rank);
            ((m.1, m.2) == (rank, seat), !same_class, on.saturating_sub(m.3) < 20, m.1 != rank, !fresh)
        });
        if let Some(m) = free {
            (m.1, m.2, m.3) = (rank, seat, off);
            l.stay(None, Some(&m.0), 0, rank, seat, on, None, Some(off))?;
        }
    }
    Ok(())
}

fn papers(l: &mut Load, on_day: &[i64]) -> Out<()> {
    let types = all(l.x.c, "SELECT key, id FROM cert_types WHERE key IS NOT NULL", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut copied: Vec<i64> = vec![];
    for (n, key, left, ago) in SOON {
        let id = l.cert(&types, n - 1, key, ago.map(|a| -a), left)?;
        if WITH_COPY.contains(&(n, key)) {
            copied.push(id);
        }
    }
    let soon = |i: usize, key: &str| SOON.iter().any(|s| (s.0, s.1) == (i + 1, key));
    for i in 0..l.men.len() {
        let n = i as i64 + 1;
        // Who can be chosen needs papers that last longer than the contract.
        let ready = i >= on_day.len();
        if crate::rules::officer(l.men[i].rank) {
            l.cert(&types, i, "license", Some(-600), 400 + (n * 97) % 1200)?;
        }
        for (key, issued, left) in [
            ("passport", -900, 500 + (n * 71) % 2400),
            ("seaman_book", -700, 400 + (n * 53) % 1500),
            ("medical", -200, if ready { 330 + n } else { 70 + (n * 31) % 400 }),
        ] {
            if !soon(i, key) {
                l.cert(&types, i, key, Some(issued), left)?;
            }
        }
        if !soon(i, "contract") {
            let (from, left) = on_day.get(i).map_or((-20, 205 + n), |on| (on - 4, 75 + (n * 17) % 160));
            let id = l.cert(&types, i, "contract", Some(from), left)?;
            // Some have an older contract behind this one.
            if i % 5 == 0 {
                let old = l.cert(&types, i, "contract", Some(from - 330), from - 1)?;
                l.x.set("certs", old, &[("replaced_by", json!(id))])?;
            }
        }
    }
    let text = l.x.t("sample.copy", &[]);
    let svg = picture(&text);
    for id in copied {
        let file = files::keep(l.x.env, svg.as_bytes(), "image/svg+xml")?;
        l.x.insert(
            "copies",
            &[
                ("cert_id", json!(id)),
                ("name", json!(format!("{text}.svg"))),
                ("file", json!(file)),
                ("mime", json!("image/svg+xml")),
                ("size", json!(svg.len())),
            ],
        )?;
    }
    Ok(())
}

fn picture(text: &str) -> String {
    let lines: String = (0..6).map(|i| format!("<path d=\"M70 {0}H{1}\"/>", 210 + i * 34, if i % 3 == 2 { 280 } else { 350 })).collect();
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 420 594\" width=\"420\" height=\"594\"><rect width=\"420\" height=\"594\" fill=\"#fbfaf5\"/><rect x=\"18\" y=\"18\" width=\"384\" height=\"558\" fill=\"none\" stroke=\"#1F5C8F\" stroke-width=\"3\"/><rect x=\"26\" y=\"26\" width=\"368\" height=\"542\" fill=\"none\" stroke=\"#1F5C8F\"/><text x=\"210\" y=\"120\" font-family=\"sans-serif\" font-size=\"30\" font-weight=\"700\" text-anchor=\"middle\" fill=\"#1c2530\">{}</text><g stroke=\"#c5ced6\" stroke-width=\"8\" stroke-linecap=\"round\">{lines}</g><circle cx=\"320\" cy=\"490\" r=\"40\" fill=\"none\" stroke=\"#c0504d\" stroke-width=\"4\"/></svg>",
        escape(text)
    )
}

/// The made-up people and ships that nothing of the user's hangs on.
pub fn removable(x: &Cx) -> Out<(Vec<i64>, Vec<i64>)> {
    let ids = |sql: &str| all(x.c, sql, [], |r| r.get::<_, i64>(0));
    let people = ids("SELECT id FROM people WHERE sample = 1
        AND id NOT IN (SELECT person_id FROM stints WHERE sample = 0 AND person_id IS NOT NULL) AND id NOT IN (SELECT person_id FROM certs WHERE sample = 0)")?;
    let ships =
        ids("SELECT id FROM vessels WHERE sample = 1 AND id NOT IN (SELECT vessel_id FROM stints WHERE sample = 0 AND vessel_id IS NOT NULL)")?;
    Ok((people, ships))
}

pub fn clear(x: &Cx) -> Rpc {
    let (men, ships) = removable(x)?;
    for id in all(x.c, "SELECT id FROM moves WHERE sample = 1 OR stint_id IN (SELECT id FROM stints WHERE sample = 1)", [], |r| r.get::<_, i64>(0))? {
        x.delete("moves", id)?;
    }
    for id in all(x.c, "SELECT id FROM stints WHERE sample = 1", [], |r| r.get::<_, i64>(0))? {
        x.delete("stints", id)?;
    }
    let book = Book::load(x)?;
    for id in &men {
        people::remove(x, &book, *id)?;
    }
    for id in &ships {
        vessels::remove(x, &book, *id)?;
    }
    // What the user's own things hang on stays, and is theirs from now on.
    for tbl in ["people", "vessels", "certs"] {
        for id in all(x.c, &format!("SELECT id FROM {tbl} WHERE sample = 1"), [], |r| r.get::<_, i64>(0))? {
            x.set(tbl, id, &[("sample", json!(0))])?;
        }
    }
    stints::relink(x)?;
    Ok(json!({ "ok": true, "people": men.len(), "vessels": ships.len() }))
}
