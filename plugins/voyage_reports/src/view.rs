//! What the screens read. Nothing here writes.
use crate::calc;
use crate::check::{self, Around};
use crate::data::{self, REPORT, Report, Ship, Voyage};
use crate::label::label;
use crate::model::{self, FIELDS, FUEL_TYPE, Field, GROUPS, KINDS, Kind, Type};
use crate::number;
use crate::ports;
use crate::store::{self, Change, UNSAVED};
use crate::value::{self, DAY};
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::rusqlite::{Connection, params_from_iter, types::Value as Sql};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, Env, db};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const PAGE: usize = 100;
/// Voyages to choose from, and rows without pages.
const MOST_VOYAGES: usize = 200;
const MOST_ROWS: usize = 1000;
const MOST_PORTS: usize = 14;

fn num(v: Option<i64>, dec: u32) -> Value {
    v.map_or(Value::Null, |v| json!(value::number_text(v, dec)))
}

pub fn when(r: &Report) -> Value {
    r.base_at.map_or(Value::Null, |b| value::when(b, r.offset()))
}

fn port_name(env: &Env, r: &Report, key: &str) -> Option<String> {
    r.port(key).map(|(code, name)| ports::label(code, name, &env.lang))
}

/// A port with the name the reader knows it by. Anything else stays as it is.
pub fn named(env: &Env, mut v: Value) -> Value {
    if let Some(name) = v["name"].as_str() {
        v["label"] = json!(ports::label(v["code"].as_str(), name, &env.lang));
    }
    v
}

/// `used`: the fuels no one can take out any more. It costs a look through every report, so only the settings ask for it.
pub fn ship(s: &Ship, used: Option<Vec<String>>) -> Value {
    let mut out: Map<String, Value> =
        ["name", "short", "company", "imo", "own", "numbering", "pitch", "fuels", "mail_to", "mail_lang", "template_id", "master", "chief", "author"].iter().map(|k| (k.to_string(), store::ship_value(s, k))).collect();
    out.insert("id".into(), json!(s.id));
    out.insert("sample".into(), json!(s.sample));
    if let Some(used) = used {
        out.insert("fuels_used".into(), json!(used));
    }
    Value::Object(out)
}

/// The amounts left, by fuel.
fn rob(r: &Report) -> Value {
    let left = r.fields.iter().filter_map(|(k, v)| Some((model::fuel_of(k).filter(|(_, part)| *part == "rob")?.0, v.as_i64()?)));
    left.map(|(name, v)| (name.to_string(), json!(value::number_text(v, 3)))).collect::<Map<_, _>>().into()
}

fn row(r: &Report, voyage: Option<i64>, stops: usize) -> Value {
    let seen = calc::seen(r.clone());
    let spot = |k: &str| seen.num(k).map(|v| value::position_text(v, k == "lat"));
    json!({ "id": r.id, "number": r.number, "kind": r.kind.key(), "place": r.text("place"), "voyage_no": r.text("voyage_no"), "voyage": voyage, "when": when(r), "lat": spot("lat"), "lon": spot("lon"),
        "rob": rob(r), "status": r.status, "sample": r.sample, "stops": stops })
}

/// Of a report that can be sent from here.
fn stops_shown(c: &Connection, ship: &Ship, r: &Report) -> Out<usize> {
    if ship.own { check::stops_of(c, ship, r) } else { Ok(0) }
}

/// The first reports of the voyages of many reports of one ship. Reports of one voyage are asked for once.
#[derive(Default)]
struct Firsts(HashMap<String, Vec<(i64, i64, i64)>>);

impl Firsts {
    fn of(&mut self, c: &Connection, r: &Report) -> Out<Option<i64>> {
        let Some(base) = r.base_at else { return Ok(None) };
        let known = self.0.entry(r.text("voyage_no").trim().to_lowercase()).or_default();
        if let Some((_, _, first)) = known.iter().find(|(from, to, _)| (*from..=*to).contains(&base)) {
            return Ok(Some(*first));
        }
        let Some(first) = store::voyage_first(c, r)? else { return Ok(None) };
        let from = db::one(c, "SELECT base_at FROM reports WHERE id = ?1", [first], |r| r.get(0))?.unwrap_or(base);
        known.push((from, base, first));
        Ok(Some(first))
    }
}

