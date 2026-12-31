//! The statement for the other party. The screen and the file show the same list of texts, lines and pictures.
use crate::calc::{self, Cause, Kind, Row, Settled, Sum};
use crate::clause::{shown_rate, span, term_name, uu_name};
use crate::doc::{Case, list, text, title};
use crate::num::{self, DAY, at_text, clock, commas, day_text, dec_text, money, weekday};
use crate::pdf::{self, HEIGHT, Op, Picture, WIDTH, width, wrap};
use crate::store;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, LANGS, db, unique};
use std::time::Duration;

const MARGIN: f64 = 48.0;
const RIGHT: f64 = WIDTH - MARGIN;
const WIDE: f64 = RIGHT - MARGIN;
const BOTTOM: f64 = HEIGHT - 52.0;
const SIZE: f64 = 8.5;
const LINE: f64 = 11.0;
const INK: &str = "#1b1f24";
const SOFT: &str = "#5c6570";
const RULE: &str = "#9aa3ad";
const HAIR: &str = "#dde1e6";
const HEAD: &str = "#e6eaee";
const BAND: &str = "#f2f5f8";
const RED: &str = "#a8321f";
const MOST_PICTURE: usize = 2 * 1024 * 1024;
const PICTURES: [&str; 2] = ["logo", "sign"];

// ---------- what a person sets, for all statements

pub fn settings(c: &Connection) -> Out<Value> {
    let kept = db::setting(c, "paper")?;
    let first = json!({ "head": ["", "", "", ""], "sign_height": 48, "sign_side": "left", "sign_pages": "last", "mark": "", "lang": "en", "notes": true, "note": true, "agreed": true });
    Ok(crate::view::with(first, kept))
}

pub fn set(c: &Connection, given: &Value) -> Out<()> {
    let mut now = settings(c)?;
    let bad = |what: &str| crate::edit::bad(what.to_string());
    let line = |v: &Value, most: usize| Some(v.as_str().unwrap_or_default().replace(['\n', '\r'], " ").trim().to_string()).filter(|t| t.chars().count() <= most).ok_or_else(|| user("error.too_long"));
    for (key, v) in given.as_object().ok_or_else(|| bad("`set` is an object"))? {
        now[key.as_str()] = match key.as_str() {
            "head" => {
                let lines = v.as_array().filter(|a| a.len() <= 4).ok_or_else(|| bad("`head` is up to four lines"))?;
                (0..4).map(|n| line(lines.get(n).unwrap_or(&Value::Null), 200).map(Value::from)).collect::<Out<Vec<_>>>()?.into()
            }
            "sign_height" => json!(v.as_i64().filter(|n| (10..=200).contains(n)).ok_or_else(|| user("error.number"))?),
            "sign_side" if ["left", "center", "right"].iter().any(|x| v == x) => v.clone(),
            "sign_pages" if ["all", "last"].iter().any(|x| v == x) => v.clone(),
            "mark" => json!(line(v, 40)?),
            "lang" if LANGS.iter().any(|x| v == x) => v.clone(),
            "notes" | "note" | "agreed" if v.is_boolean() => v.clone(),
            _ => return Err(bad(&format!("`{key}` cannot be {v}"))),
        };
    }
    db::put_setting(c, "paper", &now)?;
    Ok(db::bump(c)?)
}

pub fn set_picture(c: &Connection, name: &str, data: &Value) -> Out<()> {
    if !PICTURES.contains(&name) {
        return Err(crate::edit::bad("`name` is logo or sign"));
    }
    if let Some(data) = data.as_str() {
        if data.len() / 4 * 3 > MOST_PICTURE + 3 {
            return Err(user("error.limit_picture"));
        }
        let body = BASE64_STANDARD.decode(data).map_err(|_| user("error.picture_type"))?;
        pdf::picture(&body)?;
        c.execute("INSERT INTO pictures (name, mime, body) VALUES (?1, ?2, ?3) ON CONFLICT DO UPDATE SET mime = excluded.mime, body = excluded.body", params![name, pdf::mime(&body), body])?;
    } else {
        c.execute("DELETE FROM pictures WHERE name = ?1", [name])?;
    }
    Ok(db::bump(c)?)
}

/// Letterhead, signature and watermark. The language and what goes on the statement stay.
pub fn clear(c: &Connection) -> Out<()> {
    c.execute("DELETE FROM pictures", [])?;
    set(c, &json!({ "head": [], "mark": "", "sign_height": 48, "sign_side": "left", "sign_pages": "last" }))
}

