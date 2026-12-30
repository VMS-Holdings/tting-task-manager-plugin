//! A ship's year in the order of the IMO data collection and of EU MRV.
use crate::app::App;
use crate::book::{Book, Burn, GT_LINE, Piece, State, Tally};
use crate::checks;
use crate::doc::{Cell, Doc, Line, Part, text};
use crate::rpc::{Out, Rpc, s};
use crate::text::Texts;
use crate::{time, view};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub struct Annual {
    pub doc: Doc,
    pub checks: usize,
    pub covered: bool,
    pub ship: String,
}

struct Paper<'a> {
    texts: &'a Texts,
    lang: &'a str,
    parts: Vec<Part>,
}

impl Paper<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }

    fn head(&mut self, key: &str) {
        let t = self.t(key);
        self.parts.push(Part::Head(t));
    }

    fn table(&mut self, head: &[&str], rows: Vec<Line>) {
        let head = head.iter().map(|k| if k.is_empty() { String::new() } else { self.t(k) }).collect();
        self.parts.push(Part::Table { head, rows });
    }

    /// Two columns: a locale key and its value.
    fn pairs(&mut self, list: Vec<(&str, Cell)>) {
        let rows = list.into_iter().map(|(k, c)| Line { cells: vec![text(self.t(k)), c], sum: false }).collect();
        self.table(&[], rows);
    }
}

fn by_fuel(b: &Book, t: &Tally) -> Vec<(String, Burn)> {
    let mut out: BTreeMap<&str, Burn> = BTreeMap::new();
    for ((fuel, _), x) in &t.by {
        *out.entry(fuel).or_default() += *x;
    }
    out.into_iter().map(|(id, x)| (b.fuel(id).map_or(id.to_string(), |f| f.name.clone()), x)).collect()
}

fn lines(list: impl Iterator<Item = (Vec<Cell>, Vec<f64>)>, total: Option<(String, usize)>) -> Vec<Line> {
    let (mut out, mut sums): (Vec<Line>, Vec<f64>) = (vec![], vec![]);
    for (mut cells, numbers) in list {
        sums.resize(numbers.len(), 0.0);
        numbers.iter().zip(&mut sums).for_each(|(n, s)| *s += n);
        cells.extend(numbers.into_iter().map(|n| Cell::Num(n, 3)));
        out.push(Line { cells, sum: false });
    }
    if let Some((label, wide)) = total.filter(|_| !out.is_empty()) {
        let blank = std::iter::repeat_n(text(""), wide - 1);
        out.push(Line { cells: std::iter::once(text(label)).chain(blank).chain(sums.into_iter().map(|n| Cell::Num(n, 3))).collect(), sum: true });
    }
    out
}

pub fn make(app: &App, c: &Connection, a: &Value) -> Out<Annual> {
    let env = app.env();
    let l = view::look(c, a["ship"].as_i64().unwrap_or(0))?;
    let b = &l.book;
    let year = a["year"].as_i64().filter(|y| (1990..=2100).contains(y)).unwrap_or_else(|| time::year(time::now()));
    let (from, to) = (time::start(year), time::start(year + 1));
    let mrv = s(a, "scheme") == "mrv";
    let mut p = Paper { texts: &env.texts, lang: &env.lang, parts: vec![] };
    let name = |k: &str| p.t(k);
    let mut size = vec![name(&format!("kind.{}", b.ship.kind)), format!("GT {}", crate::format::num(&env.lang, b.ship.gt as f64, 0))];
    size.extend(b.ship.dwt.map(|d| format!("DWT {}", crate::format::num(&env.lang, d as f64, 0))));
    let mut doc = Doc { lang: env.lang.clone(), title: env.texts.t(&env.lang, if mrv { "annual.title_mrv" } else { "annual.title_dcs" }, &[("year", year.to_string())]), ..Doc::default() };
    doc.who = vec![
        (name("annual.ship"), b.ship.name.clone(), size.join(", ")),
        (name("annual.imo"), b.ship.imo.clone().unwrap_or_else(|| "–".into()), String::new()),
        (name("paper.from"), Some(s(&app.prices(), "company")).filter(|c| !c.is_empty()).unwrap_or_else(|| "–".into()), String::new()),
    ];
    let covered = b.ship.gt >= GT_LINE;
    if mrv && !covered {
        let t = p.t("annual.small");
        p.parts.push(Part::Dim(t));
    }
    if mrv { eu(&mut p, b, from, to) } else { imo(&mut p, c, b, year)? }
    doc.foot = ["paper.basis", "paper.left_out", "paper.rounding", "paper.unverified"].map(|k| p.t(k)).to_vec();
    doc.parts = p.parts;
    Ok(Annual { doc, checks: checks::within(&l.checks, from, to).len(), covered, ship: b.ship.name.clone() })
}

