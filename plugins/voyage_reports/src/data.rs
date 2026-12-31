//! Ships and reports as the rest of the plugin holds them, and what one voyage adds up to.
use crate::model::{self, Fields, Kind};
use plugin_kit::db;
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::{Connection, Result as Sql, Row};
use plugin_kit::serde_json::{self, Value};

#[derive(Debug, Clone, Hash)]
pub struct Ship {
    pub id: i64,
    pub name: String,
    pub short: String,
    pub company: String,
    pub imo: String,
    pub own: bool,
    pub numbering: String,
    /// mm
    pub pitch: Option<i64>,
    pub fuels: Vec<String>,
    pub mail_to: String,
    pub mail_lang: String,
    pub template_id: Option<i64>,
    pub master: String,
    pub chief: String,
    pub author: String,
    pub sample: bool,
}

pub const SHIP: &str = "id, name, short, company, imo, own, pitch, fuels, mail_to, mail_lang, template_id, master, chief, author, sample, numbering";

impl Ship {
    pub fn read(r: &Row) -> Sql<Ship> {
        Ok(Ship {
            id: r.get(0)?,
            name: r.get(1)?,
            short: r.get(2)?,
            company: r.get(3)?,
            imo: r.get(4)?,
            own: r.get(5)?,
            pitch: r.get(6)?,
            fuels: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(),
            mail_to: r.get(8)?,
            mail_lang: r.get(9)?,
            template_id: r.get(10)?,
            master: r.get(11)?,
            chief: r.get(12)?,
            author: r.get(13)?,
            sample: r.get(14)?,
            numbering: r.get(15)?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Report {
    pub id: i64,
    pub uuid: String,
    pub ship_id: i64,
    pub number: String,
    pub kind: Kind,
    pub fields: Fields,
    pub auto: Vec<String>,
    pub accepted: Fields,
    pub base_at: Option<i64>,
    pub base_day: Option<String>,
    /// draft, sent, changed, got
    pub status: String,
    pub edits: i64,
    pub created_at: i64,
    pub changed_at: i64,
    pub received_at: Option<i64>,
    pub deleted_at: Option<i64>,
    pub sample: bool,
}

pub const REPORT: &str =
    "id, uuid, ship_id, number, kind, fields, auto, accepted, base_at, base_day, status, edits, created_at, changed_at, received_at, deleted_at, sample";

impl Report {
    pub fn read(r: &Row) -> Sql<Report> {
        let json = |i: usize| -> Sql<Value> { Ok(serde_json::from_str(&r.get::<_, String>(i)?).unwrap_or_default()) };
        Ok(Report {
            id: r.get(0)?,
            uuid: r.get(1)?,
            ship_id: r.get(2)?,
            number: r.get(3)?,
            kind: Kind::of(&r.get::<_, String>(4)?).unwrap_or(Kind::Noon),
            fields: json(5)?.as_object().cloned().unwrap_or_default(),
            auto: json(6)?.as_array().into_iter().flatten().filter_map(|k| k.as_str().map(String::from)).collect(),
            accepted: json(7)?.as_object().cloned().unwrap_or_default(),
            base_at: r.get(8)?,
            base_day: r.get(9)?,
            status: r.get(10)?,
            edits: r.get(11)?,
            created_at: r.get(12)?,
            changed_at: r.get(13)?,
            received_at: r.get(14)?,
            deleted_at: r.get(15)?,
            sample: r.get(16)?,
        })
    }

    /// Whole numbers, times and positions.
    pub fn num(&self, key: &str) -> Option<i64> {
        self.fields.get(key)?.as_i64()
    }

    pub fn fuel(&self, name: &str, part: &str) -> Option<i64> {
        self.num(&model::fuel_key(name, part))
    }

    pub fn text(&self, key: &str) -> &str {
        self.fields.get(key).and_then(Value::as_str).unwrap_or_default()
    }

    pub fn yes(&self, key: &str) -> bool {
        self.fields.get(key).and_then(Value::as_bool).unwrap_or_default()
    }

    /// The name of a port field, as it was written or in English from the list.
    pub fn port(&self, key: &str) -> Option<(Option<&str>, &str)> {
        let p = self.fields.get(key)?;
        Some((p["code"].as_str(), p["name"].as_str()?))
    }

    pub fn offset(&self) -> i64 {
        self.num("offset").unwrap_or_default()
    }

    /// Is the ship in port? Only a noon report can be.
    pub fn in_port(&self) -> bool {
        self.kind == Kind::Noon && self.text("place") == "port"
    }
}

pub fn ship(c: &Connection, id: i64) -> Out<Ship> {
    db::one(c, &format!("SELECT {SHIP} FROM ships WHERE id = ?1"), [id], Ship::read)?.ok_or_else(|| user("error.gone"))
}

/// Deleted ones too.
pub fn report(c: &Connection, id: i64) -> Out<Report> {
    db::one(c, &format!("SELECT {REPORT} FROM reports WHERE id = ?1"), [id], Report::read)?.ok_or_else(|| user("error.gone"))
}

/// Added up over a leg: kg of one fuel, litres times ten of an oil. None: nobody wrote any.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Used {
    pub me: Option<i64>,
    pub ge: Option<i64>,
    pub bl: Option<i64>,
}

impl Used {
    pub fn all(&self) -> Option<i64> {
        [self.me, self.ge, self.bl].into_iter().flatten().reduce(|a, b| a + b)
    }
}

#[derive(Debug, Clone, Default)]
pub struct LegFuel {
    pub name: String,
    pub port: Used,
    pub sb: Used,
    pub sea: Used,
    pub received: Option<i64>,
    /// At the end of the leg so far.
    pub rob: Option<i64>,
    /// `sea` is empty because a report lacks what was burnt.
    pub gap: bool,
}

/// From a departure to the next arrival. Reports are places in [`Voyage::reports`]. Minutes, tenths of a mile, hundredths of the rest.
#[derive(Debug, Clone, Default)]
pub struct Leg {
    pub dep: Option<usize>,
    pub noons: Vec<usize>,
    pub arr: Option<usize>,
    pub port_min: Option<i64>,
    pub sail_min: Option<i64>,
    pub run_min: Option<i64>,
    pub sb_min: Option<i64>,
    pub anchor_min: i64,
    pub run_dist: Option<i64>,
    pub sb_dist: Option<i64>,
    pub revs: Option<i64>,
    /// The first report whose empty distance leaves `run_dist` empty.
    pub gap: Option<usize>,
    pub run_speed: Option<i64>,
    pub avg_speed: Option<i64>,
    pub engine_speed: Option<i64>,
    pub rpm: Option<i64>,
    pub slip: Option<i64>,
    /// Speed, RPM and slip are the ones written by hand.
    pub by_hand: bool,
    pub fuels: Vec<LegFuel>,
}

/// The last line of the table. Only legs with a distance and a time count: `left_out` are the others.
#[derive(Debug, Clone, Default)]
pub struct Total {
    pub port_min: Option<i64>,
    pub sail_min: Option<i64>,
    pub run_min: Option<i64>,
    pub sb_min: Option<i64>,
    pub anchor_min: i64,
    pub run_dist: Option<i64>,
    pub sb_dist: Option<i64>,
    pub run_speed: Option<i64>,
    pub avg_speed: Option<i64>,
    pub engine_speed: Option<i64>,
    pub rpm: Option<i64>,
    pub slip: Option<i64>,
    pub left_out: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct Voyage {
    pub ship: Ship,
    pub no: String,
    /// In time.
    pub reports: Vec<Report>,
    /// The arrival the voyage starts from.
    pub before: Option<Report>,
    /// Noon reports in port between `before` and the first report. They count for the first leg.
    pub waited: Vec<Report>,
    pub legs: Vec<Leg>,
    pub total: Total,
    /// UTC minutes.
    pub begins: Option<i64>,
    pub ends: Option<i64>,
    pub running: bool,
}
