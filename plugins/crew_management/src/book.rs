//! Everything that is kept, read once for one question, and what follows from it.
use crate::cx::Cx;
use crate::db::all;
use crate::rpc::{Out, user};
use crate::rules::{self, Day, Paper, RANKS, SEATS_TOP, day, iso, iso_or};
use rusqlite::Row;
use serde_json::{Value, json};
use std::collections::HashMap;

pub struct Vessel {
    pub id: i64,
    pub name: String,
    pub rev: i64,
    pub sample: bool,
    pub seats: HashMap<String, i64>,
}

pub struct Person {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub name_en: String,
    pub rank: String,
    pub agency: String,
    pub nationality: String,
    pub born: Option<Day>,
    pub rev: i64,
    pub sample: bool,
}

impl Person {
    pub fn shown(&self) -> &str {
        if self.name.is_empty() { &self.name_en } else { &self.name }
    }
}

pub struct Stint {
    pub id: i64,
    pub person_id: Option<i64>,
    pub name: String,
    pub code: String,
    pub agency: String,
    pub vessel_id: Option<i64>,
    pub vessel: String,
    pub rank: String,
    pub seat: i64,
    pub on: Day,
    pub due: Option<Day>,
    pub off: Option<Day>,
    pub status: String,
    pub prev: Option<i64>,
    pub rev: i64,
}

impl Stint {
    pub fn is(&self, status: &str) -> bool {
        self.status == status
    }
    /// Of stays that begin on the same day.
    fn order(&self) -> usize {
        ["done", "aboard", "planned"].iter().position(|s| *s == self.status).unwrap_or(3)
    }
}

pub struct CertType {
    pub id: i64,
    pub key: String,
    /// As the reader's language has it.
    pub name: String,
    pub kind: String,
    pub needed: String,
    pub rev: i64,
}

impl CertType {
    pub fn needed_for(&self, rank: &str) -> bool {
        self.needed == "all" || (self.needed == "officers" && rules::officer(rank))
    }
}

#[derive(Clone)]
pub struct Cert {
    pub id: i64,
    pub person_id: i64,
    pub type_id: i64,
    pub issued: Option<Day>,
    pub expires: Option<Day>,
    pub number: String,
    pub replaced_by: Option<i64>,
    pub rev: i64,
}

#[derive(Default)]
pub struct Check {
    pub items: Vec<(i64, Paper, Option<Day>)>,
}

impl Check {
    pub fn level(&self) -> &'static str {
        match self.items.iter().map(|i| i.1).min() {
            Some(Paper::None | Paper::Before) => "bad",
            Some(Paper::During) => "warn",
            _ => "ok",
        }
    }
}

pub struct Book {
    pub today: Day,
    /// How long a stay usually is, in months.
    pub months: u32,
    pub vessels: Vec<Vessel>,
    pub people: Vec<Person>,
    pub stints: Vec<Stint>,
    pub types: Vec<CertType>,
    pub certs: Vec<Cert>,
    copies: HashMap<i64, Vec<(i64, String, bool)>>,
    person_at: HashMap<i64, usize>,
    stint_at: HashMap<i64, usize>,
    next_at: HashMap<i64, usize>,
    certs_of: HashMap<i64, Vec<usize>>,
    stints_of: HashMap<i64, Vec<usize>>,
}

fn date(r: &Row, i: usize) -> rusqlite::Result<Option<Day>> {
    Ok(r.get::<_, Option<String>>(i)?.as_deref().and_then(day))
}

/// The name of a type in a language, for the ones a person has not renamed.
pub fn type_name(x: &Cx, lang: &str, key: &str, name: &str) -> String {
    if name.is_empty() { x.env.texts.t(lang, &format!("type.{key}"), &[]) } else { name.to_string() }
}