pub fn has_any(c: &Connection) -> Out<Vec<String>> {
    Ok(db::all(c, "SELECT name FROM pictures ORDER BY name", [], |r| r.get(0))?)
}

struct Kept {
    name: String,
    mime: String,
    body: Vec<u8>,
}

fn pictures(c: &Connection) -> Out<Vec<Kept>> {
    Ok(db::all(c, "SELECT name, mime, body FROM pictures", [], |r| Ok(Kept { name: r.get(0)?, mime: r.get(1)?, body: r.get(2)? }))?)
}

// ---------- laying out

struct Sheet<'a> {
    env: &'a Env,
    lang: &'a str,
    pages: Vec<Vec<Op>>,
    y: f64,
    bottom: f64,
}

/// A column: its left edge, its width, and whether numbers stand in it.
#[derive(Clone, Copy)]
struct Col {
    x: f64,
    w: f64,
    right: bool,
}

fn cols(of: &[(f64, bool)]) -> Vec<Col> {
    let rest = WIDE - of.iter().map(|c| c.0).sum::<f64>();
    let mut x = MARGIN;
    of.iter()
        .map(|&(w, right)| {
            let w = if w == 0.0 { rest } else { w };
            let c = Col { x, w, right };
            x += w;
            c
        })
        .collect()
}

const PAD: f64 = 4.0;

struct Look {
    bold: bool,
    fill: Option<&'static str>,
    color: &'static str,
}

const PLAIN: Look = Look { bold: false, fill: None, color: INK };
const TITLES: Look = Look { bold: true, fill: Some(HEAD), color: INK };

impl Sheet<'_> {
    fn t(&self, key: &str) -> String {
        self.with(key, &[])
    }

    fn with(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(self.lang, key, vars)
    }

    fn put(&mut self, op: Op) {
        if let Some(p) = self.pages.last_mut() {
            p.push(op);
        }
    }

    fn text(&mut self, x: f64, y: f64, size: f64, bold: bool, side: char, text: &str) {
        self.ink(x, y, size, bold, side, text, INK);
    }

    #[allow(clippy::too_many_arguments)]
    fn ink(&mut self, x: f64, y: f64, size: f64, bold: bool, side: char, text: &str, color: &'static str) {
        if !text.is_empty() {
            self.put(Op::Text { x, y, size, bold, side, text: text.into(), color });
        }
    }

    fn line(&mut self, x: f64, x2: f64, y: f64, width: f64, color: &'static str) {
        self.put(Op::Line { x, y, x2, y2: y, width, color });
    }

    fn turn(&mut self) {
        self.pages.push(vec![]);
        self.y = MARGIN;
    }

    /// Goes to a new page when `tall` does not fit any more.
    fn room(&mut self, tall: f64) -> bool {
        let over = self.y + tall > self.bottom;
        if over {
            self.turn();
        }
        over
    }

    fn heading(&mut self, text: &str, with: f64) {
        self.room(26.0 + with);
        self.y += 20.0;
        self.text(MARGIN, self.y, 10.0, true, 'l', text);
        self.y += 5.0;
    }

    fn cells(cols: &[Col], cells: &[String], bold: bool) -> (Vec<Vec<String>>, f64) {
        let lines: Vec<Vec<String>> = cells.iter().zip(cols).map(|(v, c)| wrap(v, SIZE, bold, c.w - PAD * 2.0)).collect();
        let most = lines.iter().map(Vec::len).max().unwrap_or(1).max(1);
        (lines, most as f64 * LINE + 3.5)
    }

    fn row(&mut self, cols: &[Col], cells: &[String], look: &Look) {
        let (lines, tall) = Self::cells(cols, cells, look.bold);
        if let Some(color) = look.fill {
            self.put(Op::Rect { x: MARGIN, y: self.y, w: WIDE, h: tall, color });
        }
        for (lines, c) in lines.iter().zip(cols) {
            for (n, l) in lines.iter().enumerate() {
                let (x, side) = if c.right { (c.x + c.w - PAD, 'r') } else { (c.x + PAD, 'l') };
                self.ink(x, self.y + LINE - 1.5 + n as f64 * LINE, SIZE, look.bold, side, l, look.color);
            }
        }
        self.y += tall;
    }

    /// A small table, whose head stands again on the next page.
    fn table(&mut self, cols: &[Col], head: &[String], rows: &[Vec<String>]) {
        self.row(cols, head, &TITLES);
        self.line(MARGIN, RIGHT, self.y, 0.7, RULE);
        for r in rows {
            if self.room(Self::cells(cols, r, false).1) {
                self.row(cols, head, &TITLES);
                self.line(MARGIN, RIGHT, self.y, 0.7, RULE);
            }
            self.row(cols, r, &PLAIN);
            self.line(MARGIN, RIGHT, self.y, 0.4, HAIR);
        }
    }

    fn paragraph(&mut self, text: &str) {
        for l in wrap(text, SIZE, false, WIDE) {
            self.room(LINE);
            self.y += LINE;
            self.text(MARGIN, self.y, SIZE, false, 'l', &l);
        }
        self.y += 3.0;
    }

    fn span(&self, cm: i64) -> String {
        span(self.env, self.lang, cm)
    }

    /// 7 days 19:12, and the same in days.
    fn long(&self, cm: i64) -> String {
        format!("{} = {}", self.span(cm), self.with("paper.days", &[("n", calc::days(cm.abs()).text())]))
    }
}

