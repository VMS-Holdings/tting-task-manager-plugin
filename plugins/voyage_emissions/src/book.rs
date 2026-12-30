//! One ship's reports turned into legs, voyages and numbers. Everything the plugin says about emissions comes from here.
use crate::model::{ENGINES, Fuel, GWP_ETS, fueleu_limit, phase_in};
use crate::ports::{self, Port, Scope};
use crate::rpc::{Out, user};
use crate::store::{self, Offhire, Party, Report, Ship, Use};
use crate::time::{self, HOUR};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ops::AddAssign;
use std::sync::LazyLock;

/// UK ETS counts what is burnt from here on: 2026-07-01 00:00 UTC.
pub static UK_START: LazyLock<i64> = LazyLock::new(|| time::days(2026, 7, 1) * time::DAY);
/// Abu Kir and Damietta count as transhipment ports from 2026-12-10.
static TRANSHIP_LATER: LazyLock<i64> = LazyLock::new(|| time::days(2026, 12, 10) * time::DAY);
/// GT from which EU ETS, UK ETS, EU MRV and CII apply. FuelEU applies above it.
pub const GT_LINE: i64 = 5000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    Sea,
    Anchor,
    Port,
    /// In a port that is not a port of call.
    Stop,
}

impl State {
    pub fn code(self) -> &'static str {
        match self {
            State::Sea => "sea",
            State::Anchor => "anchor",
            State::Port => "port",
            State::Stop => "stop",
        }
    }
}

/// From one report to the next. Fuel and distance are those of the later one.
#[derive(Debug, Clone)]
pub struct Leg {
    /// Index of the later report.
    pub end: usize,
    pub from: i64,
    pub to: i64,
    pub state: State,
    pub voyage: usize,
    /// In the port the voyage arrived at.
    pub berth: bool,
    pub cargo: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Voyage {
    /// `<ship>:<id of the departure report>`, or `<ship>:0` for a stay before the first departure.
    pub id: String,
    /// Indexes of the reports.
    pub dep: Option<usize>,
    pub arr: Option<usize>,
    pub from: Option<Port>,
    pub to: Option<Port>,
    /// Indexes of the legs.
    pub legs: Vec<usize>,
    /// Neither arrived nor followed by another voyage.
    pub open: bool,
    pub start: i64,
    pub end: i64,
}

pub struct Book {
    pub ship: Ship,
    pub fuels: Vec<Fuel>,
    pub reports: Vec<Report>,
    pub legs: Vec<Leg>,
    pub voyages: Vec<Voyage>,
    pub offhires: Vec<Offhire>,
    pub parties: Vec<Party>,
    /// Reports out of order: index and what is missing before it (`arr`, `dep` or `anchor`).
    pub missing: Vec<(usize, &'static str)>,
}

/// A port of call of a container ship that is on the transhipment list.
fn tranship(ship: &Ship, r: &Report) -> bool {
    let code = r.port.as_ref().map_or("", |p| p.code.as_str());
    ship.kind == "container" && (matches!(code, "EGPSE" | "MAPTM") || matches!(code, "EGAKI" | "EGDAM") && r.at >= *TRANSHIP_LATER)
}

impl Book {
    pub fn load(c: &Connection, ship: i64) -> Out<Book> {
        let ship = store::ship(c, ship)?.ok_or_else(|| user("error.no_ship"))?;
        let (reports, offhires, parties) = (store::reports(c, ship.id)?, store::offhires(c, ship.id)?, store::parties(c, ship.id)?);
        Ok(Book::new(ship, store::fuels(c)?, reports, offhires, parties))
    }

    pub fn new(ship: Ship, fuels: Vec<Fuel>, reports: Vec<Report>, offhires: Vec<Offhire>, parties: Vec<Party>) -> Book {
        let mut b = Book { ship, fuels, reports, legs: vec![], voyages: vec![], offhires, parties, missing: vec![] };
        b.walk();
        b
    }

    fn open(&mut self, dep: Option<usize>, from: Option<Port>, at: i64) {
        let id = format!("{}:{}", self.ship.id, dep.map_or(0, |i| self.reports[i].id));
        let to = dep.and_then(|i| self.reports[i].to_port.clone());
        self.voyages.push(Voyage { id, dep, from, to, open: true, start: at, end: at, ..Voyage::default() });
    }

