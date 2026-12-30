//! Made-up data to look around in. Every day in it is counted from today, so the states come out the same whenever it is loaded.
use crate::dates::{self, Day, add};
use crate::notices::{self, Notice, mark_of};
use crate::plan;
use crate::rpc::{Out, Rpc, user};
use crate::store::{Change, Item, get, json_day, rows};
use crate::work::{self, Reach};
use chrono::Duration;
use serde_json::{Value, json};

const FLEET: [(&str, i64); 8] = [
    ("bulk", 81_000),
    ("bulk", 63_000),
    ("bulk", 82_000),
    ("container", 52_000),
    ("container", 66_000),
    ("tanker", 57_000),
    ("tanker", 57_500),
    ("offshore", 3_200),
];

struct Maker<'a, 'b> {
    x: &'a Change<'b>,
    vessels: Vec<i64>,
    number: std::cell::Cell<i64>,
}

impl Maker<'_, '_> {
    fn on(&self, days: i64) -> Day {
        self.x.today + Duration::days(days)
    }

    fn list(&self, key: &str) -> Vec<String> {
        let text = self.x.texts.t(self.x.lang, key, &[]);
        text.split('|').map(|s| s.trim().to_string()).collect()
    }

    /// The `n`th of a list of words, counted from zero.
    fn word(&self, key: &str, n: usize) -> String {
        self.list(key).get(n).cloned().unwrap_or_default()
    }

    fn cert(
        &self,
        vessel: Option<usize>,
        kind: &str,
        issued: Day,
        expires: Option<Day>,
    ) -> Out<i64> {
        let number = self.number.get();
        self.number.set(number + 37);
        let issuer = if kind == "sanitation" {
            "sample.issuer"
        } else {
            "sample.class"
        };
        let args = json!({
            "vessel": vessel.map(|v| self.vessels[v]), "kind": kind, "number": format!("EX-{number}"), "issuer": self.word(issuer, 0),
            "issued": dates::write(issued), "expires": json_day(expires), "sure": true
        });
        let id = work::cert(self.x, &args)?["id"]
            .as_i64()
            .ok_or_else(|| user("error.failed"))?;
        self.finish_past(id)?;
        Ok(id)
    }

    /// Every window that is closed already was done in time.
    fn finish_past(&self, cert: i64) -> Out<()> {
        let mut items: Vec<Item> = rows(
            self.x.c,
            "WHERE cert_id = ?1 AND handled = 'norecord'",
            [cert],
        )?;
        items.sort_by_key(|i| !i.is_mid());
        for i in items {
            // The intermediate one before it may have stood in for this one.
            let Some(i) = get::<Item>(self.x.c, i.id)?.filter(|i| i.handled == "norecord") else {
                continue;
            };
            let days = if i.is_mid() { 15 } else { -10 };
            let done = i.base.map(|b| b + Duration::days(days));
            self.x.update(
                "items",
                i.id,
                &[("handled", json!("done")), ("done_on", json_day(done))],
            )?;
            if let Some(d) = done.filter(|_| i.is_mid()) {
                work::cover(self.x, &i, d)?;
            }
        }
        Ok(())
    }

    /// Five years, of which the fourth yearly day is `days` from today.
    fn fourth(&self, vessel: usize, kind: &str, days: i64) -> Out<i64> {
        self.ends(vessel, kind, add(self.on(days), 12))
    }

    fn ends(&self, vessel: usize, kind: &str, expires: Day) -> Out<i64> {
        self.cert(Some(vessel), kind, add(expires, -60), Some(expires))
    }

    fn item(&self, cert: i64, kind: &str, nth: Option<i64>) -> Out<Item> {
        let list: Vec<Item> = rows(self.x.c, "WHERE cert_id = ?1", [cert])?;
        list.into_iter()
            .find(|i| i.kind == kind && i.nth == nth)
            .ok_or_else(|| user("error.failed"))
    }

    fn booking(
        &self,
        vessel: usize,
        item: i64,
        status: &str,
        attend: Option<Day>,
        place: usize,
        prep: Value,
    ) -> Out<i64> {
        let id = self.x.insert(
            "bookings",
            &[
                ("vessel_id", json!(self.vessels[vessel])),
                ("status", json!(status)),
                ("attend", json_day(attend)),
                ("prep", prep),
                ("office", json!(self.word("sample.offices", place))),
                ("port", json!(self.word("sample.ports", [0, 1, 3][place]))),
            ],
        )?;
        self.x.insert(
            "booking_items",
            &[("booking_id", json!(id)), ("item_id", json!(item))],
        )?;
        Ok(id)
    }
}

