//! Estimated distances: the shortest way over our own waypoints, and how much of it lies in emission control areas.
use plugin_kit::serde_json::{Value, from_str};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::sync::OnceLock;

pub type Point = (f64, f64);
/// The zones a person switches, each with its outlines in `sea.json`.
pub const ZONES: [(&str, &[&str]); 5] =
    [("north_sea", &["north_sea"]), ("baltic", &["baltic"]), ("north_america", &["north_america", "north_america_e"]), ("us_caribbean", &["us_caribbean"]), ("mediterranean", &["mediterranean"])];
pub const CANALS: [&str; 3] = ["suez", "panama", "kiel"];
/// Two ports at the same waypoint and nearer than this are joined directly.
const NEAR: f64 = 150.0;
/// A length is put into a zone or not in pieces of about this many miles.
const PIECE: f64 = 10.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub at: Point,
    pub via: Vec<usize>,
    /// A point the person drew. Two of them in a row are joined by a line.
    pub drawn: bool,
}

pub struct Port {
    pub name: String,
    pub country: String,
    pub tz: String,
    pub spot: Spot,
}

struct Lane {
    to: usize,
    canal: Option<&'static str>,
    miles: f64,
    /// Miles by the set of zones they lie in, one bit for each of `ZONES`.
    zones: Vec<(u8, f64)>,
}

pub struct Sea {
    pub points: Vec<Point>,
    lanes: Vec<Vec<Lane>>,
    pub ports: Vec<Port>,
    pub outlines: Vec<(String, Vec<Point>)>,
}

/// How a way is chosen: what a mile costs outside and inside a zone.
#[derive(Clone, Copy)]
pub struct Weigh(pub f64, pub f64);

pub struct Way {
    pub miles: f64,
    pub zone_miles: f64,
    pub points: Vec<Point>,
    pub canals: Vec<&'static str>,
}

/// Which zones and canals count.
#[derive(Clone)]
pub struct Rules {
    pub zones: u8,
    pub canals: Vec<&'static str>,
}

impl Rules {
    pub fn of(zones: &Value, canals: &Value) -> Self {
        Rules { zones: ZONES.iter().enumerate().filter(|(_, (z, _))| zones[*z] == true).map(|(i, _)| 1 << i).sum(), canals: CANALS.into_iter().filter(|c| canals[*c] == true).collect() }
    }
}

pub fn nm(a: Point, b: Point) -> f64 {
    let (p, q) = (a.0.to_radians(), b.0.to_radians());
    let h = ((q - p) / 2.0).sin().powi(2) + p.cos() * q.cos() * ((b.1 - a.1).to_radians() / 2.0).sin().powi(2);
    2.0 * 3440.065 * h.sqrt().min(1.0).asin()
}

/// A point on the great circle, `f` of the way from `a` to `b`.
fn between(a: Point, b: Point, f: f64) -> Point {
    let v = |p: Point| {
        let (t, l) = (p.0.to_radians(), p.1.to_radians());
        [t.cos() * l.cos(), t.cos() * l.sin(), t.sin()]
    };
    let (x, y) = (v(a), v(b));
    let w = x.iter().zip(&y).map(|(p, q)| p * q).sum::<f64>().clamp(-1.0, 1.0).acos();
    if w < 1e-9 {
        return a;
    }
    let s: Vec<f64> = x.iter().zip(&y).map(|(p, q)| (((1.0 - f) * w).sin() * p + (f * w).sin() * q) / w.sin()).collect();
    (s[2].asin().to_degrees(), s[1].atan2(s[0]).to_degrees())
}

fn inside(p: Point, outline: &[Point]) -> bool {
    let mut c = false;
    let mut j = outline.len().wrapping_sub(1);
    for i in 0..outline.len() {
        let ((yi, xi), (yj, xj)) = (outline[i], outline[j]);
        if (yi > p.0) != (yj > p.0) && p.1 < (xj - xi) * (p.0 - yi) / (yj - yi) + xi {
            c = !c;
        }
        j = i;
    }
    c
}

fn point(v: &Value) -> Point {
    (v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0))
}

