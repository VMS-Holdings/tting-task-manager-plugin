//! What stands in the way of sending a report, and what is worth a second look.
use crate::calc::{self, Run, SLACK};
use crate::data::{self, Leg, REPORT, Report, Ship};
use crate::label::label;
use crate::model::{self, FIELDS, Kind};
use crate::value::{self, DAY};
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, db};

/// What goes into a sentence.
#[derive(Debug, Clone, PartialEq)]
pub enum Say {
    Text(String),
    /// The name of a field.
    Field(String),
    /// A stored number and its decimals.
    Num(i64, u32),
    Day(i64),
}

#[derive(Debug, Clone)]
pub struct Check {
    pub id: String,
    pub stop: bool,
    /// The locale key below `check.` and what it holds.
    pub says: (&'static str, Vec<(&'static str, Say)>),
    pub more: Option<(&'static str, Vec<(&'static str, Say)>)>,
    /// The field to go to.
    pub key: String,
    /// The stored values it is about: it comes back once one of them changes.
    pub about: String,
    pub accepted: bool,
    pub fixes: Vec<(String, i64)>,
    /// Whether looking for the cause makes sense.
    pub why: bool,
}

/// A report among its neighbours, all without hidden fields.
pub struct Around {
    pub ship: Ship,
    pub r: Report,
    pub last: Option<Report>,
    /// The departure or arrival before it.
    pub turn: Option<Report>,
    /// Of an arrival: the leg it ends, and its noon reports.
    pub leg: Option<(Leg, Vec<Report>)>,
}

impl Around {
    pub fn of(c: &Connection, ship: &Ship, r: &Report) -> Out<Around> {
        let r = calc::seen(r.clone());
        let last = calc::before(c, &r)?;
        let turn = match &last {
            Some(l) if l.kind != Kind::Noon => Some(l.clone()),
            Some(_) => calc::turn(c, &r)?,
            None => None,
        };
        let leg = if r.kind == Kind::Arr { Some(calc::leg_of(c, &r, turn.as_ref(), ship)?) } else { None };
        Ok(Around { ship: ship.clone(), r, last, turn, leg })
    }

    /// The departure of the passage this report is on.
    pub fn dep(&self) -> Option<&Report> {
        self.turn.as_ref().filter(|t| t.kind == Kind::Dep)
    }

    /// Of an arrival: when it went to sea speed, as the departure says.
    pub fn dep_full_away(&self) -> Option<i64> {
        (self.r.kind == Kind::Arr).then(|| self.dep()?.num("full_away"))?
    }

    /// What the numbers say, without what was written by hand.
    pub fn counted(&self) -> Run {
        let run = calc::counted(&self.r, self.last.as_ref(), &self.ship);
        let Some((leg, _)) = &self.leg else { return run };
        let turned = leg.revs.zip(self.ship.pitch);
        let time = leg.run_min.filter(|m| *m > 0);
        Run {
            min: leg.run_min,
            speed: leg.run_speed,
            rpm: leg.revs.zip(time).and_then(|(n, t)| calc::rpm(n, t)),
            slip: turned.zip(leg.run_dist).and_then(|((n, p), d)| calc::slip(d, p, n)),
            engine_speed: turned.zip(time).and_then(|((n, p), t)| calc::engine_speed(p, n, t)),
            engine_dist: turned.and_then(|(n, p)| calc::engine_dist(p, n)),
        }
    }

    pub fn fuels(&self) -> Vec<String> {
        calc::fuels(&self.ship, &[&self.r])
    }

    /// Needed fields that are empty.
    pub fn missing(&self) -> Vec<String> {
        let r = &self.r;
        let place = r.text("place");
        let locked = self.dep_full_away().is_some();
        let empty = |k: &str| !r.fields.contains_key(k);
        let plain = FIELDS.iter().filter(|f| f.shows(r.kind, place) && f.needed(r.kind, place)).map(|f| f.key.to_string()).filter(|k| !(locked && k == "full_away"));
        plain.chain(self.ship.fuels.iter().map(|f| model::fuel_key(f, "rob"))).filter(|k| empty(k)).collect()
    }
}