pub fn voyage(env: &Env, v: &Voyage) -> Value {
    let name = |r: Option<&Report>, key: &str| r.and_then(|r| port_name(env, r, key));
    let from = v.legs.first().and_then(|l| l.dep).map(|i| &v.reports[i]);
    let end = v.legs.last();
    let arrived = end.and_then(|l| l.arr).map(|i| &v.reports[i]);
    let bound = v.reports.iter().rev().find(|r| r.fields.contains_key("next_port"));
    // Miles so far. A passage with an empty distance has no sum.
    let dist: Option<i64> = v.legs.iter().map(|l| Some(l.run_dist.or_else(|| (l.arr.is_none() && l.noons.is_empty()).then_some(0))? + l.sb_dist.unwrap_or(0))).sum();
    let time = |t: Option<i64>, near: Option<&Report>| t.map_or(Value::Null, |t| value::when(t, near.map_or(0, Report::offset)));
    json!({
        "first": v.reports.first().map(|r| r.id), "no": v.no,
        "from": name(from, "port").or_else(|| name(v.before.as_ref(), "port")),
        "to": name(arrived, "port").or_else(|| name(bound, "next_port")),
        "dist": num(dist.filter(|_| !v.legs.is_empty()), 1),
        "begins": time(v.begins, v.before.as_ref().or(from).or(v.reports.first())),
        "ends": time(v.ends, v.reports.iter().rfind(|r| r.kind == Kind::Arr)),
        "running": v.running,
    })
}

// ---------- ships ----------
/// Where a ship is and whether today's noon report is there, by the clock of the ship.
pub struct Now {
    pub last: Option<Report>,
    pub at: &'static str,
    pub noon: Option<&'static str>,
    pub noon_id: Option<i64>,
    pub offset: i64,
}

pub fn now(c: &Connection, ship: &Ship) -> Out<Now> {
    let last = store::latest(c, ship.id)?.map(calc::seen);
    let offset = store::ship_offset(last.as_ref());
    let local = store::now_min() + offset;
    let today = local.div_euclid(DAY);
    let at = match &last {
        None => "none",
        Some(l) if l.kind == Kind::Arr || l.in_port() => "port",
        Some(l) if l.kind == Kind::Noon && l.text("place") == "transit" => "transit",
        Some(_) => "sea",
    };
    let sql = "SELECT id, status FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL AND base_at BETWEEN ?2 AND ?3 AND kind = 'noon' AND base_day = ?4 ORDER BY base_at DESC, id DESC LIMIT 1";
    let noon: Option<(i64, String)> = db::one(c, sql, (ship.id, (today - 1) * DAY, (today + 2) * DAY, value::day_text(today)), |r| Ok((r.get(0)?, r.get(1)?)))?;
    let left_today = last.as_ref().filter(|l| l.kind == Kind::Dep).and_then(|l| l.base_at).is_some_and(|b| b + offset >= today * DAY + DAY / 2 - 3 * 60);
    let state = match (&noon, at) {
        (_, "none" | "port") => None,
        (Some((_, status)), _) => Some(match status.as_str() {
            "got" => "got",
            "draft" => "draft",
            _ => "sent",
        }),
        _ if left_today => None,
        _ if local.rem_euclid(DAY) < DAY / 2 => Some("before"),
        _ => Some("missing"),
    };
    Ok(Now { at, noon: state, noon_id: noon.map(|(id, _)| id), offset, last })
}

fn ship_row(env: &Env, s: &Ship, n: &Now) -> Value {
    let last = n.last.as_ref();
    let port = match n.at {
        "port" => last.and_then(|l| port_name(env, l, "port")),
        _ => last.and_then(|l| port_name(env, l, "next_port")),
    };
    json!({ "id": s.id, "name": s.name, "short": s.short, "own": s.own, "sample": s.sample, "at": n.at, "port": port, "to_go": num(last.and_then(|l| l.num("to_go")), 1), "noon": n.noon })
}

pub fn state(app: &App) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let ships = store::ships(&c)?;
    let rows = ships.iter().map(|s| Ok(ship_row(&env, s, &now(&c, s)?))).collect::<Out<Vec<_>>>()?;
    let seen = db::setting(&c, "seen")?.as_i64().filter(|id| ships.iter().any(|s| s.id == *id)).or(ships.first().map(|s| s.id));
    let trash = db::count(&c, "SELECT count(*) FROM reports WHERE deleted_at >= ?1", [store::trash_from()])?;
    let templates: Vec<Value> = store::templates(&c)?.iter().map(store::Template::json).collect();
    let today = value::day_text((store::now_min() + store::own_offset()).div_euclid(DAY));
    Ok(json!({ "rev": db::rev(&c)?, "today": today, "sample": ships.iter().any(|s| s.sample), "seen": seen, "trash": trash, "claude": true, "ships": rows, "templates": templates }))
}