fn hours(cm: i64) -> String {
    let m = (cm + 50) / 100;
    format!("{}:{:02}", m / 60, m % 60)
}

fn letterhead(s: &mut Sheet, set: &Value, logo: Option<&Picture>) {
    let lines: Vec<&str> = list(set, "head").iter().filter_map(Value::as_str).collect();
    if lines.iter().all(|l| l.is_empty()) && logo.is_none() {
        return;
    }
    let top = s.y;
    let mut from = MARGIN;
    let mut low = top;
    if let Some(p) = logo {
        let by = (46.0 / p.h as f64).min(170.0 / p.w as f64);
        let (w, h) = (p.w as f64 * by, p.h as f64 * by);
        s.put(Op::Pic { x: MARGIN, y: top, w, h, name: "logo" });
        (from, low) = (MARGIN + w + 14.0, top + h);
    }
    let side = if logo.is_some() { (RIGHT, 'r') } else { (WIDTH / 2.0, 'c') };
    for (n, l) in lines.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
        let (size, step) = if n == 0 { (15.0, 17.0) } else { (8.0, 10.5) };
        for l in wrap(l, size, n == 0, RIGHT - from) {
            s.y += step;
            s.ink(side.0, s.y - 2.0, size, n == 0, side.1, &l, if n == 0 { INK } else { SOFT });
        }
    }
    s.y = s.y.max(low) + 8.0;
    s.line(MARGIN, RIGHT, s.y, 1.0, RULE);
    s.y += 6.0;
}

fn port_name(s: &Sheet, p: &Value) -> String {
    let name = text(p, "name");
    if name.is_empty() { s.t(if p["kind"] == "load" { "calc.load_port" } else { "calc.dis_port" }) } else { name.into() }
}

/// The rates of everything that is settled by itself: once when they are the same.
fn rates(doc: &Value, case: &Case, s: &Sheet) -> Vec<(String, String, String)> {
    if !case.tiers.is_empty() {
        let step = |key: &str| {
            let one = |t: &Value| format!("{}: {}", t["days"].as_str().map_or_else(|| s.t("sum.tier_rest"), |d| s.with("paper.days", &[("n", d.into())])), Some(shown_rate(&t[key])).filter(|r| !r.is_empty()).unwrap_or("-".into()));
            list(doc, "tiers").iter().map(one).collect::<Vec<_>>().join(" / ")
        };
        return vec![(String::new(), step("dem"), step("des"))];
    }
    let alone = list(doc, "ports").iter().filter(|p| p["pool"].is_null()).map(|p| (port_name(s, p), p));
    let shown = |v: Option<i128>| v.map_or("-".into(), |n| format!("{} {}", text(doc, "currency"), commas(&dec_text(n))));
    let port = |id: &str| case.ports.iter().find(|p| p.id == id).map(|p| (p.dem, p.des));
    let pool = |id: &str| case.pools.iter().find(|p| p.id == id).map(|p| (p.dem, p.des));
    let mut all: Vec<(String, String, String)> = alone.filter_map(|(name, p)| port(text(p, "id")).map(|r| (name, shown(r.0), shown(r.1)))).collect();
    all.extend(list(doc, "pools").iter().filter_map(|p| pool(text(p, "id")).map(|r| (text(p, "name").to_string(), shown(r.0), shown(r.1)))));
    if all.iter().all(|r| (&r.1, &r.2) == (&all[0].1, &all[0].2)) {
        all.truncate(1);
        all.iter_mut().for_each(|r| r.0.clear());
    }
    all
}