/// Neighbouring digits swapped, ten times and a tenth of `v`, in the digits a person would have typed.
fn slips(v: i64, dec: u32) -> Vec<i64> {
    let text = value::number_text(v, dec);
    let digits: Vec<usize> = text.char_indices().filter(|(_, c)| c.is_ascii_digit()).map(|(i, _)| i).collect();
    let mut out: Vec<i64> = digits
        .windows(2)
        .filter_map(|w| {
            let mut b = text.clone().into_bytes();
            b.swap(w[0], w[1]);
            value::number(std::str::from_utf8(&b).ok()?, dec).ok()
        })
        .collect();
    out.push(v * 10);
    if v % 10 == 0 {
        out.push(v / 10);
    }
    out.retain(|x| *x != v);
    out.sort_unstable();
    out.dedup();
    out
}

/// Values of one field each that would make the fuel add up. None when there are too many to mean anything.
fn fixes(r: &Report, last: &Report, fuel: &str) -> Vec<(String, i64)> {
    let parts = calc::fuel_parts(r).filter(|p| *p != "in");
    let mut out = vec![];
    for part in parts {
        let key = model::fuel_key(fuel, part);
        let Some(v) = r.num(&key) else { continue };
        for to in slips(v, 3) {
            let mut tried = r.clone();
            tried.fields.insert(key.clone(), json!(to));
            let fits = calc::expect(&tried, Some(last), fuel).is_ok_and(|want| want >= 0 && (want - tried.fuel(fuel, "rob").unwrap_or(i64::MIN / 2)).abs() <= SLACK);
            if fits && to <= 20_000_000 {
                out.push((key.clone(), to));
            }
        }
    }
    if out.len() > 3 { vec![] } else { out }
}