pub fn sea() -> &'static Sea {
    static SEA: OnceLock<Sea> = OnceLock::new();
    SEA.get_or_init(|| Sea::load(&from_str(include_str!("sea.json")).expect("sea.json is part of the plugin")))
}

impl Sea {
    fn load(v: &Value) -> Self {
        let named = v["waypoints"].as_object().expect("waypoints");
        let index: HashMap<&str, usize> = named.keys().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
        let outlines = v["eca"].as_object().expect("eca").iter().map(|(k, p)| (k.clone(), p.as_array().into_iter().flatten().map(point).collect())).collect();
        let mut sea = Sea { points: named.values().map(point).collect(), lanes: named.iter().map(|_| vec![]).collect(), ports: vec![], outlines };
        let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
        for l in list("lanes") {
            sea.join(index[l["a"].as_str().unwrap()], index[l["b"].as_str().unwrap()], CANALS.into_iter().find(|c| l["canal"] == *c));
        }
        sea.join(index["german_bight"], index["baltic_w"], Some("kiel"));
        for p in list("ports") {
            let s = |k: &str| p[k].as_str().unwrap_or_default().to_string();
            let via = p["via"].as_array().into_iter().flatten().filter_map(|w| index.get(w.as_str()?).copied()).collect();
            sea.ports.push(Port { name: s("name"), country: s("country"), tz: s("tz"), spot: Spot { at: (p["lat"].as_f64().unwrap(), p["lon"].as_f64().unwrap()), via, drawn: false } });
        }
        for (name, country, tz, at, via) in [
            ("Suez Canal", "EG", "Africa/Cairo", (30.6, 32.33), ["suez", "portsaid"]),
            ("Panama Canal", "PA", "America/Panama", (9.1, -79.7), ["balboa", "colon"]),
            ("Kiel Canal", "DE", "Europe/Berlin", (54.3, 9.7), ["german_bight", "baltic_w"]),
        ] {
            sea.ports.push(Port { name: name.into(), country: country.into(), tz: tz.into(), spot: Spot { at, via: via.iter().map(|w| index[w]).collect(), drawn: false } });
        }
        sea
    }

    fn join(&mut self, a: usize, b: usize, canal: Option<&'static str>) {
        let (p, q) = (self.points[a], self.points[b]);
        let (miles, zones) = (nm(p, q), self.zones(p, q));
        self.lanes[a].push(Lane { to: b, canal, miles, zones: zones.clone() });
        self.lanes[b].push(Lane { to: a, canal, miles, zones });
    }

    /// The zones a point lies in.
    pub fn zones_at(&self, p: Point) -> u8 {
        ZONES.iter().enumerate().filter(|(_, (_, names))| self.outlines.iter().any(|(k, o)| names.contains(&k.as_str()) && inside(p, o))).map(|(i, _)| 1 << i).sum()
    }

    fn pieces(a: Point, b: Point) -> impl Iterator<Item = (Point, f64)> {
        let d = nm(a, b);
        let n = (d / PIECE).round().max(1.0);
        (0..n as usize).map(move |i| (between(a, b, (i as f64 + 0.5) / n), d / n))
    }

    fn zones(&self, a: Point, b: Point) -> Vec<(u8, f64)> {
        let mut out: Vec<(u8, f64)> = vec![];
        for (p, d) in Self::pieces(a, b) {
            let z = self.zones_at(p);
            match out.iter_mut().find(|(k, _)| *k == z) {
                Some((_, sum)) => *sum += d,
                None => out.push((z, d)),
            }
        }
        out
    }

    /// The parts of a way that lie in a zone, as points a piece apart.
    pub fn zone_points(&self, way: &[Point], zones: u8) -> Vec<Point> {
        way.windows(2).flat_map(|w| Self::pieces(w[0], w[1])).map(|(p, _)| p).filter(|p| self.zones_at(*p) & zones != 0).collect()
    }