    fn walk(&mut self) {
        let mut state = None;
        let mut cargo = None;
        for i in 0..self.reports.len() {
            let r = self.reports[i].clone();
            if let Some(s) = state {
                let from = self.reports[i - 1].at;
                let voyage = self.voyages.len() - 1;
                self.voyages[voyage].legs.push(self.legs.len());
                self.voyages[voyage].end = r.at;
                self.legs.push(Leg { end: i, from, to: r.at, state: s, voyage, berth: s == State::Port, cargo });
            }
            if matches!(r.kind.as_str(), "dep" | "arr") || r.cargo.is_some() {
                cargo = r.cargo;
            }
            let call = !tranship(&self.ship, &r) && matches!(r.purpose.as_str(), "" | "cargo" | "passengers");
            state = Some(match (r.kind.as_str(), state) {
                ("dep", Some(State::Stop)) => State::Sea,
                ("dep", s) => {
                    if matches!(s, Some(State::Sea | State::Anchor)) {
                        self.missing.push((i, "arr"));
                    }
                    if let Some(v) = self.voyages.last_mut() {
                        v.open = false;
                    }
                    self.open(Some(i), r.port.clone(), r.at);
                    State::Sea
                }
                ("arr", s) => {
                    if matches!(s, Some(State::Port | State::Stop)) {
                        self.missing.push((i, "dep"));
                    }
                    if s.is_none() || s == Some(State::Port) && call {
                        if let Some(v) = self.voyages.last_mut() {
                            v.open = false;
                        }
                        self.open(None, None, r.at);
                    }
                    if call {
                        let v = self.voyages.last_mut().unwrap();
                        (v.arr, v.to, v.open) = (Some(i), r.port.clone(), false);
                        State::Port
                    } else {
                        State::Stop
                    }
                }
                (kind, s) => {
                    if s.is_none() {
                        self.open(None, None, r.at);
                    }
                    match (kind, s) {
                        ("anchor", Some(State::Port | State::Stop)) => {
                            self.missing.push((i, "dep"));
                            s.unwrap()
                        }
                        ("anchor", _) => State::Anchor,
                        ("weigh", None | Some(State::Anchor)) => State::Sea,
                        ("weigh", Some(s)) => {
                            self.missing.push((i, "anchor"));
                            s
                        }
                        (_, s) => s.unwrap_or(State::Sea),
                    }
                }
            });
        }
    }

    pub fn fuel(&self, id: &str) -> Option<&Fuel> {
        self.fuels.iter().find(|f| f.id == id)
    }

    /// The share that slips through unburnt. None: LNG in an engine that is not given.
    pub fn slip(&self, fuel: &Fuel, machine: &str) -> Option<f64> {
        if fuel.id != "LNG" {
            return Some(fuel.slip.unwrap_or(0.0));
        }
        let engine = match machine {
            "boiler" | "other" => return Some(0.0),
            "aux" => &self.ship.lng_aux,
            _ => &self.ship.lng_main,
        };
        ENGINES.iter().find(|(e, _)| e == engine).map(|(_, s)| *s)
    }

    /// Only a voyage that ended in a port of call has a known end. One under way counts as going where its departure says.
    pub fn scope(&self, voyage: usize, berth: bool, year: i64) -> Scope {
        let v = &self.voyages[voyage];
        let sea = ports::at_sea(v.from.as_ref(), v.to.as_ref(), year);
        if !berth {
            return sea;
        }
        ports::in_port(v.to.as_ref(), sea.known.then_some(sea))
    }

    /// The legs inside a window, cut where the year or the UK rule turns and where the window does. `share` is the part of the leg's time.
    pub fn pieces(&self, from: i64, to: i64) -> Vec<Piece> {
        let mut out = vec![];
        for (n, leg) in self.legs.iter().enumerate() {
            let (a, b) = (leg.from.max(from), leg.to.min(to));
            if a >= b {
                continue;
            }
            let mut cuts = vec![a, b];
            cuts.extend((time::year(a) + 1..=time::year(b)).map(time::start).chain([*UK_START]).filter(|c| a < *c && *c < b));
            cuts.sort_unstable();
            for w in cuts.windows(2) {
                let year = time::year(w[0]);
                out.push(Piece { leg: n, from: w[0], to: w[1], year, share: (w[1] - w[0]) as f64 / (leg.to - leg.from) as f64, scope: self.scope(leg.voyage, leg.berth, year) });
            }
        }
        out
    }