fn imo(p: &mut Paper, c: &Connection, b: &Book, year: i64) -> Out<()> {
    let y = view::year_of(c, b, year)?;
    let t = &y.tally;
    let total = p.t("paper.total");
    p.head("annual.by_fuel");
    let rows = lines(by_fuel(b, t).into_iter().map(|(n, x)| (vec![text(n)], vec![x.t, x.imo_co2])), Some((total.clone(), 1)));
    p.table(&["paper.fuel", "paper.tonnes", "annual.co2"], rows);
    let split = |p: &Paper, t: &Tally| {
        let name = |id: &str| b.fuel(id).map_or(id.to_string(), |f| f.name.clone());
        lines(t.by.iter().map(|((f, m), x)| (vec![text(name(f)), text(p.t(&format!("machine.{m}")))], vec![x.t])), Some((total.clone(), 2)))
    };
    let still: Vec<Piece> = y.pieces.iter().filter(|x| b.legs[x.leg].state != State::Sea).copied().collect();
    p.head("annual.by_machine");
    p.table(&["paper.fuel", "report.machine", "paper.tonnes"], split(p, t));
    p.head("annual.not_sailing");
    p.table(&["paper.fuel", "report.machine", "paper.tonnes"], split(p, &b.sum(&still)));
    p.head("paper.total");
    let grade = y.cii.grade.map(String::from).or_else(|| y.cii.why.map(|w| p.t(&format!("cii.{w}")))).map_or(Cell::None, text);
    p.pairs(vec![
        ("annual.distance", Cell::Num(t.dist, 1)),
        ("annual.hours", Cell::Num(t.sea_hours, 1)),
        ("annual.shore", Cell::Num(t.shore, 0)),
        ("annual.work", Cell::some(t.work, 0)),
        ("annual.co2", Cell::Num(t.burn.imo_co2, 3)),
        ("annual.cii", Cell::some(y.cii.value, 4)),
        ("annual.cii_required", Cell::some(y.cii.required, 4)),
        ("annual.grade", grade),
    ]);
    cargo_note(p, t);
    Ok(())
}

fn cargo_note(p: &mut Paper, t: &Tally) {
    if t.work.is_none() && t.dist > 0.0 {
        let note = p.t("annual.no_cargo");
        p.parts.push(Part::Dim(note));
    }
}

/// Whole values of the voyages to, from and between ports of the EU and EEA, before any scope or phase.
fn eu(p: &mut Paper, b: &Book, from: i64, to: i64) {
    let mut kinds: [Vec<Piece>; 4] = Default::default();
    for x in b.pieces(from, to) {
        let leg = &b.legs[x.leg];
        let v = &b.voyages[leg.voyage];
        let [a, z] = [&v.from, &v.to].map(|p| p.as_ref().is_some_and(|p| p.in_eu()));
        match (leg.berth, a, z) {
            (true, _, true) => kinds[3].push(x),
            (false, true, true) => kinds[0].push(x),
            (false, true, false) => kinds[1].push(x),
            (false, false, true) => kinds[2].push(x),
            _ => {}
        }
    }
    let t = b.sum(&kinds.concat());
    let total = p.t("paper.total");
    p.head("annual.by_fuel");
    let rows = lines(by_fuel(b, &t).into_iter().map(|(n, x)| (vec![text(n)], vec![x.t, x.co2, x.ch4, x.n2o, x.co2e])), Some((total.clone(), 1)));
    p.table(&["paper.fuel", "paper.tonnes", "paper.co2", "paper.ch4", "paper.n2o", "paper.co2e"], rows);
    p.head("annual.voyages");
    let names = ["annual.between", "annual.out", "annual.in", "annual.berth"].map(|k| p.t(k));
    let rows = lines(names.into_iter().zip(&kinds).map(|(n, list)| {
        let x = b.sum(list).burn;
        (vec![text(n)], vec![x.t, x.co2, x.ch4, x.n2o, x.co2e])
    }), Some((total, 1)));
    p.table(&["paper.part", "paper.tonnes", "paper.co2", "paper.ch4", "paper.n2o", "paper.co2e"], rows);
    p.head("annual.gases");
    p.pairs(vec![("paper.co2", Cell::Num(t.burn.co2, 3)), ("paper.ch4", Cell::Num(t.burn.ch4, 3)), ("paper.n2o", Cell::Num(t.burn.n2o, 3)), ("paper.co2e", Cell::Num(t.burn.co2e, 3))]);
    p.head("paper.total");
    p.pairs(vec![("annual.distance", Cell::Num(t.dist, 1)), ("annual.hours", Cell::Num(t.sea_hours, 1)), ("annual.shore", Cell::Num(t.shore, 0)), ("annual.work", Cell::some(t.work, 0))]);
    p.head("annual.efficiency");
    let per = |x: f64, by: Option<f64>, scale: f64| Cell::some(by.filter(|d| *d > 0.0).map(|d| x * scale / d), 3);
    let (miles, work) = (Some(t.dist), t.work);
    p.pairs(vec![
        ("annual.fuel_per_nm", per(t.burn.t, miles, 1e3)),
        ("annual.fuel_per_work", per(t.burn.t, work, 1e6)),
        ("annual.co2_per_nm", per(t.burn.co2, miles, 1e3)),
        ("annual.co2_per_work", per(t.burn.co2, work, 1e6)),
        ("annual.co2e_per_nm", per(t.burn.co2e, miles, 1e3)),
        ("annual.co2e_per_work", per(t.burn.co2e, work, 1e6)),
    ]);
    let whole = p.t("annual.whole");
    p.parts.push(Part::Dim(whole));
    cargo_note(p, &t);
}

pub fn show(app: &App, c: &Connection, a: &Value) -> Rpc {
    let x = make(app, c, a)?;
    Ok(json!({ "html": x.doc.html(), "checks": x.checks, "covered": x.covered }))
}