impl Book {
    pub fn load(x: &Cx) -> Out<Self> {
        let c = x.c;
        let mut vessels = all(c, "SELECT id, name, rev, sample FROM vessels", [], |r| {
            Ok(Vessel { id: r.get(0)?, name: r.get(1)?, rev: r.get(2)?, sample: r.get(3)?, seats: HashMap::new() })
        })?;
        vessels.sort_by_cached_key(|v| (natural(&v.name), v.id));
        for (id, rank, n) in
            all(c, "SELECT vessel_id, rank, n FROM seats", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?
        {
            if let Some(v) = vessels.iter_mut().find(|v| v.id == id) {
                v.seats.insert(rank, n.clamp(0, SEATS_TOP));
            }
        }
        let people = all(c, "SELECT id, code, name, name_en, rank, agency, nationality, born, rev, sample FROM people ORDER BY code", [], |r| {
            Ok(Person {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                name_en: r.get(3)?,
                rank: r.get(4)?,
                agency: r.get(5)?,
                nationality: r.get(6)?,
                born: date(r, 7)?,
                rev: r.get(8)?,
                sample: r.get(9)?,
            })
        })?;
        let mut stints = all(
            c,
            "SELECT id, person_id, person_name, person_code, agency, vessel_id, vessel_name, rank, seat, on_date, due, off_date, status, prev_id, rev FROM stints ORDER BY on_date, id",
            [],
            |r| {
                Ok(Stint {
                    id: r.get(0)?,
                    person_id: r.get(1)?,
                    name: r.get(2)?,
                    code: r.get(3)?,
                    agency: r.get(4)?,
                    vessel_id: r.get(5)?,
                    vessel: r.get(6)?,
                    rank: r.get(7)?,
                    seat: r.get(8)?,
                    on: date(r, 9)?.unwrap_or(x.today),
                    due: date(r, 10)?,
                    off: date(r, 11)?,
                    status: r.get(12)?,
                    prev: r.get(13)?,
                    rev: r.get(14)?,
                })
            },
        )?;
        stints.sort_by_key(|s| (s.on, s.order(), s.id));
        let types = all(c, "SELECT id, key, name, kind, needed, rev FROM cert_types ORDER BY id", [], |r| {
            let key = r.get::<_, Option<String>>(1)?.unwrap_or_default();
            Ok(CertType {
                id: r.get(0)?,
                name: type_name(x, &x.env.lang, &key, &r.get::<_, String>(2)?),
                key,
                kind: r.get(3)?,
                needed: r.get(4)?,
                rev: r.get(5)?,
            })
        })?;
        let certs = all(c, "SELECT id, person_id, type_id, issued, expires, number, replaced_by, rev FROM certs", [], |r| {
            Ok(Cert {
                id: r.get(0)?,
                person_id: r.get(1)?,
                type_id: r.get(2)?,
                issued: date(r, 3)?,
                expires: date(r, 4)?,
                number: r.get(5)?,
                replaced_by: r.get(6)?,
                rev: r.get(7)?,
            })
        })?;
        let mut copies: HashMap<i64, Vec<(i64, String, bool)>> = HashMap::new();
        for (cert, id, name, mime) in all(c, "SELECT cert_id, id, name, mime FROM copies ORDER BY id", [], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
        })? {
            copies.entry(cert).or_default().push((id, name, mime.starts_with("image/")));
        }
        let mut book = Book {
            today: x.today,
            months: x.env.months(),
            person_at: people.iter().enumerate().map(|(i, p)| (p.id, i)).collect(),
            stint_at: stints.iter().enumerate().map(|(i, s)| (s.id, i)).collect(),
            next_at: stints.iter().enumerate().filter_map(|(i, s)| Some((s.prev?, i))).collect(),
            certs_of: HashMap::new(),
            stints_of: HashMap::new(),
            vessels,
            people,
            stints,
            types,
            certs,
            copies,
        };
        for (i, c) in book.certs.iter().enumerate() {
            book.certs_of.entry(c.person_id).or_default().push(i);
        }
        for (i, s) in book.stints.iter().enumerate() {
            if let Some(p) = s.person_id {
                book.stints_of.entry(p).or_default().push(i);
            }
        }
        Ok(book)
    }

