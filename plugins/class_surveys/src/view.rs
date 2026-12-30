//! Everything there is, read once in one transaction, and the answers the screens and tools are given from it.
use crate::dates::{self, Day};
use crate::rpc::{Out, Rpc, user};
use crate::store::{Booking, Cert, File, Fleet, Item, Port, Vessel, json_day, rows};
use crate::text::Texts;
use crate::{db, names, rules};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

const FIRST: usize = 6;
const HOME_BOOKINGS: usize = 5;

/// What the settings panel changes.
#[derive(Clone, Debug)]
pub struct Prefs {
    pub soon: i64,
    pub notify: bool,
    /// Reasons that are off, of `REASONS`.
    pub off: Vec<&'static str>,
    pub before: Vec<i64>,
    pub at: String,
    pub fleet: Option<i64>,
    pub company: String,
}

pub const REASONS: [&str; 6] = ["opens", "days", "overdue", "attend", "passed", "group"];

impl Prefs {
    pub fn read(c: &Connection) -> Out<Self> {
        let v = db::setting(c, "prefs")?;
        let before = v["before"].as_array().map_or_else(
            || vec![90, 60, 30, 7],
            |a| a.iter().filter_map(Value::as_i64).collect(),
        );
        Ok(Prefs {
            soon: v["soon"].as_i64().unwrap_or(30),
            notify: v["notify"].as_bool().unwrap_or(true),
            off: REASONS
                .into_iter()
                .filter(|r| v[*r].as_bool() == Some(false))
                .collect(),
            before,
            at: v["at"].as_str().unwrap_or("09:00").into(),
            fleet: v["fleet"].as_i64(),
            company: v["company"].as_str().unwrap_or_default().into(),
        })
    }

    pub fn json(&self) -> Value {
        let mut out = json!({ "soon": self.soon, "notify": self.notify, "before": self.before, "at": self.at, "fleet": self.fleet, "company": self.company });
        for r in REASONS {
            out[r] = json!(!self.off.contains(&r));
        }
        out
    }
}

pub struct Book<'a> {
    pub today: Day,
    pub rev: i64,
    pub prefs: Prefs,
    /// The fleet the screen follows.
    pub picked: Option<i64>,
    texts: &'a Texts,
    lang: &'a str,
    pub vessels: BTreeMap<i64, Vessel>,
    pub certs: BTreeMap<i64, Cert>,
    pub items: BTreeMap<i64, Item>,
    pub bookings: BTreeMap<i64, Booking>,
    pub ports: Vec<Port>,
    pub fleets: Vec<Fleet>,
    pub files: HashMap<i64, Vec<File>>,
    of_cert: HashMap<i64, Vec<i64>>,
    /// Item ids of each booking.
    in_booking: HashMap<i64, Vec<i64>>,
    /// The open booking an item is in.
    open_in: HashMap<i64, i64>,
    /// What is left to do for each owner, the most urgent first. None is the company.
    left: HashMap<Option<i64>, Vec<i64>>,
}

fn by_id<T>(list: Vec<T>, id: impl Fn(&T) -> i64) -> BTreeMap<i64, T> {
    list.into_iter().map(|x| (id(&x), x)).collect()
}