pub fn ship_page(app: &App, id: i64) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let s = data::ship(&c, id)?;
    let n = now(&c, &s)?;
    let last = n.last.as_ref();
    let voyage = match last.map(|l| store::voyage_first(&c, l)).transpose()?.flatten() {
        Some(first) => Some(calc::voyage(&c, first)?),
        None => None,
    };
    let eta = last.and_then(|l| Some(value::when(l.num("eta")?, l.num("eta_offset").unwrap_or_else(|| l.offset()))));
    let unsent = if s.own { db::count(&c, "SELECT count(*) FROM reports WHERE ship_id = ?1 AND status IN ('draft', 'changed') AND deleted_at IS NULL", [id])? } else { 0 };
    let reports = db::count(&c, "SELECT count(*) FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL", [id])?;
    let used = store::fuels_used(&c, &s)?;
    Ok(json!({
        "ship": ship(&s, Some(used)), "big": if matches!(n.at, "sea" | "transit") { "noon" } else { "dep" }, "noon_id": n.noon_id,
        "next_port": last.and_then(|l| port_name(&env, l, "next_port")), "eta": eta, "unsent": unsent, "reports": reports,
        "past": s.own && store::ever_sent(&c, id)?, "next_number": number::ahead(&c, &s, store::ship_day(&c, id)?)?.2, "strip": voyage.as_ref().and_then(|v| strip(&env, v, &n)), "voyage": voyage.as_ref().map(|v| self::voyage(&env, v)),
    }))
}

/// The ports and noon reports of a voyage on one line, by the miles between them.
fn strip(env: &Env, v: &Voyage, n: &Now) -> Option<Value> {
    if v.legs.is_empty() {
        return None;
    }
    let known: Vec<i64> = v.reports.iter().filter(|r| r.kind == Kind::Noon).filter_map(|r| r.num("dist")).collect();
    // An empty distance is drawn as an ordinary day.
    let usual = if known.is_empty() { 3_000 } else { known.iter().sum::<i64>() / known.len() as i64 }.max(1);
    let mut at = 0;
    let (mut points, mut ticks) = (vec![], vec![]);
    let port = |r: &Report, key: &str, time: Option<i64>, at: i64| (json!({ "report": r.id, "name": port_name(env, r, key), "when": time.map(|t| value::when(t, r.offset())), "done": true }), at);
    let mut last: Option<&Report> = None;
    for leg in &v.legs {
        let dep = leg.dep.map(|i| &v.reports[i]);
        if let Some(d) = dep {
            // The port it arrived in is the port it leaves.
            if last.is_none_or(|l| l.kind != Kind::Arr) {
                points.push(port(d, "port", d.num("last_line").or(d.base_at), at));
            }
            at += d.num("sb_dist").unwrap_or(0);
            last = Some(d);
        }
        for r in leg.noons.iter().chain(&leg.arr).map(|i| &v.reports[*i]) {
            let went = r.num("dist").unwrap_or(usual);
            if let Some((first, days)) = calc::skipped(r, last) {
                for d in 0..days.min(60) {
                    ticks.push((json!({ "report": null, "day": value::day_text(first + d), "dist": null, "state": "missing" }), at + went * (d + 1) / (days + 1)));
                }
            }
            at += went;
            if r.kind == Kind::Arr {
                at += r.num("sb_dist").unwrap_or(0);
                points.push(port(r, "port", r.base_at, at));
            } else {
                ticks.push((json!({ "report": r.id, "day": r.base_day, "dist": num(r.num("dist"), 1), "state": "done" }), at));
            }
            last = Some(r);
        }
    }
    let done = at;
    let now = n.last.as_ref()?;
    let mut end = done;
    if n.at != "port" {
        let left = now.num("to_go").unwrap_or(if done > 0 { done / 3 } else { usual }).max(1);
        end = done + left;
        let eta = now.num("eta").map(|e| value::when(e, now.num("eta_offset").unwrap_or_else(|| now.offset())));
        points.push((json!({ "report": null, "name": port_name(env, now, "next_port"), "when": eta, "done": false }), end));
        if matches!(n.noon, Some("missing" | "before")) {
            let today = value::day_text((store::now_min() + n.offset).div_euclid(DAY));
            ticks.push((json!({ "report": null, "day": today, "dist": null, "state": "today" }), done + usual.min(left / 2)));
        }
    }
    let pos = |at: i64| (at as f64 / end.max(1) as f64 * 1000.0).round() / 10.0;
    let place = |all: Vec<(Value, i64)>| -> Vec<Value> {
        all.into_iter()
            .map(|(mut v, at)| {
                v["pos"] = json!(pos(at));
                v
            })
            .collect()
    };
    Some(json!({ "ports": place(points), "ticks": place(ticks), "done": pos(done) }))
}