/// Does nothing when it is there already.
pub fn load(x: &Change) -> Rpc {
    let b = x.book()?;
    if b.vessels.values().any(|v| v.sample) || b.certs.values().any(|c| c.sample) {
        return Ok(json!({ "added": false }));
    }
    x.sample.set(true);
    let mut m = Maker {
        x,
        vessels: vec![],
        number: std::cell::Cell::new(30_142),
    };
    let names = m.list("sample.names");
    for (n, (kind, gt)) in FLEET.iter().enumerate() {
        let name = names
            .get(n)
            .cloned()
            .unwrap_or_else(|| format!("No. {}", n + 1));
        let note = if n == 2 {
            x.texts.t(x.lang, "sample.note", &[])
        } else {
            String::new()
        };
        let id = x.insert(
            "vessels",
            &[
                ("name", json!(name)),
                ("kind", json!(kind)),
                ("gt", json!(gt)),
                ("class", json!(m.word("sample.class", 0))),
                ("note", json!(note)),
            ],
        )?;
        m.vessels.push(id);
    }
    for (n, of) in [&m.vessels[..3], &m.vessels[5..7]].iter().enumerate() {
        x.insert(
            "fleets",
            &[
                ("name", json!(m.word("sample.fleets", n))),
                ("vessels", json!(of)),
            ],
        )?;
    }

    let line = m.ends(0, "load_line", add(m.on(-12), 21))?;
    let late = m.item(line, "annual", Some(3))?;
    x.update(
        "items",
        late.id,
        &[("handled", json!("open")), ("done_on", Value::Null)],
    )?;
    // What the late one can be done together with.
    m.fourth(0, "class", 35)?;
    m.fourth(0, "iopp", 35)?;
    m.fourth(0, "ispp", 230)?;
    m.cert(Some(0), "tonnage", add(x.today, -50), None)?;

    let health = m.cert(Some(1), "sanitation", add(m.on(13), -6), Some(m.on(13)))?;
    m.fourth(1, "class", 230)?;
    let dropped = m.fourth(1, "load_line", 230)?;

    m.fourth(2, "class", 20)?;
    m.fourth(2, "load_line", 20)?;
    let oil = m.fourth(2, "iopp", 20)?;
    m.cert(Some(2), "tonnage", add(x.today, -46), None)?;

    let class = m.ends(3, "class", m.on(62))?;
    m.fourth(3, "load_line", 240)?;

    m.fourth(4, "class", 150)?;
    let fifth = m.fourth(4, "load_line", 150)?;
    m.ends(4, "smc", add(m.on(150), 36))?;

    m.fourth(5, "class", 200)?;
    m.fourth(5, "load_line", 200)?;
    let last = json!({ "vessel": m.vessels[5], "kind": "bottom", "last_on": dates::write(add(x.today, -28)) });
    let bottom = work::item(x, &last)?["id"]
        .as_i64()
        .ok_or_else(|| user("error.failed"))?;

    let seventh = m.fourth(6, "class", 260)?;
    m.fourth(6, "load_line", 260)?;

    m.cert(Some(7), "tonnage", add(x.today, -30), None)?;
    m.cert(Some(7), "iee", add(x.today, -30), None)?;

    let doc = add(m.on(162), 36);
    m.cert(None, "doc", add(doc, -60), Some(doc))?;

    let ports = [
        (0, 0, 9, 11),
        (0, 3, 40, 42),
        (2, 1, 15, 17),
        (2, 0, 51, 54),
        (2, 2, 115, 118),
    ];
    for (vessel, place, from, to) in ports {
        x.insert(
            "ports",
            &[
                ("vessel_id", json!(m.vessels[vessel])),
                ("port", json!(m.word("sample.ports", place))),
                ("arrive", json_day(Some(m.on(from)))),
                ("depart", json_day(Some(m.on(to)))),
            ],
        )?;
    }

    let renewal = m.item(class, "renewal", None)?;
    let prep: Vec<Value> = [m.list("prep.all"), m.list("prep.renewal")]
        .concat()
        .iter()
        .take(5)
        .enumerate()
        .map(|(n, l)| json!({ "text": l, "done": n < 2 }))
        .collect();
    let none = || json!([]);
    // The oldest is written first: equal days are listed by the number.
    let gone = m.item(dropped, "annual", Some(2))?;
    m.booking(
        1,
        gone.id,
        "canceled",
        gone.base.map(|d| d - Duration::days(30)),
        0,
        none(),
    )?;
    for (vessel, cert, place) in [(2, oil, 1), (6, seventh, 2)] {
        let mid = m.item(cert, "intermediate", None)?;
        m.booking(vessel, mid.id, "done", mid.done_on, place, none())?;
    }
    m.booking(3, renewal.id, "ongoing", Some(m.on(22)), 1, json!(prep))?;
    m.booking(
        4,
        m.item(fifth, "annual", Some(4))?.id,
        "requested",
        Some(m.on(71)),
        0,
        none(),
    )?;
    m.booking(5, bottom, "requested", Some(m.on(160)), 2, none())?;

    bell(&m, &late, &m.item(health, "renewal", None)?, &renewal)?;
    Ok(json!({ "added": true }))
}

/// Five notices, with the marks the daily look would give them, so that it does not tell them again.
fn bell(m: &Maker, late: &Item, health: &Item, renewal: &Item) -> Out<()> {
    let x = m.x;
    let one = |why: &'static str, i: &Item, n: Option<i64>, day: Option<Day>| {
        let due = i.due.unwrap_or(x.today);
        let mark = mark_of(why, i, due) + if n.is_some() { ":30" } else { "" };
        let notice = Notice {
            mark,
            why,
            item: Some(i.id),
            booking: None,
            vessel: i.vessel,
            port: None,
            n,
            sample: true,
        };
        notices::add(x, &notice, day.unwrap_or(x.today))
    };
    one("opens", renewal, None, renewal.opens)?;
    let b = x.book()?;
    for (n, days) in [(0, -2), (2, -1)] {
        if let Some((port, can)) = plan::chance(&b, m.vessels[n], 60) {
            notices::add(
                x,
                &notices::group(m.vessels[n], true, port, &can),
                m.on(days),
            )?;
        }
    }
    one("days", health, Some(13), None)?;
    one("overdue", late, None, None)?;
    Ok(())
}

pub fn clear(x: &Change) -> Rpc {
    let b = x.book()?;
    let r = Reach::sample(&b);
    r.remove(x, &b)?;
    // Without the marks the same sample could not be told of again.
    for id in crate::db::all(x.c, "SELECT id FROM notices WHERE sample = 1", [], |r| {
        r.get(0)
    })? {
        x.delete("notices", id)?;
    }
    Ok(r.json(&b))
}