impl<'a> Book<'a> {
    pub fn read(c: &Connection, today: Day, texts: &'a Texts, lang: &'a str) -> Out<Self> {
        let mut files: HashMap<i64, Vec<File>> = HashMap::new();
        for f in rows::<File>(c, "ORDER BY id", [])? {
            files.entry(f.cert).or_default().push(f);
        }
        let mut in_booking: HashMap<i64, Vec<i64>> = HashMap::new();
        let pairs = db::all(
            c,
            "SELECT booking_id, item_id FROM booking_items ORDER BY id",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )?;
        for (booking, item) in pairs {
            in_booking.entry(booking).or_default().push(item);
        }
        let mut book = Book {
            today,
            rev: db::rev(c)?,
            prefs: Prefs::read(c)?,
            picked: db::setting(c, "fleet")?.as_i64(),
            texts,
            lang,
            vessels: by_id(rows(c, "", [])?, |x: &Vessel| x.id),
            certs: by_id(rows(c, "", [])?, |x: &Cert| x.id),
            items: by_id(rows(c, "", [])?, |x: &Item| x.id),
            bookings: by_id(rows(c, "", [])?, |x: &Booking| x.id),
            ports: rows(c, "ORDER BY arrive, depart, id", [])?,
            fleets: rows(c, "ORDER BY id", [])?,
            files,
            of_cert: HashMap::new(),
            in_booking,
            open_in: HashMap::new(),
            left: HashMap::new(),
        };
        let have =
            |id: &Option<i64>, fleets: &[Fleet]| id.filter(|f| fleets.iter().any(|x| x.id == *f));
        book.picked = have(&book.picked, &book.fleets);
        book.prefs.fleet = have(&book.prefs.fleet, &book.fleets);
        for b in book.bookings.values().filter(|b| b.is_open()) {
            for i in book.in_booking.get(&b.id).into_iter().flatten() {
                book.open_in.insert(*i, b.id);
            }
        }
        for i in book.items.values() {
            if let Some(c) = i.cert {
                book.of_cert.entry(c).or_default().push(i.id);
            }
        }
        let mut left: HashMap<Option<i64>, Vec<i64>> = HashMap::new();
        for i in book
            .items
            .values()
            .filter(|i| i.is_left() && book.is_current(i))
        {
            left.entry(i.vessel).or_default().push(i.id);
        }
        for list in left.values_mut() {
            list.sort_by_key(|id| book.urgency(&book.items[id]));
        }
        book.left = left;
        Ok(book)
    }