// ---------- reports ----------
#[derive(Default)]
pub struct Find {
    pub from: String,
    pub to: String,
    pub kinds: Vec<Kind>,
    pub q: String,
    pub unsent: bool,
}

impl Find {
    pub fn of(args: &Value) -> Find {
        let day = |k: &str| value::day_of(&s(args, k)).map(value::day_text).unwrap_or_default();
        Find {
            from: day("from"),
            to: day("to"),
            kinds: args["kinds"].as_array().into_iter().flatten().filter_map(|k| Kind::of(k.as_str()?)).collect(),
            q: s(args, "q"),
            unsent: args["unsent"].as_bool().unwrap_or(false),
        }
    }

    /// The conditions for reports without a time and for the others, with one list of values.
    fn sql(&self, ship: i64) -> (String, String, Vec<Sql>) {
        let mut all = "ship_id = ?1 AND deleted_at IS NULL".to_string();
        let mut vals: Vec<Sql> = vec![ship.into()];
        if !self.kinds.is_empty() && self.kinds.len() < KINDS.len() {
            all += &format!(" AND kind IN ({})", self.kinds.iter().map(|k| format!("'{}'", k.key())).collect::<Vec<_>>().join(", "));
        }
        if self.unsent {
            all += " AND status IN ('draft', 'changed')";
        }
        if !self.q.is_empty() {
            let q = self.q.to_lowercase().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            vals.push(format!("%{q}%").into());
            all += &format!(" AND (number LIKE ?{n} ESCAPE '\\' OR voyage_key LIKE ?{n} ESCAPE '\\')", n = vals.len());
        }
        let mut timed = format!("{all} AND base_at IS NOT NULL");
        // The days are those where the ship was. The index knows only UTC: it narrows, `base_day` decides.
        for (day, sign, edge) in [(&self.from, ">=", -DAY), (&self.to, "<=", 2 * DAY)] {
            if let Some(d) = value::day_of(day) {
                vals.push(day.clone().into());
                timed += &format!(" AND base_at {sign} {} AND base_day {sign} ?{}", d * DAY + edge, vals.len());
            }
        }
        (format!("{all} AND base_at IS NULL"), timed, vals)
    }

    pub fn count(&self, c: &Connection, ship: i64) -> Out<(i64, i64)> {
        let (open, timed, vals) = self.sql(ship);
        let n = |cond: &str| -> Out<i64> {
            let used = (1..=vals.len()).rev().find(|i| cond.contains(&format!("?{i}"))).unwrap_or(0);
            Ok(db::count(c, &format!("SELECT count(*) FROM reports WHERE {cond}"), params_from_iter(&vals[..used]))?)
        };
        Ok((n(&open)?, n(&timed)?))
    }

    /// The newest first, those without a time on top. `up`: the oldest first, those without a time at the end.
    pub fn rows(&self, c: &Connection, ship: i64, skip: usize, most: usize, up: bool) -> Out<Vec<Report>> {
        let (open, timed, vals) = self.sql(ship);
        let get = |cond: &str, order: &str, skip: usize, most: usize| -> Out<Vec<Report>> {
            let used = (1..=vals.len()).rev().find(|i| cond.contains(&format!("?{i}"))).unwrap_or(0);
            Ok(db::all(c, &format!("SELECT {REPORT} FROM reports WHERE {cond} ORDER BY {order} LIMIT {most} OFFSET {skip}"), params_from_iter(&vals[..used]), Report::read)?)
        };
        let (n_open, n_timed) = self.count(c, ship)?;
        let parts = if up { [(&timed, "base_at, id", n_timed), (&open, "id", n_open)] } else { [(&open, "id DESC", n_open), (&timed, "base_at DESC, id DESC", n_timed)] };
        let (mut out, mut skip) = (vec![], skip);
        for (cond, order, n) in parts {
            if out.len() < most {
                out.extend(get(cond, order, skip, most - out.len())?);
            }
            skip = skip.saturating_sub(n as usize);
        }
        Ok(out)
    }
}

pub fn list(app: &App, args: &Value) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let s = data::ship(&c, args["ship"].as_i64().unwrap_or(0))?;
    let find = Find::of(args);
    let skip = args["offset"].as_u64().unwrap_or(0) as usize;
    let (a, b) = find.count(&c, s.id)?;
    let total = (a + b) as usize;
    let mut firsts = Firsts::default();
    let mut voyages = BTreeMap::new();
    let mut rows = vec![];
    for r in find.rows(&c, s.id, skip, PAGE, false)? {
        let first = firsts.of(&c, &r)?;
        if let Some(f) = first && !voyages.contains_key(&f.to_string()) {
            voyages.insert(f.to_string(), voyage(&env, &calc::voyage(&c, f)?));
        }
        rows.push(row(&r, first, stops_shown(&c, &s, &r)?));
    }
    Ok(json!({ "more": skip + rows.len() < total, "rows": rows, "voyages": voyages, "total": total }))
}