fn facts(s: &mut Sheet, doc: &Value, case: &Case) {
    let names: Vec<String> = list(doc, "ports").iter().map(|p| port_name(s, p)).collect();
    let mut pairs = vec![
        ("paper.vessel", text(doc, "vessel").to_string()),
        ("paper.voyage", text(doc, "voyage").to_string()),
        ("paper.party", text(doc, "party").to_string()),
        ("paper.cp_date", text(doc, "cp_date").to_string()),
    ];
    let rates = rates(doc, case, s);
    let same = rates.len() == 1;
    if same && case.tiers.is_empty() {
        pairs.extend([("paper.dem_rate", rates[0].1.clone()), ("paper.des_rate", rates[0].2.clone())]);
    }
    let half = WIDE / 2.0;
    let label_w = pairs.iter().map(|p| width(&s.t(p.0), SIZE, true)).fold(60.0, f64::max).min(165.0) + 10.0;
    for two in pairs.chunks(2) {
        let lines: Vec<Vec<String>> = two.iter().map(|p| wrap(if p.1.is_empty() { "-" } else { &p.1 }, SIZE, false, half - label_w - 8.0)).collect();
        for (n, (key, _)) in two.iter().enumerate() {
            let x = MARGIN + n as f64 * half;
            let label = s.t(key);
            s.text(x, s.y + LINE, SIZE, true, 'l', &label);
            for (i, l) in lines[n].iter().enumerate() {
                s.text(x + label_w, s.y + LINE + i as f64 * LINE, SIZE, false, 'l', l);
            }
        }
        s.y += lines.iter().map(Vec::len).max().unwrap_or(1) as f64 * LINE + 3.5;
    }
    let mut whole = vec![("paper.port", names.join(", "))];
    if !case.tiers.is_empty() {
        whole.extend([("paper.dem_rate", rates[0].1.clone()), ("paper.des_rate", rates[0].2.clone())]);
    }
    for (key, v) in whole {
        let label = s.t(key);
        s.text(MARGIN, s.y + LINE, SIZE, true, 'l', &label);
        for l in wrap(&v, SIZE, false, WIDE - label_w) {
            s.y += LINE;
            s.text(MARGIN + label_w, s.y, SIZE, false, 'l', &l);
        }
        s.y += 3.5;
    }
    if !same {
        s.y += 6.0;
        let head = ["paper.port", "paper.dem_rate", "paper.des_rate"].map(|k| s.t(k));
        s.table(&cols(&[(0.0, false), (130.0, true), (130.0, true)]), &head, &rates.into_iter().map(|r| vec![r.0, r.1, r.2]).collect::<Vec<_>>());
    }
}

fn conditions(s: &mut Sheet, doc: &Value, settled: &Settled) {
    let title = s.t("calc.terms");
    s.heading(&title, 40.0);
    let head = ["kind.title", "paper.port", "paper.cargo", "paper.qty", "paper.rate", "paper.term", "paper.allowed"].map(|k| s.t(k));
    let rows: Vec<Vec<String>> = list(doc, "ports")
        .iter()
        .zip(&settled.ports)
        .map(|(p, o)| {
            let qty = shown_rate(&p["qty"]);
            let term = [Some(term_name(s.env, s.lang, &p["term"])), uu_name(s.env, s.lang, p)].into_iter().flatten().collect::<Vec<_>>().join(", ");
            vec![
                s.t(&format!("calc.{}", text(p, "kind"))),
                port_name(s, p),
                text(p, "cargo").into(),
                if qty.is_empty() { "-".into() } else { format!("{qty} {}", text(p, "unit")) },
                Some(shown_rate(&p["rate"])).filter(|r| !r.is_empty()).unwrap_or("-".into()),
                term,
                o.sum.allowed.map_or("-".into(), |a| s.span(a)),
            ]
        })
        .collect();
    s.table(&cols(&[(58.0, false), (76.0, false), (62.0, false), (68.0, true), (62.0, true), (0.0, false), (72.0, true)]), &head, &rows);
    if let Some(a) = settled.total.sum.allowed {
        s.room(20.0);
        s.y += 15.0;
        let line = format!("{}  {}", s.t("paper.allowed"), s.long(a));
        s.text(RIGHT - PAD, s.y, SIZE + 0.5, true, 'r', &line);
    }
}