    /// What a piece burnt and what the rules make of it.
    pub fn tally(&self, p: &Piece) -> Tally {
        let leg = &self.legs[p.leg];
        let r = &self.reports[leg.end];
        let mut t = self.count(p, &r.used, p.share);
        t.dist = if leg.berth { 0.0 } else { r.dist.unwrap_or(0) as f64 / 10.0 * p.share };
        t.shore = r.shore.unwrap_or(0) as f64 * p.share;
        t.hours = (p.to - p.from) as f64 / HOUR as f64;
        if leg.state == State::Sea {
            t.sea_hours = t.hours;
        }
        t.work = leg.cargo.map(|c| c * t.dist);
        if leg.berth && p.scope.fueleu > 0.0 && self.fueleu_applies(p.year) {
            t.energy += t.shore * 3.6;
            t.shore_energy = t.shore * 3.6;
        }
        t
    }

    pub fn fueleu_applies(&self, year: i64) -> bool {
        self.ship.gt > GT_LINE && year >= 2025
    }

    /// `share` of the fuel in `list`, burnt during a piece.
    pub fn count(&self, p: &Piece, list: &[Use], share: f64) -> Tally {
        let mut t = Tally::default();
        for u in list {
            let tonnes = u.kg / 1000.0 * share;
            let Some(f) = self.fuel(&u.fuel) else { continue };
            let Some(slip) = self.slip(f, &u.machine) else {
                t.uncounted += tonnes;
                continue;
            };
            let burnt = tonnes * (1.0 - slip);
            let (co2, ch4, n2o) = (burnt * f.co2, burnt * f.ch4 + tonnes * slip, burnt * f.n2o);
            let warm = GWP_ETS.0 * ch4 + GWP_ETS.1 * n2o;
            let paid_co2 = if f.zero_rated() { 0.0 } else { co2 };
            let eu_t = if p.year <= 2025 { paid_co2 } else { paid_co2 + warm };
            let ice = if p.year <= 2030 && matches!(self.ship.ice.as_str(), "IA" | "IAS") { 0.95 } else { 1.0 };
            let line = self.ship.gt >= GT_LINE;
            let eua = if line { eu_t * p.scope.eu * ice * phase_in(p.year) } else { 0.0 };
            let uka = if line && p.from >= *UK_START { (paid_co2 + warm) * p.scope.uk } else { 0.0 };
            let one = Burn { t: tonnes, co2, ch4, n2o, co2e: co2 + warm, imo_co2: tonnes * f.co2, eua, uka };
            t.burn += one;
            *t.by.entry((u.fuel.clone(), u.machine.clone())).or_default() += one;
            if !p.scope.known {
                t.unscoped += co2 + warm;
            }
            if p.scope.fueleu > 0.0 && self.fueleu_applies(p.year) {
                let (mj, g) = (tonnes * 1e6 * f.lcv, f.intensity(slip));
                t.energy += mj * p.scope.fueleu;
                t.grams += mj * p.scope.fueleu * g;
                t.pool.push((g, mj));
            }
        }
        t
    }

    pub fn sum(&self, pieces: &[Piece]) -> Tally {
        pieces.iter().fold(Tally::default(), |mut a, p| {
            a += self.tally(p);
            a
        })
    }

    /// The parts of a window that are kept out of a settlement, and what was burnt in them.
    pub fn off(&self, from: i64, to: i64) -> Vec<(&Offhire, Vec<(Piece, Tally)>)> {
        let mut out = vec![];
        for o in &self.offhires {
            let (a, b) = (o.start.max(from), o.stop.min(to));
            if a >= b {
                continue;
            }
            let span: i64 = self.pieces(o.start, o.stop).iter().map(|p| p.to - p.from).sum();
            let list = self
                .pieces(a, b)
                .into_iter()
                .map(|p| {
                    let t = match &o.used {
                        Some(used) => self.count(&p, used, (p.to - p.from) as f64 / span as f64),
                        None => {
                            let r = &self.reports[self.legs[p.leg].end];
                            self.count(&p, &r.used, p.share)
                        }
                    };
                    (p, t)
                })
                .collect();
            out.push((o, list));
        }
        out
    }