pub fn send_list(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let s = data::ship(&c, args["ship"].as_i64().unwrap_or(0))?;
    let mut firsts = Firsts::default();
    let found = if s.own { Find { kinds: vec![], q: String::new(), ..Find::of(args) }.rows(&c, s.id, 0, MOST_ROWS, true)? } else { vec![] };
    let rows = found.iter().map(|r| Ok(row(r, firsts.of(&c, r)?, check::stops_of(&c, &s, r)?))).collect::<Out<Vec<_>>>()?;
    Ok(json!({ "rows": rows }))
}

/// What was sent in the last three months, a line for each time.
pub fn past_sends(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let ship = data::ship(&c, args["ship"].as_i64().unwrap_or(0))?;
    let from = plugin_kit::now_ms() - 92 * DAY * 60_000;
    let rows: Vec<Value> = store::past_sends(&c, ship.id, from)?
        .into_iter()
        .map(|s| json!({ "at": s.at, "how": s.how, "ids": s.ids, "from": s.from, "to": s.to, "n": s.ids.len() + s.gone, "changed": s.changed, "gone": s.gone }))
        .collect();
    Ok(json!({ "rows": rows }))
}

/// How the next number would look with another form, before it is kept.
pub fn next_number(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let mut ship = data::ship(&c, args["ship"].as_i64().unwrap_or(0))?;
    ship.numbering = s(args, "numbering");
    Ok(match number::wrong(&ship.numbering) {
        Some(bad) => json!({ "next": null, "bad": bad }),
        None => json!({ "next": number::ahead(&c, &ship, store::ship_day(&c, ship.id)?)?.2, "bad": null }),
    })
}

pub fn trash(app: &App) -> Rpc {
    let c = app.db()?;
    let names: HashMap<i64, String> = store::ships(&c)?.into_iter().map(|s| (s.id, s.name)).collect();
    let sql = format!("SELECT {REPORT} FROM reports WHERE deleted_at IS NOT NULL AND deleted_at >= ?1 ORDER BY deleted_at DESC, id DESC LIMIT {MOST_ROWS}");
    let rows: Vec<Value> = db::all(&c, &sql, [store::trash_from()], Report::read)?
        .iter()
        .map(|r| {
            let mut v = row(r, None, 0);
            (v["deleted_at"], v["ship_name"]) = (json!(r.deleted_at), json!(names.get(&r.ship_id)));
            v
        })
        .collect();
    Ok(json!({ "rows": rows }))
}

/// Every key a report of this kind can hold, in the order of the screen.
pub fn keys(kind: Kind, fuels: &[String]) -> Vec<String> {
    let mut out = vec![];
    for g in GROUPS {
        if g == "fuel" {
            out.extend(fuels.iter().flat_map(|f| model::fuel_parts(kind).iter().map(move |p| model::fuel_key(f, p))));
        }
        out.extend(FIELDS.iter().filter(|f| f.group == g && f.is_on(kind)).map(|f| f.key.to_string()));
    }
    out
}

/// The filled fields as the contract sends them, with what follows from others.
pub fn values(env: &Env, a: &Around, r: &Report) -> Map<String, Value> {
    let locked = a.dep_full_away().is_some();
    let mut out = Map::new();
    for key in r.fields.keys() {
        if locked && key == "full_away" {
            continue;
        }
        let kind = if model::fuel_of(key).is_some() { Some(FUEL_TYPE) } else { model::field(r.kind, key).map(|f| f.kind) };
        let Some(kind) = kind else { continue };
        let mut text = store::field_text(kind, r, key);
        if kind == Type::Port {
            text = named(env, text);
        }
        out.insert(key.clone(), text);
    }
    for key in ["hours", "eta_offset"] {
        if let Some(t) = store::derived(a, key) {
            out.insert(key.into(), json!(t));
        }
    }
    out
}