fn times(s: &mut Sheet, doc: &Value, settled: &Settled) {
    s.y += 14.0;
    s.room(44.0);
    let head = ["paper.port", "paper.arrived", "paper.nor", "paper.nor_ok", "paper.start", "paper.end"].map(|k| s.t(k));
    let rows: Vec<Vec<String>> = list(doc, "ports")
        .iter()
        .zip(&settled.ports)
        .map(|(p, o)| {
            let at = |key: &str| p[key].as_str().unwrap_or("-").to_string();
            vec![port_name(s, p), at("arrived"), at("nor"), at("nor_ok"), o.sum.start.map_or("-".into(), at_text), at("end")]
        })
        .collect();
    let w = 84.0;
    s.table(&cols(&[(0.0, false), (w, false), (w, false), (w, false), (w, false), (w, false)]), &head, &rows);
}

/// One laytime: the ports whose time adds up.
fn timetable(s: &mut Sheet, doc: &Value, settled: &Settled, ports: &[usize], joined: bool) {
    let c = cols(&[(58.0, false), (30.0, false), (38.0, false), (38.0, false), (36.0, true), (0.0, false), (54.0, true), (78.0, true)]);
    let head = ["paper.date", "paper.day", "paper.from", "paper.to", "paper.pct", "paper.why", "paper.used", "paper.sum"].map(|k| s.t(k));
    let top = |s: &mut Sheet| {
        s.row(&c, &head, &TITLES);
        s.line(MARGIN, RIGHT, s.y, 0.7, RULE);
    };
    let week: Vec<String> = s.t("paper.week").split('|').map(String::from).collect();
    top(s);
    let there: Vec<usize> = ports.iter().copied().filter(|i| settled.ports[*i].sum.start.is_some()).collect();
    let mut sum = 0;
    for (n, &i) in there.iter().enumerate() {
        let (p, o) = (&list(doc, "ports")[i], &settled.ports[i]);
        let mut day = None;
        let mark = |s: &mut Sheet, key: &str, at: i64, day: &mut Option<i64>| {
            if s.room(18.0) {
                top(s);
                *day = None;
            }
            let on = at.div_euclid(DAY);
            let said = format!("{} · {}", s.t(key), port_name(s, p));
            let date = if *day == Some(on) { [String::new(), String::new()] } else { [day_text(on), week.get(weekday(on) as usize).cloned().unwrap_or_default()] };
            *day = Some(on);
            // The words may be longer than their column, and what stands to the right is empty.
            let y = s.y;
            s.row(&c[..5], &[date[0].clone(), date[1].clone(), clock(at), String::new(), String::new()], &Look { bold: true, fill: Some(BAND), color: INK });
            s.text(c[5].x + PAD, y + LINE - 1.5, SIZE, true, 'l', &said);
            s.line(MARGIN, RIGHT, s.y, 0.4, HAIR);
        };
        if let Some(at) = o.sum.start {
            mark(s, if joined && n > 0 { "time.again" } else { "time.start" }, at, &mut day);
        }
        for r in &o.rows {
            sum += r.used;
            let said = why(s, r);
            let begins = r.begins.map(|t| s.with("time.begins", &[("at", at_text(t))]));
            let on = r.from.div_euclid(DAY);
            let mut cells = vec![String::new(), String::new(), clock(r.from), until(r.to), format!("{}%", r.pct), said, hours(r.used), s.span(sum)];
            let tall = Sheet::cells(&c, &cells, false).1 + if begins.is_some() { LINE } else { 0.0 };
            if s.room(tall) {
                top(s);
                day = None;
            }
            if day != Some(on) {
                (cells[0], cells[1]) = (day_text(on), week.get(weekday(on) as usize).cloned().unwrap_or_default());
            }
            day = Some(on);
            if let Some(begins) = begins {
                s.line(MARGIN, RIGHT, s.y, 1.4, RED);
                s.ink(c[5].x + PAD, s.y + LINE, SIZE, true, 'l', &begins, RED);
                s.y += LINE;
            }
            s.row(&c, &cells, &Look { color: if r.late { RED } else if r.pct == 0 { SOFT } else { INK }, ..PLAIN });
            s.line(MARGIN, RIGHT, s.y, 0.4, HAIR);
        }
        if let Some(at) = o.end {
            mark(s, if joined && n + 1 < there.len() { "time.stop" } else { "time.end" }, at, &mut day);
        }
    }
}

/// The end of a day is 24:00 of that day.
fn until(t: i64) -> String {
    if t.rem_euclid(DAY) == 0 { "24:00".into() } else { clock(t) }
}