    // ---------- finding ----------
    pub fn vessel(&self, id: i64) -> Option<&Vessel> {
        self.vessels.iter().find(|v| v.id == id)
    }
    pub fn person(&self, id: i64) -> Option<&Person> {
        self.person_at.get(&id).map(|i| &self.people[*i])
    }
    pub fn stint(&self, id: i64) -> Option<&Stint> {
        self.stint_at.get(&id).map(|i| &self.stints[*i])
    }
    pub fn must_stint(&self, id: i64) -> Out<&Stint> {
        self.stint(id).ok_or_else(|| user("error.gone"))
    }
    pub fn cert_type(&self, id: i64) -> Option<&CertType> {
        self.types.iter().find(|t| t.id == id)
    }
    pub fn type_name(&self, id: i64) -> &str {
        self.cert_type(id).map_or("", |t| &t.name)
    }
    pub fn stints_of(&self, person: i64) -> impl Iterator<Item = &Stint> {
        self.stints_of.get(&person).into_iter().flatten().map(|i| &self.stints[*i])
    }
    /// With those a renewal took the place of.
    pub fn all_certs_of(&self, person: i64) -> impl Iterator<Item = &Cert> {
        self.certs_of.get(&person).into_iter().flatten().map(|i| &self.certs[*i])
    }
    pub fn certs_of(&self, person: i64) -> impl Iterator<Item = &Cert> {
        self.all_certs_of(person).filter(|c| c.replaced_by.is_none())
    }
    /// The one of a type that counts: the last to run out. One that never does is later than any day.
    pub fn best(&self, person: i64, type_id: i64) -> Option<&Cert> {
        self.certs_of(person).filter(|c| c.type_id == type_id).max_by_key(|c| (c.expires.is_none(), c.expires, c.id))
    }
    pub fn aboard(&self, person: i64) -> Option<&Stint> {
        self.stints_of(person).find(|s| s.is("aboard"))
    }
    pub fn status(&self, person: i64) -> &'static str {
        if self.aboard(person).is_some() {
            "aboard"
        } else if self.stints_of(person).any(|s| s.is("planned")) {
            "planned"
        } else {
            "idle"
        }
    }

    // ---------- seats ----------
    /// The seats of a rank, or as many as are in use when that is more.
    pub fn seats(&self, vessel: i64, rank: &str) -> i64 {
        let kept = self.vessel(vessel).and_then(|v| v.seats.get(rank).copied()).unwrap_or(0);
        kept.max(self.used(vessel, rank))
    }
    /// The highest seat somebody has or will have.
    pub fn used(&self, vessel: i64, rank: &str) -> i64 {
        self.stints.iter().filter(|s| s.vessel_id == Some(vessel) && s.rank == rank && !s.is("done")).map(|s| s.seat).max().unwrap_or(0)
    }
    pub fn seat_list(&self, vessel: i64) -> Vec<(&'static str, i64, i64)> {
        RANKS.iter().flat_map(|r| (1..=self.seats(vessel, r.0)).map(|n| (r.0, n, self.seats(vessel, r.0)))).collect()
    }
    /// Everyone who had, has or will have the seat, in their order.
    pub fn in_seat(&self, vessel: i64, rank: &str, seat: i64) -> Vec<&Stint> {
        self.stints.iter().filter(|s| s.vessel_id == Some(vessel) && s.rank == rank && s.seat == seat).collect()
    }
    pub fn holder(&self, vessel: i64, rank: &str, seat: i64) -> Option<&Stint> {
        self.stints.iter().find(|s| s.vessel_id == Some(vessel) && s.rank == rank && s.seat == seat && s.is("aboard"))
    }

    // ---------- stays ----------
    pub fn next(&self, s: &Stint) -> Option<&Stint> {
        self.next_at.get(&s.id).map(|i| &self.stints[*i])
    }
    pub fn prev(&self, s: &Stint) -> Option<&Stint> {
        self.stint(s.prev?)
    }
    pub fn end(&self, s: &Stint) -> Option<Day> {
        rules::end(s.off, s.due, self.next(s).map(|n| n.on))
    }
    pub fn late(&self, s: &Stint) -> i64 {
        self.end(s).filter(|_| s.is("aboard")).map_or(0, |e| rules::between(e, self.today).max(0))
    }
    /// The end of the work contract that is in force on a day, with its renewals.
    pub fn contract_end(&self, person: i64, on: Day) -> Option<Day> {
        let is = |c: &&Cert| self.cert_type(c.type_id).is_some_and(|t| t.kind == "contract");
        let all: Vec<&Cert> = self.all_certs_of(person).filter(is).collect();
        let start = |c: &Cert| {
            let mut first = c.issued;
            let mut at = c.id;
            while let Some(old) = all.iter().find(|o| o.replaced_by == Some(at) && o.id != at) {
                first = first.min(old.issued).or(first);
                at = old.id;
            }
            first
        };
        all.iter().filter(|c| c.replaced_by.is_none() && start(c).is_some_and(|s| s <= on)).filter_map(|c| c.expires).filter(|e| *e >= on).max()
    }
    /// 7. When a stay is taken to end: its own day, else the contract's, else after the usual time.
    pub fn assumed_end(&self, person: i64, on: Day, due: Option<Day>) -> Day {
        due.or_else(|| self.contract_end(person, on)).unwrap_or_else(|| rules::fill(on, self.months))
    }
    pub fn check(&self, person: i64, rank: &str, on: Day, end: Day) -> Check {
        let mut items: Vec<(i64, Paper, Option<Day>)> = self
            .types
            .iter()
            .filter_map(|t| match self.best(person, t.id) {
                Some(c) => Some((t.id, rules::paper(c.expires, on, end), c.expires)),
                None => t.needed_for(rank).then_some((t.id, Paper::None, None)),
            })
            .collect();
        items.sort_by_key(|i| (i.1, i.2.is_none(), i.2));
        Check { items }
    }
    pub fn check_stint(&self, s: &Stint) -> Option<Check> {
        let p = s.person_id?;
        Some(self.check(p, &s.rank, s.on, self.assumed_end(p, s.on, self.end(s))))
    }
    /// 8. Days since this person last left a ship. `None`: never aboard.
    pub fn rest(&self, person: i64) -> Option<i64> {
        if self.aboard(person).is_some() {
            return Some(0);
        }
        self.stints_of(person).filter_map(|s| s.off).max().map(|d| rules::between(d, self.today).max(0))
    }

    // ---------- as the screen reads it ----------
    pub fn check_json(&self, c: &Check) -> Value {
        let items: Vec<Value> =
            c.items.iter().map(|(t, state, e)| json!({ "type": self.type_name(*t), "state": state.key(), "expires": iso_or(*e) })).collect();
        json!({ "level": c.level(), "items": items })
    }
    pub fn copies(&self, cert: i64) -> Vec<Value> {
        self.copies.get(&cert).into_iter().flatten().map(|(id, name, image)| json!({ "id": id, "name": name, "image": image })).collect()
    }
    pub fn copy_count(&self, cert: i64) -> usize {
        self.copies.get(&cert).map_or(0, Vec::len)
    }
    pub fn next_json(&self, s: Option<&Stint>) -> Value {
        let Some(n) = s else { return Value::Null };
        let before = self.prev(n).filter(|p| !p.is("done"));
        let warn =
            self.check_stint(n).is_some_and(|c| c.level() != "ok") || n.person_id.and_then(|p| self.person(p)).is_some_and(|p| p.rank != n.rank);
        json!({ "id": n.id, "rev": n.rev, "person_id": n.person_id, "code": n.code, "name": n.name, "agency": n.agency, "on": iso(n.on), "due": iso_or(n.due),
            "gap": before.and_then(|p| self.end(p)).map(|e| rules::between(e, n.on)), "warn": warn })
    }
}

/// `Ship 2` before `Ship 10`.
pub fn natural(name: &str) -> String {
    let mut out = String::new();
    let mut digits = String::new();
    for c in name.to_lowercase().chars().chain(['\0']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            out += &format!("{:0>12}", digits.trim_start_matches('0'));
            digits.clear();
        }
        out.push(c);
    }
    out
}