pub fn report(c: &Connection, env: &Env, r: &Report) -> Rpc {
    let s = data::ship(c, r.ship_id)?;
    let a = Around::of(c, &s, r)?;
    let (seen, last) = (&a.r, a.last.as_ref());
    let saved = r.id != UNSAVED;
    let mut auto = r.auto.clone();
    auto.extend(["hours", "eta_offset"].into_iter().filter(|k| store::derived(&a, k).is_some()).map(String::from));
    let fuels = calc::fuels(&s, &[r]);
    let (mut sums, mut expect) = (Map::new(), Map::new());
    for f in &fuels {
        let [port, sea, sb] = ["port", "sea", "sb"].map(|w| num(calc::used(seen, f, w).all(), 3));
        sums.insert(f.clone(), json!({ "port": port, "sea": sea, "sb": sb, "all": num(calc::burnt(seen, f), 3) }));
        let want = calc::expect(seen, last, f);
        // Below zero is said by a check.
        let n = num(want.ok().filter(|w| *w >= 0), 3);
        let fill = if seen.fuel(f, "rob").is_none() { n.clone() } else { Value::Null };
        expect.insert(f.clone(), json!({ "value": n, "why": want.err(), "auto": fill }));
    }
    let labels: Map<String, Value> = keys(r.kind, &fuels).into_iter().map(|k| (k.clone(), json!(label(env, &env.lang, r.kind, &k)))).collect();
    let checks: Vec<Value> = check::all(c, &a)?.iter().map(|k| k.json(env, r.kind)).collect();
    let sent: Vec<Value> = if saved { db::all(c, "SELECT at, how FROM sends WHERE report_id = ?1 ORDER BY id", [r.id], |r| Ok(json!({ "at": r.get::<_, i64>(0)?, "how": r.get::<_, String>(1)? })))? } else { vec![] };
    let files: Vec<Value> = if saved { store::files(c, r.id)?.iter().map(|f| json!({ "id": f.id, "name": f.name, "mime": f.mime, "size": f.size })).collect() } else { vec![] };
    let away = a.dep_full_away();
    Ok(json!({
        "id": saved.then_some(r.id), "ship": ship(&s, None), "number": r.number, "kind": r.kind.key(), "status": r.status, "editable": s.own && r.deleted_at.is_none(), "deleted": r.deleted_at.is_some(),
        "received_at": r.received_at, "saved_at": saved.then_some(r.changed_at), "sample": r.sample, "edits": r.edits, "sent": sent, "files": files,
        "values": values(env, &a, r), "auto": auto, "locked": if away.is_some() { json!(["full_away"]) } else { json!([]) },
        "dep_values": away.map_or(json!({}), |t| json!({ "full_away": value::time_text(t, r.offset()) })),
        "voyage": if saved { store::voyage_first(c, r)? } else { None },
        "sides": last.map(|l| json!({ "lat": l.num("lat").map(|v| if v < 0 { "S" } else { "N" }), "lon": l.num("lon").map(|v| if v < 0 { "W" } else { "E" }) })),
        "last": last.map(|l| json!({ "id": l.id, "kind": l.kind.key(), "when": when(l), "rob": rob(l) })),
        "sums": sums, "expect": expect, "calc": calc_json(env, &a), "eta_hint": eta_hint(seen), "gaps": gaps(&a), "checks": checks, "missing": a.missing(), "labels": labels,
    }))
}

fn eta_hint(r: &Report) -> Option<String> {
    let min = calc::sailing(r.num("to_go")?, r.num("plan_speed")?)?;
    Some(value::time_text(r.base_at? + min, r.num("eta_offset").unwrap_or_else(|| r.offset())))
}

/// Minutes from the time above, by field.
fn gaps(a: &Around) -> Value {
    let (mut out, mut above) = (Map::new(), None);
    for f in FIELDS.iter().filter(|f| f.group == "times" && f.is_on(a.r.kind)) {
        let own = a.r.num(f.key);
        let Some(t) = (if f.key == "full_away" { a.dep_full_away().or(own) } else { own }) else { continue };
        if let Some(b) = above {
            out.insert(f.key.into(), json!(t - b));
        }
        above = Some(t);
    }
    out.into()
}