    /// FuelEU for a whole year: the energy of every voyage in scope, filled with the cleanest of its fuels first.
    pub fn fueleu_year(&self, t: &Tally, year: i64) -> FuelEu {
        let mut pool = t.pool.clone();
        pool.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut left = t.energy - t.shore_energy;
        let mut grams = 0.0;
        for (g, mj) in pool {
            let take = mj.min(left).max(0.0);
            grams += take * g;
            left -= take;
        }
        FuelEu::of(t.energy, grams, year)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Piece {
    pub leg: usize,
    pub from: i64,
    pub to: i64,
    pub year: i64,
    pub share: f64,
    pub scope: Scope,
}

/// Tonnes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Burn {
    pub t: f64,
    pub co2: f64,
    pub ch4: f64,
    pub n2o: f64,
    pub co2e: f64,
    /// CO2 as IMO counts it: nothing slips through.
    pub imo_co2: f64,
    pub eua: f64,
    pub uka: f64,
}

impl AddAssign for Burn {
    fn add_assign(&mut self, o: Burn) {
        self.t += o.t;
        self.co2 += o.co2;
        self.ch4 += o.ch4;
        self.n2o += o.n2o;
        self.co2e += o.co2e;
        self.imo_co2 += o.imo_co2;
        self.eua += o.eua;
        self.uka += o.uka;
    }
}

#[derive(Debug, Clone, Default)]
pub struct Tally {
    pub burn: Burn,
    /// By fuel and machine.
    pub by: BTreeMap<(String, String), Burn>,
    /// Nautical miles.
    pub dist: f64,
    pub hours: f64,
    pub sea_hours: f64,
    pub shore: f64,
    /// Tonne-miles. None when a cargo is not given.
    pub work: Option<f64>,
    /// tCO2e of voyages whose end is not known.
    pub unscoped: f64,
    /// Tonnes of LNG whose engine is not given.
    pub uncounted: f64,
    /// FuelEU: MJ in scope, of which from shore, and gCO2e.
    pub energy: f64,
    pub shore_energy: f64,
    pub grams: f64,
    /// FuelEU: intensity and all the energy of each fuel burnt on voyages in scope.
    pub pool: Vec<(f64, f64)>,
}

impl AddAssign for Tally {
    fn add_assign(&mut self, o: Tally) {
        self.work = if self.hours == 0.0 { o.work } else if o.dist == 0.0 { self.work } else if self.dist == 0.0 { o.work } else { self.work.zip(o.work).map(|(a, b)| a + b) };
        self.burn += o.burn;
        for (k, v) in o.by {
            *self.by.entry(k).or_default() += v;
        }
        self.dist += o.dist;
        self.hours += o.hours;
        self.sea_hours += o.sea_hours;
        self.shore += o.shore;
        self.unscoped += o.unscoped;
        self.uncounted += o.uncounted;
        self.energy += o.energy;
        self.shore_energy += o.shore_energy;
        self.grams += o.grams;
        self.pool.extend(o.pool);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FuelEu {
    /// MJ in scope.
    pub energy: f64,
    /// gCO2e/MJ. None without energy.
    pub ghg: Option<f64>,
    pub limit: f64,
    /// tCO2e, below zero when it falls short.
    pub balance: f64,
}

impl FuelEu {
    pub fn of(energy: f64, grams: f64, year: i64) -> FuelEu {
        let limit = fueleu_limit(year);
        FuelEu { energy, ghg: (energy > 0.0).then_some(grams / energy), limit, balance: (limit * energy - grams) / 1e6 }
    }

    pub fn json(&self) -> Value {
        json!({ "energy": self.energy, "ghg": self.ghg, "limit": self.limit, "balance": self.balance })
    }
}