    /// A place that is not in our list, joined to the waypoints nearest to it.
    pub fn place(&self, at: Point, drawn: bool) -> Spot {
        let mut near: Vec<(f64, usize)> = self.points.iter().enumerate().map(|(i, p)| (nm(at, *p), i)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        Spot { at, via: near.iter().take(if drawn { 4 } else { 2 }).map(|(_, i)| *i).collect(), drawn }
    }

    /// The cheapest way through all the spots. None when the canals that are off leave none.
    pub fn way(&self, spots: &[Spot], rules: &Rules, weigh: Weigh) -> Option<Way> {
        let mut out = Way { miles: 0.0, zone_miles: 0.0, points: vec![spots.first()?.at], canals: vec![] };
        for w in spots.windows(2) {
            self.leg(&w[0], &w[1], rules, weigh, &mut out)?;
        }
        Some(out)
    }

    fn price(zones: &[(u8, f64)], rules: &Rules, weigh: Weigh) -> f64 {
        zones.iter().map(|(z, d)| d * if z & rules.zones != 0 { weigh.1 } else { weigh.0 }).sum()
    }

    fn leg(&self, a: &Spot, b: &Spot, rules: &Rules, weigh: Weigh, out: &mut Way) -> Option<()> {
        let direct = nm(a.at, b.at);
        if direct < 1e-6 {
            return Some(());
        }
        let shared = a.via.iter().any(|w| b.via.contains(w));
        let line = (a.drawn && b.drawn) || (shared && direct < NEAR);
        let mut best: Option<(f64, Option<usize>)> = line.then(|| (Self::price(&self.zones(a.at, b.at), rules, weigh) * if a.drawn && b.drawn { 1.0 } else { 1.05 }, None));
        let goal: HashMap<usize, f64> = b.via.iter().map(|w| (*w, Self::price(&self.zones(self.points[*w], b.at), rules, weigh))).collect();
        let mut done: Vec<Option<Option<(usize, usize)>>> = vec![None; self.points.len()];
        let mut open = BinaryHeap::new();
        for w in &a.via {
            open.push(Step(Self::price(&self.zones(a.at, self.points[*w]), rules, weigh), *w, None));
        }
        while let Some(Step(cost, w, from)) = open.pop() {
            if done[w].is_some() {
                continue;
            }
            done[w] = Some(from);
            if let Some(g) = goal.get(&w) && best.is_none_or(|(c, _)| cost + g < c) {
                best = Some((cost + g, Some(w)));
            }
            for (i, l) in self.lanes[w].iter().enumerate() {
                if done[l.to].is_none() && l.canal.is_none_or(|c| rules.canals.contains(&c)) {
                    open.push(Step(cost + Self::price(&l.zones, rules, weigh), l.to, Some((w, i))));
                }
            }
        }
        let zone = |zones: &[(u8, f64)]| zones.iter().filter(|(z, _)| z & rules.zones != 0).map(|(_, d)| d).sum::<f64>();
        let (_, last) = best?;
        let Some(last) = last else {
            let more = if a.drawn && b.drawn { 1.0 } else { 1.05 };
            out.miles += direct * more;
            out.zone_miles += zone(&self.zones(a.at, b.at)) * more;
            out.points.push(b.at);
            return Some(());
        };
        let mut path = vec![last];
        while let Some(Some((from, lane))) = done[path[path.len() - 1]] {
            let l = &self.lanes[from][lane];
            out.miles += l.miles;
            out.zone_miles += zone(&l.zones);
            out.canals.extend(l.canal.filter(|c| !out.canals.contains(c)));
            path.push(from);
        }
        let first = path[path.len() - 1];
        out.miles += nm(a.at, self.points[first]) + nm(self.points[last], b.at);
        out.zone_miles += zone(&self.zones(a.at, self.points[first])) + zone(&self.zones(self.points[last], b.at));
        out.points.extend(path.iter().rev().map(|w| self.points[*w]));
        out.points.push(b.at);
        Some(())
    }
}

/// The cost so far, the waypoint, and the lane it was reached by.
struct Step(f64, usize, Option<(usize, usize)>);

impl PartialEq for Step {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Step {}
impl PartialOrd for Step {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Step {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
    }
}