/// The counted values, also where the person wrote other ones: those are in `values`.
fn calc_json(env: &Env, a: &Around) -> Value {
    let (r, run) = (&a.r, a.counted());
    let mut why = Map::new();
    if (r.kind == Kind::Noon && !r.in_port()) || r.kind == Kind::Arr {
        if run.min.is_none_or(|m| m <= 0) {
            why.insert(
                if r.kind == Kind::Arr { "run_hours" } else { "hours" }.into(),
                json!(match (&a.last, a.dep()) {
                    (None, _) if r.kind == Kind::Noon => "no_calc.first",
                    (_, None) if r.kind == Kind::Arr || a.last.as_ref().is_some_and(|l| l.kind == Kind::Arr || l.in_port()) => "no_calc.no_dep",
                    _ => "no_calc.times",
                }),
            );
        }
        if a.ship.pitch.is_none() {
            why.extend(["slip", "engine_speed", "engine_dist"].map(|k| (k.to_string(), json!("no_calc.pitch"))));
        }
    }
    let mut out = json!({ "hours": if r.kind == Kind::Noon { run.min } else { None }, "speed": num(run.speed, 2), "rpm": num(run.rpm, 2), "slip": num(run.slip, 2),
        "engine_speed": num(run.engine_speed, 2), "engine_dist": num(run.engine_dist, 2) });
    if let Some((leg, noons)) = &a.leg {
        if let Some(n) = leg.gap.map(|i| &noons[i]) {
            let date = n.base_day.as_deref().and_then(|d| d.get(5..)).unwrap_or_default().to_string();
            why.insert("run_dist".into(), json!(env.texts.t(&env.lang, "no_calc.dist", &[("date", date)])));
            out["gap"] = json!(n.id);
        }
        let zone = a.dep().map(|d| r.offset() - d.offset()).map(|m| format!("{}{}:{:02}", if m < 0 { "-" } else if m > 0 { "+" } else { "" }, m.abs() / 60, m.abs() % 60));
        out["run_dist"] = num(leg.run_dist, 1);
        (out["run_hours"], out["sb_hours"], out["passage"]) = (json!(leg.run_min), json!(leg.sb_min), json!(leg.sail_min));
        (out["avg_speed"], out["zone"]) = (num(leg.avg_speed, 2), json!(zone));
    }
    out["why"] = why.into();
    out
}

/// The ids of the checks that would be left if `changes` were saved. Nothing is.
pub fn check_changes(app: &App, id: i64, changes: &[(String, String)]) -> Out<Vec<String>> {
    let c = app.db()?;
    let mut r = data::report(&c, id)?;
    let s = data::ship(&c, r.ship_id)?;
    let changes: Vec<Change> = changes.iter().map(|(key, to)| Change { key: key.clone(), from: None, to: json!(to) }).collect();
    let said = store::apply(&Around::of(&c, &s, &r)?, &mut r, &changes, false);
    let left = check::all(&c, &Around::of(&c, &s, &r)?)?;
    // A value the field cannot hold solves nothing.
    Ok(left.into_iter().map(|k| k.id).chain(said.errors.keys().map(|k| format!("bad:{k}"))).collect())
}

pub fn voyages(app: &App, ship: i64) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let sql = "SELECT id, voyage_key, base_at FROM reports INDEXED BY reports_by_voyage WHERE ship_id = ?1 AND voyage_key > '' AND deleted_at IS NULL AND base_at IS NOT NULL ORDER BY voyage_key, base_at, id";
    let all: Vec<(i64, String, i64)> = db::all(&c, sql, [ship], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let mut found: Vec<(i64, i64)> = vec![];
    for (i, (id, key, at)) in all.iter().enumerate() {
        match (i.checked_sub(1).map(|p| &all[p]), found.last_mut()) {
            (Some((_, k, before)), Some(f)) if k == key && at - before <= calc::YEAR => f.1 = *at,
            _ => found.push((*id, *at)),
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.1));
    let rows = found.iter().take(MOST_VOYAGES).map(|(first, _)| Ok(voyage(&env, &calc::voyage(&c, *first)?))).collect::<Out<Vec<_>>>()?;
    Ok(json!({ "rows": rows }))
}

// ---------- the rest ----------
pub fn widget(app: &App) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let ships = store::ships(&c)?;
    let (mut noon, mut eta) = (vec![], vec![]);
    for s in &ships {
        let n = now(&c, s)?;
        if let Some(state) = n.noon {
            noon.push(json!({ "ship": s.id, "id": n.noon_id, "name": s.name, "state": state }));
        }
        if let Some((l, t)) = n.last.as_ref().and_then(|l| Some((l, l.num("eta")?))) {
            let when = value::when(t, l.num("eta_offset").unwrap_or_else(|| l.offset()));
            eta.push((t, json!({ "ship": s.id, "name": s.name, "port": port_name(&env, l, "next_port"), "when": when, "to_go": num(l.num("to_go"), 1), "passed": t < store::now_min() })));
        }
    }
    eta.sort_by_key(|(t, _)| *t);
    let eta: Vec<Value> = eta.into_iter().map(|(_, v)| v).collect();
    Ok(json!({ "sample": !ships.is_empty() && ships.iter().all(|s| s.sample), "noon": noon, "eta": eta, "ships": ships.len() }))
}