fn why(s: &Sheet, r: &Row) -> String {
    let by_term = r.cause.map(|c| match c {
        Cause::Term => s.t("cause.term"),
        Cause::Holiday => s.with("cause.holiday", &[("name", r.holiday.clone())]).trim().to_string(),
        Cause::Worked => s.t("cause.worked"),
    });
    let over = r.over.then(|| s.t("time.over"));
    [Some(r.why.clone()).filter(|w| !w.is_empty()), by_term, over].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn result(s: &mut Sheet, doc: &Value, case: &Case, settled: &Settled, set: &Value) {
    let currency = text(doc, "currency");
    let cash = |n: i64| format!("{currency} {}", money(n, case.digits));
    let said = |k: Option<Kind>| match k {
        Some(Kind::Demurrage) => "paper.dem",
        Some(Kind::Despatch) => "paper.des",
        _ => "paper.even",
    };
    let units: Vec<(String, &Sum)> = {
        let alone = |i: usize| !settled.pools.iter().any(|p| p.ports.contains(&i));
        let ports = list(doc, "ports").iter().zip(&settled.ports).enumerate().filter(|(i, _)| alone(*i)).map(|(_, (p, o))| (port_name(s, p), &o.sum));
        let pools = settled.pools.iter().map(|p| {
            let names: Vec<String> = p.ports.iter().map(|i| port_name(s, &list(doc, "ports")[*i])).collect();
            (names.join(" + "), &p.sum)
        });
        ports.chain(pools).collect()
    };
    s.y += 12.0;
    if units.len() > 1 {
        s.room(20.0 + units.len() as f64 * 15.0);
        let mut head = ["paper.port", "paper.allowed", "paper.used", "paper.gap"].map(|k| s.t(k)).to_vec();
        head.resize(6, String::new());
        let rows: Vec<Vec<String>> = units
            .iter()
            .map(|(name, u)| {
                let left = u.left.map_or("-".into(), |l| format!("{}{}", if l > 0 { "-" } else { "+" }, s.span(l)));
                vec![name.clone(), u.allowed.map_or("-".into(), |a| s.span(a)), u.used.map_or("-".into(), |a| s.span(a)), left, u.kind.map_or("-".into(), |k| s.t(said(Some(k)))), u.amount.map_or("-".into(), cash)]
            })
            .collect();
        s.table(&cols(&[(0.0, false), (78.0, true), (78.0, true), (82.0, true), (64.0, true), (96.0, true)]), &head, &rows);
        s.y += 6.0;
    }
    let t = &settled.total;
    let one = if units.len() == 1 { Some(units[0].1) } else { None };
    let mut lines: Vec<(String, String, bool)> = vec![];
    if let Some(u) = one {
        lines.extend(u.allowed.map(|a| (s.t("paper.allowed"), s.long(a), false)));
        lines.extend(u.used.map(|a| (s.t("paper.used"), s.long(a), false)));
        if let Some(l) = u.left.filter(|l| *l != 0 && u.problem != Some("running")) {
            lines.push((s.t(if l < 0 { "paper.over" } else { "paper.saved" }), s.long(l), false));
        }
    }
    if let Some(at) = t.sum.dem_at.filter(|_| one.is_some()) {
        lines.push((String::new(), s.with("time.begins", &[("at", at_text(at))]), false));
    }
    if let (Some(amount), Some(kind)) = (t.sum.amount, t.sum.kind) {
        let how = one.and_then(|u| u.left.filter(|l| *l != 0)).map(|l| {
            let days = calc::days(l.abs()).text();
            match t.sum.rate {
                Some(r) => s.with("sum.days", &[("days", days), ("rate", commas(&dec_text(r)))]),
                None => s.with("sum.tiers", &[("days", days)]),
            }
        });
        lines.extend(how.filter(|_| amount > 0).map(|h| (String::new(), h, false)));
        lines.extend(t.uncapped.map(|n| (String::new(), s.with("sum.capped", &[("amount", cash(n))]), false)));
        lines.push(match kind {
            Kind::Even => (s.t("paper.even"), cash(0), true),
            k => (s.t(said(Some(k))), cash(amount), true),
        });
        if let Some(a) = t.agreed.filter(|_| set["agreed"] == true) {
            let side = if a == 0 { String::new() } else { format!(" ({})", s.t(if a > 0 { "paper.dem" } else { "paper.des" })) };
            lines.push((format!("{}{side}", s.t("paper.agreed")), cash(a.abs()), false));
            lines.extend(t.gap.map(|g| (s.t("paper.gap"), format!("{currency} {}{}", if g < 0 { "-" } else if g > 0 { "+" } else { "" }, money(g.abs(), case.digits)), false)));
        }
    } else if let Some(p) = t.sum.problem {
        if let Some(u) = one.filter(|u| u.running) {
            lines.extend(u.upto.map(|at| (String::new(), s.with("sum.upto", &[("at", at_text(at))]), false)));
            lines.extend(u.forecast.map(|at| (s.t("sum.forecast"), at_text(at), false)));
        }
        lines.push((String::new(), s.t(&format!("problem.{p}")), false));
    }
    s.room(lines.len() as f64 * 14.0 + 12.0);
    s.line(MARGIN, RIGHT, s.y, 1.0, RULE);
    s.y += 4.0;
    for (label, v, last) in lines {
        let size = if last { 12.0 } else { SIZE + 0.5 };
        let tall = if last { 21.0 } else { 13.0 };
        let color = if last && t.sum.kind == Some(Kind::Demurrage) { RED } else { INK };
        s.room(tall);
        let y = s.y + if last { 15.0 } else { 10.0 };
        s.ink(RIGHT - PAD - 190.0, y, size, last, 'r', &label, color);
        s.ink(RIGHT - PAD, y, size, last, 'r', &v, color);
        s.y += tall;
    }
}

fn notes(s: &mut Sheet, doc: &Value, set: &Value) {
    let mut all = vec![];
    if set["note"] == true && doc["note_on"] == true {
        all.push(text(doc, "note").to_string());
    }
    if set["notes"] == true {
        all.extend(list(doc, "ports").iter().filter(|p| p["note_on"] == true && !text(p, "note").trim().is_empty()).map(|p| format!("{}: {}", port_name(s, p), text(p, "note"))));
    }
    all.retain(|n| !n.trim().is_empty());
    if !all.is_empty() {
        let title = s.t("paper.notes");
        s.heading(&title, LINE * 2.0);
        all.iter().for_each(|n| s.paragraph(n));
    }
}

fn sign_at(set: &Value, w: f64) -> f64 {
    match text(set, "sign_side") {
        "center" => (WIDTH - w) / 2.0,
        "right" => RIGHT - w,
        _ => MARGIN,
    }
}

/// All pages of the statement of a calculation.
fn pages(env: &Env, doc: &Value, set: &Value, logo: Option<&Picture>, sign: Option<&Picture>, today: i64) -> Vec<Vec<Op>> {
    let case = Case::of(doc);
    let settled = calc::run(&case);
    let every = set["sign_pages"] == "all";
    let signed = sign.map(|p| {
        let h = set["sign_height"].as_f64().unwrap_or(48.0);
        let by = (h / p.h as f64).min(WIDE / p.w as f64);
        (p.w as f64 * by, p.h as f64 * by)
    });
    let kept = signed.filter(|_| every).map_or(0.0, |(_, h)| h + 10.0);
    let mut s = Sheet { env, lang: text(set, "lang"), pages: vec![vec![]], y: MARGIN, bottom: BOTTOM - kept };
    letterhead(&mut s, set, logo);
    let mut name = s.t("paper.title");
    if settled.total.sum.running {
        name = format!("{name} ({})", s.t("paper.interim"));
    }
    s.y += 24.0;
    let half = width(&name, 16.0, true) / 2.0;
    s.text(WIDTH / 2.0, s.y, 16.0, true, 'c', &name);
    s.line(WIDTH / 2.0 - half, WIDTH / 2.0 + half, s.y + 4.0, 1.0, INK);
    s.y += 20.0;
    let date = format!("{}  {}", s.t("paper.date"), day_text(today));
    s.text(RIGHT, s.y, SIZE, false, 'r', &date);
    s.y += 6.0;
    facts(&mut s, doc, &case);
    conditions(&mut s, doc, &settled);
    times(&mut s, doc, &settled);
    let mut parts: Vec<(Vec<usize>, bool)> = settled.pools.iter().filter(|p| p.reversible).map(|p| (p.ports.clone(), true)).collect();
    parts.extend((0..settled.ports.len()).filter(|i| !settled.pools.iter().any(|p| p.reversible && p.ports.contains(i))).map(|i| (vec![i], false)));
    parts.sort();
    for (ports, joined) in parts.iter().filter(|(ports, _)| ports.iter().any(|i| settled.ports[*i].sum.start.is_some())) {
        let names: Vec<String> = ports.iter().map(|i| port_name(&s, &list(doc, "ports")[*i])).collect();
        let title = if parts.len() > 1 { format!("{} · {}", s.t("time.view"), names.join(" + ")) } else { s.t("time.view") };
        s.heading(&title, 50.0);
        timetable(&mut s, doc, &settled, ports, *joined);
    }
    result(&mut s, doc, &case, &settled, set);
    notes(&mut s, doc, set);
    if !every || signed.is_none() {
        let (w, h) = signed.unwrap_or((170.0, 34.0));
        s.room(h + 26.0);
        s.y += 18.0;
        let x = sign_at(set, w);
        if signed.is_some() {
            s.put(Op::Pic { x, y: s.y, w, h, name: "sign" });
        } else {
            let label = s.t("paper.sign");
            s.line(x, x + w, s.y + h, 0.7, INK);
            s.ink(x, s.y + h + 10.0, SIZE, false, 'l', &label, SOFT);
        }
    }
    let all = s.pages.len();
    let mark = text(set, "mark");
    let mut out = std::mem::take(&mut s.pages);
    for (n, p) in out.iter_mut().enumerate() {
        if !mark.is_empty() {
            p.insert(0, Op::Mark(mark.into()));
        }
        if let Some((w, h)) = signed.filter(|_| every) {
            p.push(Op::Pic { x: sign_at(set, w), y: BOTTOM - h, w, h, name: "sign" });
        }
        let text = s.with("paper.page", &[("n", (n + 1).to_string()), ("all", all.to_string())]);
        p.push(Op::Text { x: WIDTH / 2.0, y: HEIGHT - 30.0, size: 8.0, bold: false, side: 'c', text, color: SOFT });
    }
    out
}

struct Made {
    set: Value,
    kept: Vec<Kept>,
    read: Vec<(&'static str, Picture)>,
    pages: Vec<Vec<Op>>,
    name: String,
}

/// `laytime-<vessel>-<voyage>.pdf` without what a file name cannot hold.
fn file_name(doc: &Value) -> String {
    let clean = |t: &str| t.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { ' ' } else { c }).collect::<String>().split_whitespace().map(|w| w.trim_matches('.')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-").chars().take(60).collect::<String>();
    let mut parts = vec!["laytime".to_string()];
    let named = [clean(text(doc, "vessel")), clean(text(doc, "voyage"))];
    parts.extend(named.into_iter().filter(|p| !p.is_empty()));
    if parts.len() == 1 {
        parts.extend(Some(clean(&title(doc))).filter(|t| !t.is_empty()));
    }
    parts.join("-") + ".pdf"
}

fn make(c: &Connection, env: &Env, id: i64) -> Out<Made> {
    let doc = store::load(c, id)?.doc;
    let (set, kept) = (settings(c)?, pictures(c)?);
    let read: Vec<(&'static str, Picture)> = PICTURES.iter().filter_map(|n| Some((*n, pdf::picture(&kept.iter().find(|k| k.name == **n)?.body).ok()?))).collect();
    let of = |name: &str| read.iter().find(|p| p.0 == name).map(|p| &p.1);
    let pages = pages(env, &doc, &set, of("logo"), of("sign"), num::today());
    Ok(Made { set, name: file_name(&doc), pages, read, kept })
}

pub fn shown(c: &Connection, env: &Env, id: i64) -> Rpc {
    let m = make(c, env, id)?;
    let url = |name: &str| m.kept.iter().find(|k| k.name == name).map(|k| format!("data:{};base64,{}", k.mime, BASE64_STANDARD.encode(&k.body)));
    let pages: Vec<Vec<Value>> = m.pages.iter().map(|p| p.iter().map(Op::json).collect()).collect();
    Ok(json!({ "set": m.set, "logo": url("logo"), "sign": url("sign"), "name": m.name, "size": [WIDTH, HEIGHT], "pages": pages }))
}

/// Writes the file into the data folder and gives its path in there. Files of the days before go.
pub fn save(c: &Connection, env: &Env, id: i64) -> Rpc {
    let m = make(c, env, id)?;
    let pictures: Vec<(&str, &Picture)> = m.read.iter().map(|(n, p)| (*n, p)).collect();
    let body = pdf::file(&m.pages, &pictures, m.name.trim_end_matches(".pdf"), text(&m.set, "lang"));
    let folder = env.data.join("paper");
    let old = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t > Duration::from_secs(86_400));
    for e in std::fs::read_dir(&folder).into_iter().flatten().flatten().filter(old) {
        let _ = std::fs::remove_dir_all(e.path());
    }
    // A folder of its own, so that the file can have its plain name.
    let own = unique();
    let write = || {
        std::fs::create_dir_all(folder.join(&own))?;
        std::fs::write(folder.join(&own).join(&m.name), &body)
    };
    write().map_err(|e: std::io::Error| {
        eprintln!("statement: {e}");
        user("error.storage")
    })?;
    Ok(json!({ "file": format!("paper/{own}/{}", m.name), "name": m.name, "pages": m.pages.len() }))
}