pub fn all(c: &Connection, a: &Around) -> Out<Vec<Check>> {
    let (r, last) = (&a.r, a.last.as_ref());
    let mut out: Vec<Check> = vec![];
    let mut add = |stop: bool, id: String, says: (&'static str, Vec<(&'static str, Say)>), key: &str, about: Value| {
        out.push(Check { id, stop, says, more: None, key: key.to_string(), about: about.to_string(), accepted: false, fixes: vec![], why: false });
        out.len() - 1
    };
    let field = |k: &str| Say::Field(k.to_string());

    // ---------- what stops ----------
    let mut pairs: Vec<(&str, &str)> = vec![];
    match r.kind {
        Kind::Dep => pairs.push(("last_line", "full_away")),
        Kind::Noon => {}
        Kind::Arr => pairs.extend([("full_away", "standby"), ("standby", "first_line"), ("anchor_down", "anchor_up")]),
    }
    let time = |k: &str| if k == "full_away" { a.dep_full_away().or_else(|| r.num(k)) } else { r.num(k) };
    for (early, late) in pairs {
        if time(early).zip(time(late)).is_some_and(|(e, l)| l < e) {
            add(true, format!("order:{late}"), ("order", vec![("later", field(late)), ("earlier", field(early))]), late, json!([]));
        }
    }
    if r.num("anchor_down").is_some() && r.num("anchor_up").is_none() {
        add(true, "missing:anchor_up".into(), ("missing", vec![("field", field("anchor_up"))]), "anchor_up", json!([]));
    }
    for (n, row) in r.fields.get("anchorages").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let place = row["place"].as_str().filter(|p| !p.is_empty()).map_or_else(|| format!("#{}", n + 1), String::from);
        match (row["down"].as_i64(), row["up"].as_i64()) {
            (_, None) => add(true, format!("anchor_open:{n}"), ("anchor_open", vec![("place", Say::Text(place))]), "anchorages", json!([])),
            (None, _) => add(true, format!("anchor_from:{n}"), ("missing", vec![("field", field("anchor_down"))]), "anchorages", json!([])),
            (Some(d), Some(u)) if u < d => add(true, format!("order:anchorages:{n}"), ("order", vec![("later", field("anchor_up")), ("earlier", field("anchor_down"))]), "anchorages", json!([])),
            _ => continue,
        };
    }
    let base_key = match r.kind {
        Kind::Dep if r.num("full_away").is_none() => "last_line",
        Kind::Dep => "full_away",
        Kind::Noon => "at",
        Kind::Arr if r.num("first_line").is_none() => "standby",
        Kind::Arr => "first_line",
    };
    if r.base_at.is_some_and(|b| b > plugin_kit::now_ms() / 60_000 + DAY) {
        add(true, "future".into(), ("future", vec![]), base_key, json!([]));
    }

    // ---------- fuel ----------
    let mut fuel_checks = vec![];
    if let Some(last) = last.filter(|l| calc::comparable(r, l).is_ok()) {
        for fuel in a.fuels() {
            let key = model::fuel_key(&fuel, "rob");
            let name = || ("fuel", Say::Text(fuel.clone()));
            let Some(had) = last.fuel(&fuel, "rob") else { continue };
            let got = r.fuel(&fuel, "in").unwrap_or(0);
            let (rob, want) = (r.num(&key), calc::expect(r, Some(last), &fuel).ok());
            let about = json!([had, got, rob, calc::burnt(r, &fuel)]);
            let at = if let Some(rob) = rob.filter(|n| *n > had + got + SLACK) {
                let i = add(true, format!("rob_grew:{fuel}"), ("rob_grew", vec![name(), ("diff", Say::Num(rob - had - got, 3))]), &key, about);
                (i, Some(("rob_grew_do", vec![])))
            } else if want.is_some_and(|w| w < -SLACK) {
                let first = calc::fuel_parts(r).find(|p| *p != "in" && *p != "rob" && r.fuel(&fuel, p).is_some()).unwrap_or("rob");
                (add(false, format!("overused:{fuel}"), ("overused", vec![name()]), &model::fuel_key(&fuel, first), about), None)
            } else if let Some((rob, want)) = rob.zip(want).filter(|(n, w)| (n - w).abs() > SLACK) {
                let i = add(false, format!("rob_off:{fuel}"), ("rob_off", vec![name(), ("diff", Say::Num((rob - want).abs(), 3))]), &key, about);
                (i, Some(("rob_off_do", vec![("now", Say::Num(rob, 3)), ("want", Say::Num(want, 3))])))
            } else {
                continue;
            };
            fuel_checks.push((at.0, at.1, fixes(r, last, &fuel)));
        }
    }

    // ---------- the row of reports ----------
    let days = |base: Option<i64>, r: &Report| base.map(|b| (b + r.offset()).div_euclid(DAY));
    if r.kind == Kind::Noon
        && let (Some(base), Some(day)) = (r.base_at, days(r.base_at, r))
    {
        let sql = format!(
            "SELECT {REPORT} FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL AND base_at >= ?2 AND (base_at, id) < (?3, ?4) AND id <> ?4 AND kind = 'noon' ORDER BY base_at DESC LIMIT 20"
        );
        let near = db::all(c, &sql, (r.ship_id, base - 2 * DAY, base, r.id), Report::read)?;
        // Eastward over the date line one day comes twice.
        if near.iter().any(|o| days(o.base_at, o) == Some(day) && o.offset() - r.offset() < DAY / 2) {
            add(false, "same_day".into(), ("same_day", vec![("date", Say::Day(day))]), "at", json!([day]));
        }
    }
    if let Some((first, n)) = calc::skipped(r, last) {
        let vars = vec![("date", Say::Day(first)), ("n", Say::Text(n.to_string()))];
        add(false, "skipped".into(), (if n == 1 { "skipped" } else { "skipped_n" }, vars), base_key, json!([first, n]));
    }
    let off_passage = last.is_none_or(|l| l.kind == Kind::Arr || l.in_port());
    let dist_shown = r.kind == Kind::Arr || (r.kind == Kind::Noon && !r.in_port());
    // Nothing is missing before the first report of a ship.
    if last.is_some() && ((r.kind == Kind::Arr && a.dep().is_none()) || (r.kind == Kind::Noon && dist_shown && off_passage)) {
        add(false, "no_dep".into(), ("no_dep", vec![]), base_key, json!([a.turn.as_ref().map(|t| t.id)]));
    }
    if r.kind == Kind::Dep && a.dep().is_some() {
        add(false, "two_deps".into(), ("two_deps", vec![]), base_key, json!([a.dep().map(|d| d.id)]));
    }

    // ---------- the run ----------
    let mut suspect = vec![];
    if let (true, Some(l), Some(dist)) = (dist_shown && !off_passage, last, r.num("dist")) {
        let spot = |r: &Report| r.num("lat").zip(r.num("lon"));
        // The position of a departure and of an arrival is the port: the way out and in lies between.
        let went = dist + if l.kind == Kind::Dep { l.num("sb_dist").unwrap_or(0) } else { 0 } + if r.kind == Kind::Arr { r.num("sb_dist").unwrap_or(0) } else { 0 };
        if let Some((from, to)) = spot(l).zip(spot(r)) {
            let line = (calc::miles(from, to) * 10.0).round() as i64;
            if line > went + 30 {
                suspect.push(add(false, "too_short".into(), ("too_short", vec![("want", Say::Num(line, 1)), ("now", Say::Num(went, 1))]), "dist", json!([from, to, went])));
            }
        }
    }
    if let Some(dist) = r.num("dist").filter(|d| dist_shown && *d > 20_000) {
        suspect.push(add(false, "dist".into(), ("dist", vec![("now", Say::Num(dist, 1))]), "dist", json!([dist])));
    }
    let mut run = a.counted();
    if r.yes("manual") {
        run.speed = if r.kind == Kind::Noon { r.num("own_speed").or(run.speed) } else { run.speed };
        run.slip = r.num("own_slip").or(run.slip);
    }
    if let Some(v) = run.speed.filter(|v| *v > 3_000) {
        suspect.push(add(false, "speed".into(), ("speed", vec![("now", Say::Num(v, 2))]), "dist", json!([v])));
    }
    if let Some(v) = run.slip.filter(|v| !(-1_000..=5_000).contains(v)) {
        suspect.push(add(false, "slip".into(), ("slip", vec![("now", Say::Num(v, 2))]), "revs", json!([v])));
    }
    for i in suspect {
        out[i].why = true;
    }
    for (i, more, fixes) in fuel_checks {
        (out[i].why, out[i].more, out[i].fixes) = (true, more, fixes);
    }
    let mut add = |id: &str, says: (&'static str, Vec<(&'static str, Say)>), key: &str, about: Value| {
        out.push(Check { id: id.to_string(), stop: false, says, more: None, key: key.to_string(), about: about.to_string(), accepted: false, fixes: vec![], why: false });
    };
    if let Some((eta, base)) = r.num("eta").zip(r.base_at).filter(|(e, b)| e < b) {
        add("eta_past", ("eta_past", vec![]), "eta", json!([eta, base]));
    }
    let times: Vec<(&str, i64)> = FIELDS.iter().filter(|f| f.group == "times" && f.is_on(r.kind)).filter_map(|f| Some((f.key, time(f.key)?))).collect();
    for (i, (key, t)) in times.iter().enumerate().filter(|(_, (k, _))| matches!(*k, "pilot_on" | "pilot_off" | "tug_on" | "tug_off")) {
        // A long wait lies between one pair of times. A wrong date is far from both.
        let near = [i.checked_sub(1), Some(i + 1)].into_iter().flatten().filter_map(|j| times.get(j)).map(|(_, o)| (o - t).abs()).min();
        if near.is_some_and(|d| d > DAY) {
            add(&format!("far_time:{key}"), ("far_time", vec![("field", field(key))]), key, json!([times]));
        }
    }
    if let Some((f, b)) = r.num("draft_f").zip(r.num("draft_a")).filter(|(f, b)| (f - b).abs() > 500) {
        add("trim", ("trim", vec![("now", Say::Num((f - b).abs(), 2))]), "draft_f", json!([f, b]));
    }
    if let (Kind::Arr, Some(d)) = (r.kind, a.dep())
        && let Some(((code, name), (to_code, to_name))) = r.port("port").zip(d.port("next_port"))
    {
        let same = if code.is_some() && to_code.is_some() { code == to_code } else { name.trim().to_lowercase() == to_name.trim().to_lowercase() };
        if !same {
            add("other_port", ("other_port", vec![("want", Say::Text(format!("{}|{to_name}", to_code.unwrap_or_default())))]), "port", json!([code, name, to_code, to_name]));
        }
    }
    let number = |r: &Report| r.text("voyage_no").trim().to_lowercase();
    if a.turn.as_ref().is_some_and(|t| t.kind == Kind::Arr && t.yes("last_port") && number(t) == number(r)) && !number(r).is_empty() {
        add("voyage_no", ("voyage_no", vec![]), "voyage_no", json!([number(r)]));
    }
    if let Some((bad, min)) = r.num("bad_hours").zip(run.min).filter(|(b, m)| b * 6 > *m) {
        add("bad_hours", ("bad_hours", vec![]), "bad_hours", json!([bad, min]));
    }
    for k in &mut out {
        k.accepted = !k.stop && r.accepted.get(&k.id).and_then(Value::as_str) == Some(&k.about);
    }
    out.sort_by_key(|k| !k.stop);
    Ok(out)
}