    // ---------- names ----------
    pub fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }

    /// The made-up company has a made-up name until the person writes theirs.
    pub fn company(&self) -> String {
        if !self.prefs.company.is_empty() {
            self.prefs.company.clone()
        } else if self.certs.values().any(|c| c.vessel.is_none() && c.sample) {
            self.t("sample.company")
        } else {
            String::new()
        }
    }

    pub fn owner_name(&self, vessel: Option<i64>) -> String {
        match vessel {
            Some(v) => self
                .vessels
                .get(&v)
                .map(|v| v.name.clone())
                .unwrap_or_default(),
            None => Some(self.company())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| self.t("common.company")),
        }
    }

    pub fn cert_name(&self, c: &Cert) -> String {
        names::cert(self.texts, self.lang, &c.kind, c.custom.as_deref())
    }

    pub fn item_name(&self, i: &Item) -> String {
        names::item(self.texts, self.lang, &i.kind, i.nth, i.name.as_deref())
    }

    /// The certificate's name before the item's.
    pub fn title(&self, i: &Item) -> String {
        let cert = i
            .cert
            .and_then(|c| self.certs.get(&c))
            .map(|c| self.cert_name(c));
        names::full(self.texts, self.lang, cert.as_deref(), &self.item_name(i))
    }

    pub fn booking_name(&self, b: &Booking) -> String {
        let day = b.attend.map(dates::write).unwrap_or_default();
        format!("{} {day}", self.owner_name(b.vessel))
            .trim_end()
            .to_string()
    }

    // ---------- states ----------
    /// An item of a certificate that has a newer version no longer counts.
    pub fn is_current(&self, i: &Item) -> bool {
        i.cert
            .and_then(|c| self.certs.get(&c))
            .is_none_or(|c| c.newer.is_none())
    }

    pub fn state(&self, i: &Item) -> &'static str {
        if i.is_left() {
            rules::state(self.today, self.prefs.soon, i.opens, i.due, i.gap)
        } else {
            "later"
        }
    }

    fn urgency(&self, i: &Item) -> (usize, Option<Day>, i64) {
        (rules::rank(self.state(i)), i.due, i.id)
    }

    /// What is left to do for a vessel, or for the company, the most urgent first.
    pub fn left(&self, vessel: Option<i64>) -> Vec<&Item> {
        self.left
            .get(&vessel)
            .into_iter()
            .flatten()
            .map(|i| &self.items[i])
            .collect()
    }

    pub fn owner_state(&self, vessel: Option<i64>) -> &'static str {
        self.left(vessel).first().map_or("none", |i| self.state(i))
    }

    fn cert_items(&self, cert: i64) -> Vec<&Item> {
        let mut list: Vec<&Item> = self
            .of_cert
            .get(&cert)
            .into_iter()
            .flatten()
            .map(|i| &self.items[i])
            .collect();
        list.sort_by_key(|i| (i.due, i.id));
        list
    }

    pub fn open_booking(&self, item: i64) -> Option<&Booking> {
        self.open_in.get(&item).and_then(|b| self.bookings.get(b))
    }

    pub fn booking_items(&self, booking: i64) -> Vec<&Item> {
        let mut list: Vec<&Item> = self
            .in_booking
            .get(&booking)
            .into_iter()
            .flatten()
            .filter_map(|i| self.items.get(i))
            .collect();
        list.sort_by_key(|i| (i.due.is_none(), i.due, i.id));
        list
    }

    // ---------- one record ----------
    pub fn vessel_json(&self, v: &Vessel) -> Value {
        json!({ "id": v.id, "rev": v.rev, "name": v.name, "imo": v.imo, "kind": v.kind, "class": v.class, "flag": v.flag, "built": json_day(v.built), "gt": v.gt, "note": v.note, "sample": v.sample })
    }

    pub fn item_json(&self, i: &Item) -> Value {
        let cert = i.cert.and_then(|c| self.certs.get(&c));
        let audit = i.kind.starts_with("audit") || cert.is_some_and(|c| rules::kind(&c.kind).audit);
        json!({
            "id": i.id, "rev": i.rev, "vessel": i.vessel, "vessel_name": self.owner_name(i.vessel),
            "cert": i.cert, "cert_name": cert.map(|c| self.cert_name(c)), "kind": i.kind, "name": self.item_name(i),
            "audit": audit, "renewal": i.kind == "renewal", "opens": json_day(i.opens), "base": json_day(i.base), "due": json_day(i.due),
            "windows": self.windows(i), "gap": i.gap.map(|(a, b)| [dates::write(a), dates::write(b)]), "state": self.state(i),
            "left": i.due.filter(|_| i.is_left()).map(|d| dates::left(self.today, d)),
            "booking": self.open_booking(i.id).map(|b| json!({ "id": b.id, "status": b.status })),
            "manual": i.manual, "recheck": i.recheck, "handled": i.handled, "done_on": json_day(i.done_on), "repeat": i.repeat, "sample": i.sample
        })
    }

    /// The windows still to come. What is written as one span would hide the rest between two.
    fn windows(&self, i: &Item) -> Vec<Value> {
        let mut all = rules::windows(i.opens, i.due, i.gap);
        if i.is_left() {
            all.retain(|w| w.1 == i.due || w.1.is_none_or(|d| d >= self.today));
        }
        all.into_iter()
            .map(|(a, b)| json!([json_day(a), json_day(b)]))
            .collect()
    }

    /// With the fields only its own panel has.
    pub fn item_full(&self, i: &Item) -> Value {
        let mut out = self.item_json(i);
        out["last_on"] = json_day(i.last_on);
        out["gap_from"] = json_day(i.gap.map(|g| g.0));
        out["gap_to"] = json_day(i.gap.map(|g| g.1));
        out
    }

    pub fn items_json(&self, list: &[&Item]) -> Vec<Value> {
        list.iter().map(|i| self.item_json(i)).collect()
    }

    pub fn cert_json(&self, c: &Cert) -> Value {
        let old = c.newer.is_some();
        let state = if old {
            "none"
        } else {
            self.cert_items(c.id)
                .into_iter()
                .filter(|i| i.is_left())
                .map(|i| self.state(i))
                .min_by_key(|s| rules::rank(s))
                .unwrap_or("none")
        };
        let end = c.extended.or(c.expires);
        json!({
            "id": c.id, "rev": c.rev, "vessel": c.vessel, "vessel_name": self.owner_name(c.vessel), "kind": c.kind, "name": self.cert_name(c),
            "number": c.number, "issuer": c.issuer, "form": c.form, "issued": json_day(c.issued), "expires": json_day(c.expires), "extended": json_day(c.extended),
            "state": state, "left": end.map(|d| dates::left(self.today, d)), "files": self.files.get(&c.id).map_or(0, Vec::len), "old": old, "sample": c.sample
        })
    }

    pub fn cert_full(&self, c: &Cert) -> Value {
        let mut out = self.cert_json(c);
        out["note"] = json!(c.note);
        out["custom"] = json!(c.custom);
        out["cycle"] = json_day(c.cycle);
        out["cycle_shown"] = json!(c.terms().cycle_shown());
        out
    }

    pub fn port_json(&self, p: &Port) -> Value {
        json!({ "id": p.id, "rev": p.rev, "vessel": p.vessel, "port": p.port, "arrive": dates::write(p.arrive), "depart": dates::write(p.depart), "note": p.note })
    }

    pub fn booking_json(&self, b: &Booking) -> Value {
        json!({
            "id": b.id, "rev": b.rev, "vessel": b.vessel, "vessel_name": self.owner_name(b.vessel), "items": self.items_json(&self.booking_items(b.id)),
            "office": b.office, "port": b.port, "arrive": json_day(b.arrive), "depart": json_day(b.depart), "attend": json_day(b.attend), "attend_end": json_day(b.attend_end),
            "time": b.time, "status": b.status, "mail_to": b.mail_to, "note": b.note, "sample": b.sample
        })
    }

    pub fn booking_full(&self, b: &Booking) -> Value {
        let mut out = self.booking_json(b);
        out["subject"] = json!(b.subject);
        out["body"] = json!(b.body);
        out["letter_lang"] = json!(b.letter_lang);
        out["letter_edited"] = json!(b.letter_edited);
        out["prep"] = b.prep.clone();
        out
    }

    pub fn fleet_json(&self, f: &Fleet) -> Value {
        let mine: Vec<i64> = f
            .vessels
            .iter()
            .copied()
            .filter(|v| self.vessels.contains_key(v))
            .collect();
        json!({ "id": f.id, "rev": f.rev, "name": f.name, "n": mine.len(), "vessels": mine })
    }

    pub fn files_json(&self, cert: i64) -> Vec<Value> {
        let image = |name: &str| {
            let ext = name.rsplit('.').next().unwrap_or_default().to_lowercase();
            ["png", "jpg", "jpeg", "gif", "webp"].contains(&&*ext)
        };
        self.files
            .get(&cert)
            .into_iter()
            .flatten()
            .map(|f| json!({ "id": f.id, "name": f.name, "size": f.size, "image": image(&f.name) }))
            .collect()
    }

    // ---------- lists ----------
    /// The vessels of a fleet, or every one of them. None: no fleet is picked.
    pub fn scope(&self, fleet: Option<i64>) -> Scope {
        Scope(
            fleet
                .and_then(|f| self.fleets.iter().find(|x| x.id == f))
                .map(|f| f.vessels.iter().copied().collect()),
        )
    }

    pub fn vessels_in(&self, scope: &Scope) -> Vec<&Vessel> {
        let mut list: Vec<&Vessel> = self
            .vessels
            .values()
            .filter(|v| scope.has(Some(v.id)))
            .collect();
        list.sort_by_cached_key(|v| (v.name.to_lowercase(), v.id));
        list
    }

    /// The latest visit first; those without a day on top.
    pub fn bookings_in(&self, scope: &Scope) -> Vec<&Booking> {
        let mut list: Vec<&Booking> = self
            .bookings
            .values()
            .filter(|b| scope.has(b.vessel))
            .collect();
        list.sort_by_key(|b| (b.attend.is_some(), Reverse(b.attend), Reverse(b.id)));
        list
    }

    /// The first to end on top; those without an end last.
    pub fn certs_in(&self, scope: &Scope, old: bool) -> Vec<&Cert> {
        let mut list: Vec<&Cert> = self
            .certs
            .values()
            .filter(|c| scope.has(c.vessel) && (old || c.newer.is_none()))
            .collect();
        list.sort_by_key(|c| {
            let end = c.extended.or(c.expires);
            (end.is_none(), end, c.id)
        });
        list
    }

    fn company_set(&self) -> bool {
        self.certs.values().any(|c| c.vessel.is_none())
            || self.items.values().any(|i| i.vessel.is_none())
            || self.bookings.values().any(|b| b.vessel.is_none())
    }

    // ---------- what each screen reads ----------
    pub fn shell(&self, unread: i64) -> Value {
        let mut seen = HashSet::new();
        let mut offices: Vec<&Booking> = self
            .bookings
            .values()
            .filter(|b| !b.office.is_empty())
            .collect();
        offices.reverse();
        let offices: Vec<&String> = offices
            .into_iter()
            .map(|b| &b.office)
            .filter(|o| seen.insert(*o))
            .collect();
        let vessels: Vec<Value> = self
            .vessels_in(&Scope(None))
            .iter()
            .map(|v| json!({ "id": v.id, "name": v.name, "kind": v.kind }))
            .collect();
        json!({
            "rev": self.rev, "today": dates::write(self.today), "total": self.vessels.len(), "company_set": self.company_set(), "company": self.company(),
            "fleet": self.picked, "fleets": self.fleets.iter().map(|f| self.fleet_json(f)).collect::<Vec<_>>(), "unread": unread, "soon": self.prefs.soon,
            "sample": self.sample(), "offices": offices, "vessels": vessels
        })
    }

    /// None when nothing made up is there. `mine`: what the person added to the made-up vessels.
    fn sample(&self) -> Value {
        let n = |it: usize| it as i64;
        let vessels = n(self.vessels.values().filter(|x| x.sample).count());
        let certs = n(self.certs.values().filter(|x| x.sample).count());
        let bookings = n(self.bookings.values().filter(|x| x.sample).count());
        let loose = self.items.values().any(|x| x.sample) || self.fleets.iter().any(|x| x.sample);
        if vessels + certs + bookings == 0 && !loose {
            return Value::Null;
        }
        json!({ "vessels": vessels, "certs": certs, "bookings": bookings, "mine": self.mine_on_sample() })
    }

    pub fn mine_on_sample(&self) -> i64 {
        let on = |v: Option<i64>| {
            v.and_then(|v| self.vessels.get(&v))
                .is_some_and(|v| v.sample)
        };
        let certs = self
            .certs
            .values()
            .filter(|x| !x.sample && on(x.vessel))
            .count();
        let items = self
            .items
            .values()
            .filter(|x| !x.sample && x.cert.is_none() && on(x.vessel))
            .count();
        let bookings = self
            .bookings
            .values()
            .filter(|x| !x.sample && on(x.vessel))
            .count();
        let ports = self
            .ports
            .iter()
            .filter(|x| !x.sample && on(Some(x.vessel)))
            .count();
        (certs + items + bookings + ports) as i64
    }

    pub fn home(&self, fleet: Option<i64>) -> Value {
        let scope = self.scope(fleet);
        let vessels = self.vessels_in(&scope);
        let mut counts = json!({ "overdue": 0, "soon": 0, "due": 0, "later": 0, "none": 0 });
        for v in &vessels {
            let s = self.owner_state(Some(v.id));
            counts[s] = json!(counts[s].as_i64().unwrap_or(0) + 1);
        }
        let asked = |status: &str| {
            let of = self
                .bookings
                .values()
                .filter(|b| b.status == status && scope.has(b.vessel));
            of.filter_map(|b| b.vessel).collect::<HashSet<_>>().len()
        };
        let mine = self.left(None);
        let warn = mine.iter().any(|i| {
            let doc = i
                .cert
                .and_then(|c| self.certs.get(&c))
                .is_some_and(|c| c.kind == "doc");
            doc && self.state(i) == "overdue"
        });
        let company = (!mine.is_empty())
            .then(|| json!({ "name": self.owner_name(None), "state": self.owner_state(None), "warn": warn }));
        let mut first = mine;
        for v in &vessels {
            first.extend(self.left(Some(v.id)));
        }
        first.retain(|i| i.due.is_some());
        first.sort_by_key(|i| self.urgency(i));
        first.truncate(FIRST);
        let bookings = self.bookings_in(&scope);
        json!({
            "total": vessels.len(), "counts": counts, "requested": asked("requested"), "ongoing": asked("ongoing"), "company": company, "first": self.items_json(&first),
            "bookings": bookings.iter().take(HOME_BOOKINGS).map(|b| self.booking_json(b)).collect::<Vec<_>>(), "bookings_total": bookings.len()
        })
    }

    pub fn schedule(&self, fleet: Option<i64>) -> Value {
        let mut out = vec![];
        let mut late: Vec<&Item> = vec![];
        let mut row = |id: Value, vessel: Option<i64>| {
            let items = self.left(vessel);
            late.extend(items.iter().filter(|i| self.state(i) == "overdue"));
            let ports: Vec<Value> = self
                .ports
                .iter()
                .filter(|p| Some(p.vessel) == vessel)
                .map(|p| self.port_json(p))
                .collect();
            out.push(json!({ "id": id, "name": self.owner_name(vessel), "state": self.owner_state(vessel), "items": self.items_json(&items), "ports": ports }));
        };
        for v in self.vessels_in(&self.scope(fleet)) {
            row(json!(v.id), Some(v.id));
        }
        if !self.left(None).is_empty() {
            row(json!("company"), None);
        }
        late.sort_by_key(|i| (i.due, i.id));
        json!({ "rows": out, "late": self.items_json(&late) })
    }

    pub fn vessel_row(&self, v: &Vessel) -> Value {
        let mut out = self.vessel_json(v);
        let statuses: Vec<&str> = self
            .bookings
            .values()
            .filter(|b| b.vessel == Some(v.id) && b.is_open())
            .map(|b| &*b.status)
            .collect();
        out["state"] = json!(self.owner_state(Some(v.id)));
        out["next"] = json!(
            self.left(Some(v.id))
                .iter()
                .find(|i| i.due.is_some())
                .map(|i| self.item_json(i))
        );
        out["booking"] = json!(
            ["ongoing", "requested"]
                .into_iter()
                .find(|s| statuses.contains(s))
        );
        out
    }

    pub fn vessel(&self, owner: Option<i64>) -> Rpc {
        let vessel = match owner {
            Some(id) => self.vessel_json(self.vessels.get(&id).ok_or_else(|| user("error.gone"))?),
            None => json!({ "id": "company", "rev": null, "name": self.owner_name(None) }),
        };
        let mut done: Vec<&Item> = self
            .items
            .values()
            .filter(|i| i.vessel == owner && matches!(&*i.handled, "done" | "covered"))
            .collect();
        done.sort_by_key(|i| (Reverse(i.done_on.or(i.due)), i.id));
        // Their days are written in the panel of their certificate, so the certificates are named.
        let mut norecord: BTreeMap<i64, usize> = BTreeMap::new();
        for i in self.items.values() {
            if let Some(c) = i
                .cert
                .filter(|_| i.vessel == owner && i.handled == "norecord" && self.is_current(i))
            {
                *norecord.entry(c).or_default() += 1;
            }
        }
        let norecord: Vec<Value> = norecord
            .into_iter()
            .map(|(c, n)| json!({ "cert": c, "name": self.cert_name(&self.certs[&c]), "n": n }))
            .collect();
        let certs: Vec<Value> = self
            .certs_in(&Scope(None), false)
            .iter()
            .filter(|c| c.vessel == owner)
            .map(|c| self.cert_json(c))
            .collect();
        let ports: Vec<Value> = self
            .ports
            .iter()
            .filter(|p| Some(p.vessel) == owner)
            .map(|p| self.port_json(p))
            .collect();
        let bookings: Vec<Value> = self
            .bookings_in(&Scope(None))
            .iter()
            .filter(|b| b.vessel == owner)
            .map(|b| self.booking_json(b))
            .collect();
        Ok(json!({
            "vessel": vessel, "state": self.owner_state(owner), "items": self.items_json(&self.left(owner)), "done": self.items_json(&done),
            "norecord": norecord, "certs": certs, "ports": ports, "bookings": bookings
        }))
    }

    pub fn item(&self, id: i64) -> Rpc {
        let i = self.items.get(&id).ok_or_else(|| user("error.gone"))?;
        let bookings: Vec<Value> = self
            .bookings_in(&Scope(None))
            .iter()
            .filter(|b| self.in_booking.get(&b.id).is_some_and(|l| l.contains(&id)))
            .map(|b| self.booking_json(b))
            .collect();
        let cert = i
            .cert
            .and_then(|c| self.certs.get(&c))
            .map(|c| self.cert_json(c));
        Ok(json!({ "item": self.item_full(i), "cert": cert, "bookings": bookings }))
    }

    /// The windows that were closed when the certificate was written down and that nobody gave a day for.
    pub fn past(&self, cert: i64) -> Vec<Value> {
        self.cert_items(cert)
            .into_iter()
            .filter(|i| i.handled == "norecord")
            .map(|i| json!({ "key": i.key(), "name": self.item_name(i), "opens": json_day(i.opens), "due": json_day(i.due), "windows": self.windows(i), "done_on": null }))
            .collect()
    }

    pub fn cert_left(&self, cert: i64) -> Vec<Value> {
        let list: Vec<&Item> = self
            .cert_items(cert)
            .into_iter()
            .filter(|i| i.is_left())
            .collect();
        self.items_json(&list)
    }

    pub fn cert(&self, id: i64) -> Rpc {
        let c = self.certs.get(&id).ok_or_else(|| user("error.gone"))?;
        let mut older: Vec<&Cert> = vec![];
        let mut ids = HashSet::from([id]);
        // Each version points at the one after it.
        while let Some(o) = self
            .certs
            .values()
            .find(|o| o.newer.is_some_and(|n| ids.contains(&n)) && !ids.contains(&o.id))
        {
            ids.insert(o.id);
            older.push(o);
        }
        older.sort_by_key(|o| Reverse((o.expires, o.issued, o.id)));
        let older: Vec<Value> = older.into_iter().map(|o| self.cert_json(o)).collect();
        Ok(
            json!({ "cert": self.cert_full(c), "items": self.cert_left(id), "past": self.past(id), "files": self.files_json(id), "older": older }),
        )
    }

    /// What the export writes for the picked certificates, in the order they were picked.
    pub fn cert_rows(&self, ids: &[i64]) -> Vec<Value> {
        let mut seen = HashSet::new();
        ids.iter()
            .filter(|id| seen.insert(**id))
            .filter_map(|id| self.certs.get(id))
            .map(|c| {
                let mut row = self.cert_json(c);
                let files = self.files.get(&c.id).into_iter().flatten();
                row["file_rows"] = files
                    .map(|f| json!({ "name": f.name, "path": f.path }))
                    .collect();
                row
            })
            .collect()
    }
}