pub fn find_ports(app: &App, args: &Value) -> Rpc {
    let (c, lang) = (app.db()?, app.env().lang);
    let (q, country) = (s(args, "q"), s(args, "country").to_uppercase());
    // Ports of the latest reports, one that is on no list too.
    let sql = "SELECT json_extract(fields, '$.port'), json_extract(fields, '$.next_port') FROM (SELECT fields FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL ORDER BY base_at DESC, id DESC LIMIT 300)";
    let used = db::all(&c, sql, [args["ship"].as_i64()], |r| Ok([r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?]))?;
    let mut recent: Vec<(Option<String>, String)> = vec![];
    for p in used.into_iter().flatten().flatten().filter_map(|t| plugin_kit::serde_json::from_str::<Value>(&t).ok()) {
        let one = (p["code"].as_str().map(String::from), p["name"].as_str().unwrap_or_default().to_string());
        if !recent.contains(&one) {
            recent.push(one);
        }
    }
    let found = if q.is_empty() && country.is_empty() { vec![] } else { ports::find(&q, &country) };
    let known = |code: &str| found.iter().any(|p| p.code == code);
    let plain = q.to_lowercase();
    let fits = |code: Option<&str>, name: &str| match code {
        Some(code) => (q.is_empty() && country.is_empty()) || known(code),
        None => country.is_empty() && name.to_lowercase().contains(&plain),
    };
    let line = |code: Option<&str>, name: &str| json!({ "code": code, "name": name, "label": ports::label(code, name, &lang), "country": code.map(|c| &c[..2]) });
    let mut rows: Vec<Value> = recent.iter().filter(|(code, name)| fits(code.as_deref(), name)).map(|(code, name)| line(code.as_deref(), name)).collect();
    rows.extend(found.iter().filter(|p| !recent.iter().any(|(code, _)| code.as_deref() == Some(p.code))).map(|p| line(Some(p.code), p.name)));
    rows.truncate(MOST_PORTS);
    let countries: BTreeSet<&str> = ports::PORTS.iter().map(|p| &p.code[..2]).collect();
    Ok(json!({ "rows": rows, "countries": countries }))
}

/// What the screen draws its forms from.
pub fn fields() -> Value {
    let on = |f: &dyn Fn(Kind) -> bool| KINDS.into_iter().filter(|k| f(*k)).map(Kind::key).collect::<Vec<_>>();
    let one = |f: &Field| {
        let (name, dec, min, max, options, letters) = match f.kind {
            Type::Text(n) => ("text", 0, None, None, None, Some(n)),
            Type::Long(n) => ("long", 0, None, None, None, Some(n)),
            Type::Num(dec, min, max) => ("num", dec, Some(min), Some(max), None, None),
            Type::Span => ("span", 0, None, None, None, None),
            Type::Time => ("time", 0, None, None, None, None),
            Type::Lat => ("lat", 0, None, None, None, None),
            Type::Lon => ("lon", 0, None, None, None, None),
            Type::Port => ("port", 0, None, None, None, None),
            Type::Offset => ("offset", 0, None, None, None, None),
            Type::Pick(all) => ("pick", 0, None, None, Some(all), None),
            Type::Yes => ("yes", 0, None, None, None, None),
            Type::Anchorages => ("anchorages", 0, None, None, None, None),
        };
        let (at_sea, in_port) = (on(&|k| f.needed(k, "sea")), on(&|k| f.needed(k, "port")));
        let need = match (at_sea.contains(&"noon"), in_port.contains(&"noon")) {
            (true, false) => "sea",
            (false, true) => "port",
            _ if at_sea.is_empty() => "no",
            _ => "yes",
        };
        let place = ["", "sea", "port", "both"][f.place as usize];
        let need_on: Vec<&str> = KINDS.into_iter().map(Kind::key).filter(|k| at_sea.contains(k) || in_port.contains(k)).collect();
        json!({ "key": f.key, "on": on(&|k| f.is_on(k)), "group": f.group, "type": name, "dec": dec, "min": min, "max": max, "unit": f.unit, "options": options, "max_len": letters,
            "need": need, "need_on": need_on, "fold_on": on(&|k| f.folds(k)), "place": place })
    };
    let offsets: Vec<String> = (-48_i64..=56).map(|q| q * 15).filter(|m| m % 60 == 0 || [30, 45].contains(&(m % 60).abs())).map(value::offset_text).collect();
    let parts = |k| model::fuel_parts(k);
    json!({ "groups": GROUPS, "fuel_parts": { "dep": parts(Kind::Dep), "noon": parts(Kind::Noon), "arr": parts(Kind::Arr) },
        "fields": FIELDS.iter().map(one).collect::<Vec<_>>(), "offsets": offsets, "slots": crate::mail::slots() })
}
