//! Made-up ships to look around with. The last report is always two days old.
use crate::ports::Port;
use crate::rpc::Out;
use crate::store::{Journal, Offhire, Report, Use, kept_uses, report_cols};
use crate::time::{self, DAY, HOUR};
use crate::{db, store};
use rusqlite::Connection;
use serde_json::json;

/// Days, nautical miles, and tonnes of `(fuel, machine)`.
type Run = (f64, f64, &'static [(&'static str, &'static str, f64)]);
/// Where to, its days at sea, then the stay there. No stay: still under way.
struct Trip(&'static str, &'static [Run], Option<Run>);

const HFO: (&str, &str) = ("HFO", "main");
const MGO: (&str, &str) = ("MGO", "aux");

macro_rules! run {
    ($d:expr, $nm:expr $(, $f:ident $t:expr)*) => { ($d, $nm, &[$(($f.0, $f.1, $t)),*]) };
}
const LNG: (&str, &str) = ("LNG", "main");

/// The months before: quicker and thirstier, so that the grades of the three ships differ.
const BULK_BEFORE: &[Trip] = &[
    Trip("NLRTM", &[run!(9.0, 2610.0, HFO 292.0, MGO 1.0), run!(9.0, 2590.0, HFO 290.0, MGO 1.0)], Some(run!(5.0, 0.0, MGO 17.0))),
    Trip("USMSY", &[run!(9.0, 2580.0, HFO 288.0, MGO 1.0), run!(8.0, 2310.0, HFO 259.0, MGO 1.0)], Some(run!(6.0, 0.0, MGO 21.0))),
    Trip("ESALG", &[run!(8.0, 2320.0, HFO 262.0, MGO 1.0), run!(8.0, 2300.0, HFO 260.0, MGO 1.0)], Some(run!(4.0, 0.0, MGO 14.0))),
    Trip("BRSSZ", &[run!(8.0, 2290.0, HFO 259.0, MGO 1.0), run!(8.0, 2280.0, HFO 257.0, MGO 1.0)], Some(run!(6.0, 0.0, MGO 21.0))),
    Trip("CNSHA", &[run!(12.0, 3460.0, HFO 388.0, MGO 1.0), run!(12.0, 3440.0, HFO 386.0, MGO 1.0), run!(13.0, 3750.0, HFO 420.0, MGO 1.0)], Some(run!(6.0, 0.0, MGO 21.0))),
    Trip("AUGLT", &[run!(8.0, 2310.0, HFO 258.0, MGO 1.0), run!(6.0, 1720.0, HFO 193.0, MGO 1.0)], Some(run!(6.0, 0.0, MGO 21.0))),
];
const TANKER_BEFORE: &[Trip] = &[
    Trip("DEHAM", &[run!(3.0, 860.0, HFO 110.0, MGO 1.0)], Some(run!(4.0, 0.0, MGO 16.0))),
    Trip("USHOU", &[run!(9.0, 2620.0, HFO 335.0, MGO 2.0), run!(9.0, 2610.0, HFO 334.0, MGO 2.0)], Some(run!(6.0, 0.0, MGO 25.0))),
    Trip("NLRTM", &[run!(9.0, 2600.0, HFO 333.0, MGO 2.0), run!(8.5, 2470.0, HFO 316.0, MGO 2.0)], Some(run!(4.0, 0.0, MGO 16.0))),
    Trip("NOMON", &[run!(2.5, 710.0, HFO 91.0, MGO 1.0)], Some(run!(4.0, 0.0, MGO 16.0))),
    Trip("CAHAL", &[run!(9.0, 2630.0, HFO 337.0, MGO 2.0)], Some(run!(5.0, 0.0, MGO 21.0))),
    Trip("FRLEH", &[run!(9.0, 2620.0, HFO 335.0, MGO 2.0)], Some(run!(4.0, 0.0, MGO 16.0))),
    Trip("USHOU", &[run!(9.0, 2600.0, HFO 333.0, MGO 2.0), run!(8.0, 2330.0, HFO 298.0, MGO 2.0)], Some(run!(7.0, 0.0, MGO 29.0))),
    Trip("ESALG", &[run!(8.0, 2350.0, HFO 301.0, MGO 2.0), run!(8.0, 2340.0, HFO 299.0, MGO 2.0)], Some(run!(4.0, 0.0, MGO 16.0))),
    Trip("NLRTM", &[run!(5.0, 1390.0, HFO 178.0, MGO 1.0)], Some(run!(4.0, 0.0, MGO 16.0))),
    Trip("USCRP", &[run!(9.0, 2610.0, HFO 334.0, MGO 2.0), run!(9.0, 2600.0, HFO 333.0, MGO 2.0)], Some(run!(7.0, 0.0, MGO 29.0))),
    Trip("NLRTM", &[run!(9.0, 2610.0, HFO 334.0, MGO 2.0), run!(9.0, 2590.0, HFO 332.0, MGO 2.0)], Some(run!(4.0, 0.0, MGO 16.0))),
    Trip("GBLGP", &[run!(1.0, 190.0, HFO 24.0, MGO 1.0)], Some(run!(4.0, 0.0, MGO 16.0))),
];

/// The second trip is the one of the first minute: HFO 800 t and MGO 20 t at sea, MGO 15 t in port.
const BULK: &[Trip] = &[
    Trip("KRPUS", &[run!(8.0, 2420.0, HFO 176.0, MGO 1.0), run!(8.0, 2390.0, HFO 174.0, MGO 1.0)], Some(run!(4.0, 0.0, MGO 14.0))),
    Trip("NLRTM", &[run!(7.0, 2184.0, HFO 158.0, MGO 1.0), run!(8.0, 2496.0, HFO 180.0, MGO 1.0), run!(2.0, 208.0, HFO 8.0, MGO 16.0), run!(10.0, 3120.0, HFO 232.0, MGO 1.0), run!(10.0, 2980.0, HFO 222.0, MGO 1.0)], Some(run!(4.0, 0.0, MGO 15.0))),
    Trip("BRSSZ", &[run!(10.0, 2760.0, HFO 214.0, MGO 1.0), run!(10.0, 2740.0, HFO 212.0, MGO 1.0)], Some(run!(5.0, 0.0, MGO 18.0))),
    Trip("ESALG", &[run!(8.0, 2310.0, HFO 182.0, MGO 1.0), run!(8.0, 2290.0, HFO 180.0, MGO 1.0)], Some(run!(3.0, 0.0, MGO 11.0))),
    Trip("NLRTM", &[run!(5.0, 1390.0, HFO 104.0, MGO 3.0)], Some(run!(4.0, 0.0, MGO 14.0))),
    Trip("KRPUS", &[run!(10.0, 2880.0, HFO 218.0, MGO 1.0), run!(10.0, 2910.0, HFO 220.0, MGO 1.0), run!(10.0, 2890.0, HFO 219.0, MGO 1.0)], None),
];
const TANKER: &[Trip] = &[
    Trip("GBBEL", &[run!(2.5, 750.0, MGO 50.0)], Some(run!(2.0, 0.0, MGO 6.0))),
    Trip("NLRTM", &[run!(3.0, 880.0, HFO 86.0, MGO 2.0)], Some(run!(3.0, 0.0, MGO 12.0))),
    // One zero too many.
    Trip("PLGDN", &[run!(1.0, 3360.0, HFO 31.0, MGO 1.0), run!(2.0, 620.0, HFO 60.0, MGO 1.0)], Some(run!(4.0, 0.0, MGO 15.0))),
    Trip("NLRTM", &[run!(3.5, 960.0, HFO 101.0, MGO 2.0)], Some(run!(3.0, 0.0, MGO 12.0))),
    // A day without fuel.
    Trip("USHOU", &[run!(8.0, 2370.0, HFO 246.0, MGO 2.0), run!(1.0, 300.0), run!(8.0, 2340.0, HFO 243.0, MGO 2.0)], Some(run!(5.0, 0.0, MGO 21.0))),
    Trip("GBMIL", &[run!(8.0, 2350.0, HFO 244.0, MGO 2.0), run!(8.0, 2280.0, HFO 240.0, MGO 2.0)], Some(run!(4.0, 0.0, MGO 16.0))),
    Trip("NOMON", &[run!(3.0, 840.0, HFO 90.0, MGO 1.0)], Some(run!(3.0, 0.0, MGO 12.0))),
    Trip("FRLEH", &[run!(3.0, 790.0, HFO 88.0, MGO 1.0)], Some(run!(3.0, 0.0, MGO 12.0))),
    Trip("USCRP", &[run!(8.0, 2310.0, HFO 241.0, MGO 2.0), run!(9.0, 2590.0, HFO 272.0, MGO 2.0)], None),
];
const OUT: &[Run] = &[run!(7.0, 2540.0, LNG 200.0, MGO 2.5), run!(7.0, 2510.0, LNG 200.0, MGO 2.5)];
const BACK: &[Run] = &[run!(7.0, 2530.0, LNG 206.0, MGO 2.5), run!(7.5, 2590.0, LNG 214.0, MGO 2.5)];
const BOX_BEFORE: &[Trip] = &[
    Trip("USNYC", OUT, Some(run!(3.0, 0.0, MGO 9.0))),
    Trip("NLRTM", BACK, Some(run!(2.5, 0.0, MGO 8.0))),
    Trip("USSAV", OUT, Some(run!(3.0, 0.0, MGO 9.0))),
    Trip("DEHAM", BACK, Some(run!(3.0, 0.0, MGO 9.0))),
    Trip("USHOU", OUT, Some(run!(3.0, 0.0, MGO 9.0))),
    Trip("BEANR", BACK, Some(run!(3.0, 0.0, MGO 8.0))),
    Trip("USNYC", OUT, Some(run!(2.5, 0.0, MGO 8.0))),
    Trip("FRLEH", BACK, Some(run!(2.5, 0.0, MGO 7.0))),
    Trip("USSAV", OUT, Some(run!(3.0, 0.0, MGO 9.0))),
    Trip("DEHAM", BACK, Some(run!(3.0, 0.0, MGO 9.0))),
    Trip("USHOU", OUT, Some(run!(3.0, 0.0, MGO 9.0))),
    Trip("NLRTM", BACK, Some(run!(2.5, 0.0, MGO 7.0))),
];
const BOX: &[Trip] = &[
    Trip("USHOU", OUT, Some(run!(3.0, 0.0, MGO 9.0))),
    Trip("NLRTM", BACK, Some(run!(2.5, 0.0, MGO 7.0))),
    Trip("USSAV", OUT, Some(run!(2.5, 0.0, MGO 8.0))),
    Trip("BEANR", BACK, Some(run!(3.0, 0.0, MGO 8.0))),
    Trip("USNYC", &[run!(6.0, 2160.0, LNG 171.0, MGO 2.0), run!(5.5, 1960.0, LNG 157.0, MGO 2.0)], Some(run!(2.5, 0.0, MGO 8.0))),
    Trip("DEHAM", &[run!(6.0, 2140.0, LNG 172.0, MGO 2.0), run!(6.0, 2110.0, LNG 171.0, MGO 2.0)], Some(run!(3.0, 0.0, MGO 9.0))),
    Trip("USHOU", &[run!(7.0, 2520.0, LNG 201.0, MGO 2.5), run!(6.0, 2170.0, LNG 172.0, MGO 2.0)], None),
];

pub const PARTY: &str = "Maple Dune Chartering";
/// EUR for one EU allowance, filled in on the statement of the sample's party.
pub const PRICE: f64 = 75.0;

struct Plan {
    name: &'static str,
    kind: &'static str,
    gt: i64,
    dwt: i64,
    engine: &'static str,
    from: &'static str,
    before: &'static [Trip],
    trips: &'static [Trip],
    cargo: f64,
    /// The one of `trips` that has to lie within one year.
    whole: Option<usize>,
}

const FLEET: [Plan; 3] = [
    Plan { name: "Lantern Oriole", kind: "bulk", gt: 43_000, dwt: 82_000, engine: "", from: "BRSSZ", before: BULK_BEFORE, trips: BULK, cargo: 74_500.0, whole: Some(1) },
    Plan { name: "Saffron Tern", kind: "tanker", gt: 62_000, dwt: 115_000, engine: "", from: "NLRTM", before: TANKER_BEFORE, trips: TANKER, cargo: 96_000.0, whole: None },
    Plan { name: "Cobalt Wren", kind: "container", gt: 95_000, dwt: 105_000, engine: "otto_ss", from: "NLRTM", before: BOX_BEFORE, trips: BOX, cargo: 61_000.0, whole: None },
];

fn minutes(days: f64) -> i64 {
    (days * DAY as f64) as i64
}

fn stay(t: &Trip) -> f64 {
    t.1.iter().map(|r| r.0).sum::<f64>() + t.2.map_or(0.0, |r| r.0)
}

/// Every report of a ship. The time of a leg over New Year is cut there with a report of its own.
fn reports(p: &Plan, ship: i64, last: i64) -> (Vec<Report>, Option<i64>) {
    let trips: Vec<&Trip> = p.before.iter().chain(p.trips).collect();
    let whole = p.whole.map(|n| n + p.before.len());
    let days = |t: &[&Trip]| t.iter().map(|t| stay(t)).sum::<f64>();
    let total = days(&trips);
    let mut at = last - minutes(total);
    let mut wait = 0;
    if let Some(n) = whole {
        let begin = at + minutes(days(&trips[..n]));
        let end = begin + minutes(stay(trips[n]));
        if time::year(begin) != time::year(end) {
            // Earlier, so that the settled voyage ends with its year. The ship then is longer under way at the end.
            wait = end - time::start(time::year(end)) + 12 * HOUR;
            at -= wait;
        }
    }
    let mut out: Vec<Report> = vec![];
    let push = |out: &mut Vec<Report>, at: i64, kind: &str, port: Option<&str>, to: Option<&str>, nm: f64, used: &[(&str, &str, f64)], cargo: Option<f64>| {
        let blank = Report { ship, kind: kind.into(), port: port.and_then(Port::by_code), to_port: to.and_then(Port::by_code), cargo, via: "sample".into(), sample: true, ..Report::default() };
        let uses = |share: f64| used.iter().map(|(f, m, t)| Use { fuel: f.to_string(), machine: m.to_string(), kg: (t * 1000.0 * share).round() }).collect::<Vec<_>>();
        let dist = (nm * 10.0).round() as i64;
        let from = out.last().map_or(at, |r| r.at);
        let turn = time::start(time::year(at));
        if from < turn && turn < at {
            let share = (turn - from) as f64 / (at - from) as f64;
            let (first, all) = (uses(share), uses(1.0));
            let rest = all.iter().zip(&first).map(|(a, b)| Use { kg: a.kg - b.kg, ..a.clone() }).collect();
            let part = (dist as f64 * share).round() as i64;
            let some = |d: i64| (d > 0).then_some(d);
            out.push(Report { at: turn, kind: "noon".into(), used: first, dist: some(part), port: None, to_port: None, cargo: None, ..blank.clone() });
            out.push(Report { at, used: rest, dist: some(dist - part), ..blank });
        } else {
            out.push(Report { at, used: uses(1.0), dist: (dist > 0).then_some(dist), ..blank });
        }
    };
    let mut here = p.from;
    push(&mut out, at, "dep", Some(here), Some(trips[0].0), 0.0, &[], Some(p.cargo));
    let mut off = None;
    for (n, trip) in trips.iter().enumerate() {
        for (k, (days, nm, used)) in trip.1.iter().enumerate() {
            if whole == Some(n) && k == 2 {
                off = Some(at);
            }
            at += minutes(*days);
            let arrives = k + 1 == trip.1.len() && trip.2.is_some();
            push(&mut out, at, if arrives { "arr" } else { "noon" }, arrives.then_some(trip.0), None, *nm, used, None);
        }
        if let Some((days, _, used)) = trip.2 {
            at += minutes(days);
            here = trip.0;
            // Loaded one way, in ballast the other.
            let cargo = if n % 2 == 0 && p.kind != "container" { 0.0 } else { p.cargo };
            push(&mut out, at, "dep", Some(here), trips.get(n + 1).map(|t| t.0), 0.0, used, Some(cargo));
        }
    }
    if wait > 0 {
        let days = wait as f64 / DAY as f64;
        push(&mut out, at + wait, "noon", None, None, days * 288.0, &[("HFO", "main", days * 21.8)], None);
    }
    (out, off)
}

/// False when it is there already.
pub fn load(c: &Connection, now: i64) -> Out<bool> {
    if db::count(c, "SELECT count(*) FROM ships WHERE sample", [])? > 0 {
        return Ok(false);
    }
    let mut j = Journal::default();
    let last = (now - 2 * DAY).div_euclid(DAY) * DAY + 12 * HOUR;
    for p in &FLEET {
        let mut name = p.name.to_string();
        while store::ships(c)?.iter().any(|s| s.name.eq_ignore_ascii_case(&name)) {
            name.push_str(" 2");
        }
        let ship = j.insert(c, "ships", &[("name", json!(name)), ("kind", json!(p.kind)), ("gt", json!(p.gt)), ("dwt", json!(p.dwt)), ("lng_main", json!(p.engine)), ("lng_aux", json!(p.engine)), ("sample", json!(true))])?;
        let (list, off) = reports(p, ship, last);
        for r in &list {
            j.insert(c, "reports", &report_cols(r))?;
        }
        if let Some(from) = off {
            let used = vec![Use { fuel: "MGO".into(), machine: "aux".into(), kg: 12_000.0 }];
            let o = Offhire { id: 0, ship, start: from + 6 * HOUR, stop: from + 44 * HOUR, reason: "offhire".into(), used: Some(used), note: String::new(), sample: true, rev: 1 };
            j.insert(c, "offhires", &[("ship", json!(ship)), ("start", json!(o.start)), ("stop", json!(o.stop)), ("reason", json!(o.reason)), ("used", json!(kept_uses(o.used.as_deref().unwrap_or_default()))), ("sample", json!(true))])?;
            j.insert(c, "parties", &[("ship", json!(ship)), ("name", json!(PARTY)), ("start", json!(list[0].at)), ("share", json!(10_000)), ("eu", json!(true)), ("sample", json!(true))])?;
        }
    }
    j.close(c)?;
    Ok(true)
}

/// Takes the sample ships away with everything of theirs, and gives the token to undo it.
pub fn clear(c: &Connection) -> Out<String> {
    let mut j = Journal::default();
    let ships: Vec<i64> = db::all(c, "SELECT id FROM ships WHERE sample", [], |r| r.get(0))?;
    for ship in ships {
        remove_ship(c, &mut j, ship)?;
    }
    for id in db::all(c, "SELECT id FROM statements WHERE sample", [], |r| r.get::<_, i64>(0))? {
        j.delete(c, "statements", id)?;
    }
    j.close(c)
}

/// A ship with its reports, offhires, parties and confirmed checks. Its statements stay.
pub fn remove_ship(c: &Connection, j: &mut Journal, ship: i64) -> Out<()> {
    for table in ["reports", "offhires", "parties"] {
        for id in db::all(c, &format!("SELECT id FROM {table} WHERE ship = ?1"), [ship], |r| r.get::<_, i64>(0))? {
            j.delete(c, table, id)?;
        }
    }
    for table in ["ship_years", "confirms"] {
        for id in db::all(c, &format!("SELECT id FROM {table} WHERE ship = ?1"), [ship], |r| r.get::<_, String>(0))? {
            j.delete(c, table, id)?;
        }
    }
    j.delete(c, "ships", ship)
}