/// Which vessels a screen follows. The company belongs to no fleet.
pub struct Scope(Option<HashSet<i64>>);

impl Scope {
    pub fn all() -> Self {
        Scope(None)
    }

    pub fn has(&self, vessel: Option<i64>) -> bool {
        match (&self.0, vessel) {
            (None, _) => true,
            (Some(set), Some(v)) => set.contains(&v),
            (Some(_), None) => false,
        }
    }
}

impl Book<'_> {
    /// The names and dates a letter or a list for the crew is written from.
    pub fn facts(&self, draft: &Value) -> Rpc {
        let vessel = match draft["vessel"].as_i64() {
            Some(id) => Some(self.vessels.get(&id).ok_or_else(|| user("error.gone"))?),
            None => None,
        };
        let ids = draft["items"].as_array().into_iter().flatten();
        let mut items: Vec<&Item> = ids.filter_map(|i| self.items.get(&i.as_i64()?)).collect();
        items.sort_by_key(|i| (i.due.is_none(), i.due, i.id));
        // A letter names the window of the visit it asks for.
        let visit = ["attend", "arrive"]
            .iter()
            .find_map(|k| dates::read(draft[*k].as_str()?));
        let visit = visit.unwrap_or(self.today);
        let lines: Vec<Value> = items
            .into_iter()
            .map(|i| {
                let (opens, due) = rules::window_on(visit, i.opens, i.due, i.gap);
                let cert = i.cert.and_then(|c| self.certs.get(&c));
                json!({ "cert_kind": cert.map(|c| &c.kind), "custom": cert.and_then(|c| c.custom.as_ref()), "kind": i.kind, "nth": i.nth, "name": i.name, "opens": json_day(opens), "due": json_day(due) })
            })
            .collect();
        let mut out = json!({
            "vessel": vessel.map(|v| json!({ "name": v.name, "imo": v.imo, "kind": v.kind, "class": v.class, "flag": v.flag, "note": v.note })),
            "company": self.owner_name(None), "items": lines
        });
        for k in [
            "office",
            "port",
            "arrive",
            "depart",
            "attend",
            "attend_end",
            "time",
            "note",
        ] {
            out[k] = draft[k].clone();
        }
        Ok(out)
    }
}