/// A number as the person reads it. `value::number_text` is for fields and files.
pub fn shown(lang: &str, v: i64, dec: u32) -> String {
    let text = value::number_text(v, dec);
    let (sign, text) = text.strip_prefix('-').map_or(("", text.as_str()), |t| ("-", t));
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    let (thousand, point) = match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    };
    let mut out = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push_str(thousand);
        }
        out.push(ch);
    }
    if part.is_empty() { format!("{sign}{out}") } else { format!("{sign}{out}{point}{part}") }
}

pub fn day_shown(day: i64) -> String {
    value::day_text(day)[5..].to_string()
}

impl Check {
    pub fn group(&self) -> &'static str {
        if model::fuel_of(&self.key).is_some() { "fuel" } else { FIELDS.iter().find(|f| f.key == self.key).map_or("head", |f| f.group) }
    }

    fn line(&self, env: &Env, kind: Kind, (key, vars): &(&'static str, Vec<(&'static str, Say)>)) -> String {
        let vars: Vec<(&str, String)> = vars
            .iter()
            .map(|(name, v)| {
                let text = match v {
                    Say::Text(t) if self.id == "other_port" => t.split_once('|').map_or(t.clone(), |(code, name)| crate::ports::label(Some(code), name, &env.lang)),
                    Say::Text(t) => t.clone(),
                    Say::Field(k) => label(env, &env.lang, kind, k),
                    Say::Num(v, dec) => shown(&env.lang, *v, *dec),
                    Say::Day(d) => day_shown(*d),
                };
                (*name, text)
            })
            .collect();
        env.texts.t(&env.lang, &format!("check.{key}"), &vars)
    }

    pub fn text(&self, env: &Env, kind: Kind) -> String {
        self.line(env, kind, &self.says)
    }

    pub fn json(&self, env: &Env, kind: Kind) -> Value {
        let fixes: Vec<Value> = self.fixes.iter().map(|(k, v)| json!({ "key": k, "to": value::number_text(*v, 3) })).collect();
        json!({ "id": self.id, "level": if self.stop { "stop" } else { "look" }, "text": self.text(env, kind), "more": self.more.as_ref().map(|m| self.line(env, kind, m)),
            "key": self.key, "group": self.group(), "accepted": self.accepted, "fixes": fixes, "why": self.why })
    }
}

/// How many things keep `r` from being sent, empty needed fields among them.
pub fn stops(c: &Connection, r: &Report) -> Out<usize> {
    stops_of(c, &data::ship(c, r.ship_id)?, r)
}

pub fn stops_of(c: &Connection, ship: &Ship, r: &Report) -> Out<usize> {
    let a = Around::of(c, ship, r)?;
    Ok(a.missing().len() + all(c, &a)?.iter().filter(|k| k.stop).count())
}

/// How many things are worth a look and not yet said to be right.
pub fn looks(c: &Connection, r: &Report) -> Out<usize> {
    let a = Around::of(c, &data::ship(c, r.ship_id)?, r)?;
    Ok(all(c, &a)?.iter().filter(|k| !k.stop && !k.accepted).count())
}
