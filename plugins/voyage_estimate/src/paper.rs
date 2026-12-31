//! The estimate and the voyage report as a document: what is in it, and its drawing on A4. The screen shows the drawing, `pdf.rs` and
//! `sheet.rs` make the files from the same content.
use crate::pdf::{hangul, picture_size, render, width};
use crate::sheet;
use crate::words::num;
use chrono::{DateTime, Local, NaiveDateTime};
use chrono_tz::Tz;
use plugin_kit::App;
use plugin_kit::rpc::{Rpc, user};
use plugin_kit::serde_json::{Value, json};
use std::time::{Duration, SystemTime};

const A4: (f64, f64) = (595.0, 842.0);
const MARGIN: f64 = 40.0;
const GAP: f64 = 14.0;
const PAD: f64 = 4.0;
const LEAD: f64 = 1.3;
const INK: &str = "#1b2a38";
const SOFT: &str = "#5b6b7a";
const RULE: &str = "#cfd8e0";
const TINT: &str = "#eef3f8";
const MAIN: &str = "#1f5f99";
const BAD: &str = "#b3372b";
const GOOD: &str = "#1f7a4d";
const PAPERS_KEPT: Duration = Duration::from_secs(24 * 60 * 60);

// ---------- the content

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    None,
    Text(String),
    /// The value, its decimals, whether it is approximate, and whether it is good or bad news.
    Num(f64, usize, bool, Option<bool>),
    /// Already in the time of its port.
    Time(NaiveDateTime, bool),
}

#[derive(Default)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub total: bool,
    pub under: bool,
}

pub struct Table {
    pub title: String,
    /// The head of each column and whether it holds numbers.
    pub cols: Vec<(String, bool)>,
    pub rows: Vec<Row>,
}

pub struct Bar {
    pub name: String,
    pub sea: f64,
    pub port: f64,
    pub profit: f64,
}

pub enum Block {
    Table(Table),
    Side(Vec<Table>),
    Band(Vec<(String, Cell)>),
    Words(String, String),
    Bars(Vec<Bar>),
}

pub struct Doc {
    pub title: String,
    pub name: String,
    pub date: String,
    pub currency: String,
    pub sample: bool,
    pub blocks: Vec<Block>,
}

struct Maker<'a> {
    t: &'a dyn Fn(&str) -> String,
    digits: usize,
    guess: bool,
    note: Option<bool>,
    reason: bool,
}

fn text(v: &Value) -> Cell {
    v.as_str().filter(|s| !s.trim().is_empty()).map_or(Cell::None, |s| Cell::Text(s.trim().into()))
}

fn number(v: &Value, d: usize) -> Cell {
    v.as_f64().map_or(Cell::None, |x| Cell::Num(x, d, false, None))
}

/// As many decimals as the number has, at most three.
fn short(v: &Value) -> Cell {
    v.as_f64().map_or(Cell::None, |x| Cell::Num(x, (0..3).find(|d| { let m = 10f64.powi(*d as i32); ((x * m).round() - x * m).abs() < 1e-6 }).unwrap_or(3), false, None))
}

fn time(ms: &Value, tz: &Value) -> Cell {
    let Some(at) = ms.as_i64().and_then(DateTime::from_timestamp_millis) else { return Cell::None };
    let zone = tz.as_str().and_then(|z| z.parse::<Tz>().ok());
    Cell::Time(at.with_timezone(&zone.unwrap_or(Tz::UTC)).naive_local(), zone.is_none())
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

impl Maker<'_> {
    fn money(&self, v: &Value) -> Cell {
        number(v, self.digits)
    }

    fn sum(&self, key: &str, x: f64) -> Row {
        Row { cells: vec![Cell::Text((self.t)(key)), Cell::Num(x, self.digits, false, None)], ..Row::default() }
    }

    /// Lines of a name and an amount. Lines of zero are left out, but not the total.
    fn sums(&self, title: &str, lines: &[(&str, f64)], total: (&str, f64)) -> Table {
        let mut rows: Vec<Row> = lines.iter().filter(|l| l.1.abs() > 1e-9).map(|l| self.sum(l.0, l.1)).collect();
        rows.push(Row { total: true, ..self.sum(total.0, total.1) });
        Table { title: (self.t)(title), cols: vec![(String::new(), false), (String::new(), true)], rows }
    }

    /// A table without the columns that would be empty all the way down.
    fn table(&self, title: &str, cols: &[(&str, bool)], rows: Vec<Row>) -> Table {
        let used: Vec<bool> = (0..cols.len()).map(|i| rows.iter().any(|r| r.cells[i] != Cell::None)).collect();
        let keep = |cells: Vec<Cell>| cells.into_iter().zip(&used).filter(|(_, u)| **u).map(|(c, _)| c).collect();
        Table {
            title: (self.t)(title),
            cols: cols.iter().zip(&used).filter(|(_, u)| **u).map(|((key, right), _)| (if key.is_empty() { String::new() } else { (self.t)(key) }, *right)).collect(),
            rows: rows.into_iter().map(|r| Row { cells: keep(r.cells), ..r }).collect(),
        }
    }

    fn vessel(&self, body: &Value) -> Block {
        let v = &body["vessel"];
        let set = list(&v["sets"]).find(|s| s["id"] == body["set"]).unwrap_or(&v["sets"][0]);
        let built = v["built"].as_f64().map_or(Cell::None, |y| Cell::Text(format!("{y:.0}")));
        let cells = vec![text(&v["name"]), text(&v["type"]), built, short(&v["dwt"]), short(&v["draft"]), short(&v["gt"]), short(&set["ballast"]), short(&set["laden"])];
        let cols = [
            ("paper.doc.vessel_name", false), ("field.type", false), ("field.built", true), ("field.dwt", true), ("field.draft", true), ("field.gt", true), ("paper.doc.ballast", true), ("paper.doc.laden", true),
        ];
        Block::Table(self.table("paper.doc.vessel", &cols, vec![Row { cells, ..Row::default() }]))
    }

    fn cargo(&self, body: &Value, calc: &Value) -> Block {
        let row = |c: &Value| {
            let k = &calc["cargo"][c["id"].as_str().unwrap_or_default()];
            let pct = |key: &str| if c[key].as_f64().is_some_and(|x| x != 0.0) { short(&c[key]) } else { Cell::None };
            let unit = c["unit"].as_str().unwrap_or("MT");
            let qty = short(&c["qty"]);
            let unit = if qty == Cell::None { Cell::None } else { Cell::Text(unit.into()) };
            let cells = vec![
                text(&c["account"]), text(&c["name"]), qty, unit, text(&c["load"]), text(&c["discharge"]), text(&c["terms_text"]), number(&k["rate"], self.digits.max(2)),
                pct("address"), pct("broker"), pct("tax"), self.money(&k["freight"]),
            ];
            Row { cells, ..Row::default() }
        };
        let cols = [
            ("field.account", false), ("field.cargo", false), ("field.qty", true), ("field.unit", false), ("field.load", false), ("field.discharge", false), ("field.terms", false), ("field.rate", true),
            ("paper.doc.address", true), ("paper.doc.broker", true), ("paper.doc.tax", true), ("pnl.freight", true),
        ];
        Block::Table(self.table("paper.doc.cargo", &cols, list(&body["cargo"]).map(row).collect()))
    }

    fn route(&self, body: &Value, calc: &Value) -> Block {
        let row = |l: &Value| {
            let k = &calc["legs"][l["id"].as_str().unwrap_or_default()];
            let first = l["type"] == "start";
            let some = |v: &Value, cell: Cell| if first || v.as_f64().unwrap_or(0.0) == 0.0 { Cell::None } else { cell };
            let miles = match short(&l["miles"]) {
                Cell::Num(x, d, ..) => Cell::Num(x, d, self.guess && (l["by"] == "guess" || l["by"] == "route"), None),
                c => c,
            };
            let stay = json!(k["idle"].as_f64().unwrap_or(0.0) + k["work"].as_f64().unwrap_or(0.0));
            let cells = vec![
                Cell::Text((self.t)(&format!("leg.{}", l["type"].as_str().unwrap_or("pass")))), text(&l["port"]), miles, some(&l["zone_miles"], short(&l["zone_miles"])), short(&k["speed"]),
                some(&k["sea"], number(&k["sea"], 2)), some(&stay, number(&stay, 2)), some(&k["charge"], self.money(&k["charge"])), time(&k["arrive"], &l["tz"]), time(&k["sail"], &l["tz"]),
            ];
            Row { cells, ..Row::default() }
        };
        let cols = [
            ("", false), ("field.port", false), ("paper.doc.miles", true), ("paper.doc.zone_miles", true), ("paper.doc.knots", true), ("pnl.sea", true), ("pnl.port", true), ("pnl.charge", true), ("field.arrive", false), ("field.sail", false),
        ];
        Block::Table(self.table("paper.doc.route", &cols, list(&body["legs"]).map(row).collect()))
    }

    fn fuel(&self, calc: &Value) -> Table {
        let mut rows: Vec<Row> = list(&calc["fuels"]).filter(|f| f["used"].as_f64().unwrap_or(0.0) != 0.0 || f["amount"].as_f64().unwrap_or(0.0) != 0.0)
            .map(|f| Row { cells: vec![text(&f["fuel"]), number(&f["used"], 2), number(&f["price"], 2), self.money(&f["amount"])], ..Row::default() }).collect();
        rows.push(Row { cells: vec![Cell::Text((self.t)("paper.doc.total")), Cell::None, Cell::None, self.money(&calc["expenses"]["bunker"])], total: true, ..Row::default() });
        self.table("pnl.bunker", &[("", false), ("paper.doc.tons", true), ("paper.doc.price", true), ("field.amount", true)], rows)
    }

    /// The three columns, or what comes in and goes out of a relet and of a time charter.
    fn money_columns(&self, kind: &str, calc: &Value) -> Block {
        let of = |v: &Value| v.as_f64().unwrap_or(0.0);
        let e = |k: &str| of(&calc["expenses"][k]);
        let profit = of(&calc["profit"]);
        if kind == "relet" {
            let side = |title: &str, s: &Value| {
                let lines = [("pnl.freight", of(&s["freight"])), ("pnl.comm", -of(&s["comm"])), ("pnl.tax", -of(&s["tax"])), ("pnl.liner", -of(&s["liner"])), ("pnl.laytime", of(&s["laytime"]))];
                self.sums(title, &lines, ("paper.doc.net", of(&s["net"])))
            };
            let r = &calc["relet"];
            let lines = [("paper.doc.relet_in", of(&r["in"]["net"])), ("paper.doc.relet_out", -of(&r["out"]["net"])), ("pnl.other", of(&r["other"]))];
            return Block::Side(vec![side("paper.doc.relet_in", &r["in"]), side("paper.doc.relet_out", &r["out"]), self.sums("paper.doc.result", &lines, ("pnl.profit", profit))]);
        }
        if kind == "tc" {
            let o = &calc["tc"]["out"];
            let earned = of(&calc["revenue"]) - of(&o["comm"]);
            let lines = [("pnl.hire", of(&o["hire"])), ("pnl.comm", -of(&o["comm"])), ("pnl.ballast_bonus", of(&o["bonus"])), ("pnl.hold", of(&o["hold"])), ("pnl.comms", of(&o["comms"])), ("pnl.other_in", of(&calc["other_in"]))];
            let income = self.sums("paper.doc.tc_out", &lines, ("paper.doc.total", earned));
            let names = ["bunker", "ballast_bonus", "hold", "comms", "routing", "emission", "other"].map(|k| (format!("pnl.{k}"), e(k)));
            let mut lines = vec![("pnl.hire", of(&calc["hire"]))];
            lines.extend(names.iter().map(|(k, v)| (k.as_str(), *v)));
            let spent = of(&calc["cost"]) - of(&o["comm"]);
            let costs = self.sums("paper.doc.tc_in", &lines, ("paper.doc.total", spent));
            return Block::Side(vec![income, costs, self.sums("paper.doc.result", &[("paper.doc.tc_out", earned), ("paper.doc.tc_in", -spent)], ("pnl.profit", profit))]);
        }
        let names = ["bunker", "charge", "address", "broker", "tax", "laytime", "liner", "comms", "hold", "ballast_bonus", "routing", "emission", "other"]
            .map(|k| (format!("pnl.{k}"), if k == "laytime" { e("des") - e("dem") } else { e(k) }));
        let lines: Vec<(&str, f64)> = names.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        let expenses = self.sums("pnl.opex", &lines, ("paper.doc.total", of(&calc["opex"])));
        let revenue = of(&calc["revenue"]);
        let other = of(&calc["other_in"]);
        let lines = [("pnl.freight", revenue - other), ("pnl.other_in", other), ("pnl.opex", -of(&calc["opex"])), ("pnl.op_profit", of(&calc["op_profit"])), ("pnl.hire", -of(&calc["hire"]))];
        let mut result = self.sums("paper.doc.result", &lines, ("pnl.profit", profit));
        let between = (self.t)("pnl.op_profit");
        result.rows.iter_mut().filter(|r| r.cells[0] == Cell::Text(between.clone())).for_each(|r| r.total = true);
        Block::Side(vec![expenses, self.fuel(calc), result])
    }

    fn band(&self, calc: &Value) -> Block {
        let mut items = vec![((self.t)("pnl.profit"), self.money(&calc["profit"])), ((self.t)("pnl.daily"), self.money(&calc["daily"])), ((self.t)("pnl.days"), number(&calc["days"], 2)), ((self.t)("paper.doc.ton_profit"), number(&calc["ton_profit"], 2))];
        items.retain(|i| !matches!(i.1, Cell::None) && (i.0 != (self.t)("pnl.days") || calc["days"].as_f64() != Some(0.0)));
        Block::Band(items)
    }

    fn pnl(&self, rows: &Value) -> Table {
        let mut out = vec![];
        let row = |p: &Value, under: bool| {
            let good = p["good"].as_bool();
            let name = p["name"].as_str().filter(|n| !n.is_empty()).map_or_else(|| (self.t)(&format!("pnl.{}", p["key"].as_str().unwrap_or("other"))), String::from);
            let toned = |c: Cell| if let Cell::Num(x, d, m, _) = c { Cell::Num(x, d, m, good) } else { c };
            let state = p["state"].as_str().map_or(Cell::None, |s| Cell::Text((self.t)(&format!("status.{s}"))));
            Row { cells: vec![Cell::Text(name), self.money(&p["plan"]), self.money(&p["final"]), toned(self.money(&p["gap"])), toned(number(&p["pct"], 1)), state], total: p["group"] == "total", under }
        };
        for p in list(rows) {
            out.push(row(p, false));
            out.extend(list(&p["rows"]).map(|r| row(r, true)));
        }
        self.table("paper.doc.result", &[("", false), ("pnl.first", true), ("pnl.final", true), ("pnl.gap", true), ("paper.doc.pct", true), ("paper.doc.state", false)], out)
    }

    fn times(&self, rows: &Value) -> Vec<Block> {
        if list(rows).next().is_none() {
            return vec![];
        }
        let day = |v: &Value| v.as_i64().and_then(DateTime::from_timestamp_millis).map_or(Cell::None, |d| Cell::Text(d.with_timezone(&Local).format("%Y-%m-%d").to_string()));
        let row = |r: &Value| Row {
            cells: vec![text(&r["name"]), day(&r["at"]), number(&r["days"], 2), number(&r["sea"], 2), number(&r["port"], 2), self.money(&r["revenue"]), self.money(&r["cost"]), self.money(&r["daily"]), self.money(&r["profit"])],
            ..Row::default()
        };
        let cols = [("", false), ("paper.doc.date", false), ("pnl.days", true), ("pnl.sea", true), ("pnl.port", true), ("pnl.revenue", true), ("pnl.cost", true), ("pnl.daily", true), ("pnl.profit", true)];
        let of = |v: &Value| v.as_f64().unwrap_or(0.0);
        let bar = |r: &Value| Bar { name: r["name"].as_str().unwrap_or_default().into(), sea: of(&r["sea"]), port: of(&r["port"]), profit: of(&r["profit"]) };
        vec![Block::Table(self.table("paper.doc.times", &cols, list(rows).map(row).collect())), Block::Bars(list(rows).map(bar).collect())]
    }

    fn doc(&self, view: &Value, times: &Value) -> Doc {
        let (body, calc) = (&view["body"], &view["calc"]);
        let kind = view["kind"].as_str().unwrap_or("voyage");
        let real = !view["voyage"].is_null();
        let own = view["name"].as_str().unwrap_or_default();
        let name = view["estimate"]["name"].as_str().map_or_else(|| own.to_string(), |e| format!("{e} – {own}"));
        let mut blocks = vec![self.vessel(body)];
        if list(&body["cargo"]).next().is_some() && kind != "tc" {
            blocks.push(self.cargo(body, calc));
        }
        if real {
            blocks.push(Block::Table(self.pnl(&view["voyage"]["pnl"])));
        } else {
            match kind {
                "voyage" => blocks.push(self.route(body, calc)),
                "tc" => blocks.push(self.charter(body, calc)),
                _ => {}
            }
            blocks.push(self.money_columns(kind, calc));
        }
        blocks.push(self.band(calc));
        let words = |key: &str, v: &Value| v.as_str().filter(|s| !s.trim().is_empty()).map(|s| Block::Words((self.t)(key), s.trim().into()));
        if real {
            if self.reason {
                blocks.extend(words("paper.doc.reason", &body["reason"]));
            }
            blocks.extend(self.times(times));
        }
        if self.note.unwrap_or(body["note_on_paper"] == true) {
            blocks.extend(words("paper.doc.note", &body["note"]));
        }
        Doc {
            title: (self.t)(if real { "paper.doc.report" } else { "paper.doc.estimate" }),
            name,
            date: Local::now().format("%Y-%m-%d").to_string(),
            currency: body["currency"].as_str().unwrap_or("USD").into(),
            sample: view["sample"].as_i64().unwrap_or(0) != 0 || view["sample"] == true || view["estimate"]["sample"].as_i64().unwrap_or(0) != 0,
            blocks,
        }
    }

    fn charter(&self, body: &Value, calc: &Value) -> Block {
        let (tc, k) = (&body["tc"], &calc["tc"]);
        let steps: Vec<&Value> = list(&tc["steps"]).collect();
        let row = |(i, s): (usize, &&Value)| {
            let once = |c: Cell| if i == 0 { c } else { Cell::None };
            let last = steps.len() == 1;
            let cells = vec![
                once(text(&tc["account"])), once(text(&tc["delivery"])), once(text(&tc["redelivery"])), once(time(&k["start"], &Value::Null)), once(time(&k["end"], &Value::Null)),
                if last && s["days"].is_null() { short(&tc["days"]) } else { short(&s["days"]) }, time(&s["until"], &Value::Null), number(&s["rate"], self.digits),
            ];
            Row { cells, ..Row::default() }
        };
        let cols = [
            ("field.account", false), ("paper.doc.delivery", false), ("paper.doc.redelivery", false), ("paper.doc.from", false), ("paper.doc.to", false), ("pnl.days", true), ("paper.doc.until", false), ("paper.doc.day_rate", true),
        ];
        Block::Table(self.table("paper.doc.charter", &cols, steps.iter().enumerate().map(row).collect()))
    }
}

// ---------- the drawing

fn shown(c: &Cell, lang: &str) -> String {
    match c {
        Cell::None => String::new(),
        Cell::Text(s) => s.clone(),
        Cell::Num(x, d, mark, _) => format!("{}{}", num(lang, *x, *d), if *mark { " *" } else { "" }),
        Cell::Time(t, utc) => format!("{}{}", t.format("%Y-%m-%d %H:%M"), if *utc { " UTC" } else { "" }),
    }
}

fn wide(c: char) -> bool {
    c as u32 >= 0x1100 && !(0x2000..0x2e80).contains(&(c as u32))
}

/// Lines no wider than `w`, broken at spaces, between Chinese and Japanese letters, and inside a word that fits no line.
fn wrap(s: &str, size: f64, bold: bool, w: f64) -> Vec<String> {
    let mut out = vec![];
    for part in s.split('\n') {
        let mut line = String::new();
        let mut words: Vec<String> = vec![];
        let mut last = ' ';
        for c in part.chars() {
            match words.last_mut() {
                Some(word) if last != ' ' && !(wide(c) && wide(last) && !hangul(c) && !"、。，．）」)".contains(c)) => word.push(c),
                _ => words.push(c.into()),
            }
            last = c;
        }
        for word in words {
            if width(&(line.clone() + word.trim_end()), size, bold) <= w {
                line += &word;
                continue;
            }
            if !line.trim().is_empty() {
                out.push(std::mem::take(&mut line).trim_end().to_string());
            }
            line.clear();
            for c in word.trim_start().chars() {
                if !line.is_empty() && width(&format!("{line}{c}"), size, bold) > w {
                    out.push(std::mem::take(&mut line));
                }
                line.push(c);
            }
        }
        out.push(line.trim_end().to_string());
    }
    out
}

/// The text cut to a width, with an ellipsis.
fn fit(s: &str, size: f64, bold: bool, w: f64) -> String {
    if width(s, size, bold) <= w {
        return s.into();
    }
    let mut cut: String = s.into();
    while !cut.is_empty() && width(&format!("{cut}…"), size, bold) > w {
        cut.pop();
    }
    cut.trim_end().to_string() + "…"
}

struct Pen<'a> {
    w: f64,
    h: f64,
    lang: &'a str,
    pages: Vec<Vec<Value>>,
    y: f64,
    /// The pages of sample documents are stamped.
    stamp: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn write(x: f64, y: f64, s: &str, size: f64, bold: bool, color: &str, align: &str, w: f64) -> Value {
    json!({ "t": "text", "x": x, "y": y, "s": s, "size": size, "bold": bold, "color": color, "align": align, "w": w })
}

fn line(x1: f64, y1: f64, x2: f64, y2: f64, w: f64, color: &str) -> Value {
    json!({ "t": "line", "x1": x1, "y1": y1, "x2": x2, "y2": y2, "w": w, "color": color })
}

fn rect(x: f64, y: f64, w: f64, h: f64, fill: Option<&str>, stroke: Option<&str>) -> Value {
    json!({ "t": "rect", "x": x, "y": y, "w": w, "h": h, "fill": fill, "stroke": stroke })
}

/// Text after a column of numbers stands a little apart from them.
fn dent(t: &Table, i: usize) -> f64 {
    if i > 0 && t.cols[i - 1].1 && !t.cols[i].1 { 8.0 } else { 0.0 }
}

/// Drawn from 0 down, moved to its place when that is known.
struct Piece {
    h: f64,
    ops: Vec<Value>,
}

fn moved(op: &Value, dy: f64) -> Value {
    let mut op = op.clone();
    for k in ["y", "y1", "y2"] {
        if let Some(y) = op[k].as_f64() {
            op[k] = json!(((y + dy) * 100.0).round() / 100.0);
        }
    }
    op
}

impl Pen<'_> {
    fn inner(&self) -> f64 {
        self.w - 2.0 * MARGIN
    }

    fn bottom(&self) -> f64 {
        self.h - MARGIN - 12.0
    }

    fn page(&mut self) {
        let mut ops = vec![];
        if let Some(s) = &self.stamp {
            let wide = width(s, 10.0, true) + 16.0;
            ops.push(rect(self.w - MARGIN - wide, 16.0, wide, 17.0, None, Some(BAD)));
            ops.push(write(self.w - MARGIN - wide / 2.0, 28.0, s, 10.0, true, BAD, "c", wide));
        }
        self.pages.push(ops);
        self.y = MARGIN;
    }

    fn room(&mut self, h: f64) {
        if self.y + h > self.bottom() && self.y > MARGIN {
            self.page();
        }
    }

    fn put(&mut self, p: &Piece) {
        let y = self.y;
        if let Some(page) = self.pages.last_mut() {
            page.extend(p.ops.iter().map(|op| moved(op, y)));
        }
        self.y += p.h;
    }

    /// The largest letters in which every number and word of the table fits, and the widths of its columns.
    fn columns(&self, t: &Table, w: f64) -> (f64, Vec<f64>) {
        let mut size = 8.0;
        loop {
            let mut least = vec![];
            let mut most = vec![];
            for (i, (head, right)) in t.cols.iter().enumerate() {
                let head_word = head.split(' ').flat_map(|s| if s.chars().any(wide) { s.chars().collect::<Vec<_>>().chunks(3).map(|c| c.iter().collect()).collect() } else { vec![s.to_string()] }).map(|s: String| width(&s, size - 0.5, false)).fold(0.0, f64::max);
                let of = |f: &dyn Fn(&Row) -> f64| t.rows.iter().map(f).fold(0.0, f64::max);
                let whole = of(&|r| width(&shown(&r.cells[i], self.lang), size, r.total) + if r.under { 8.0 } else { 0.0 });
                let fixed = *right || t.rows.iter().any(|r| matches!(r.cells[i], Cell::Time(..)));
                let small = if fixed { whole } else { whole.min(of(&|r| match &r.cells[i] { Cell::Text(s) if !s.chars().any(wide) => s.split(' ').map(|p| width(p, size, r.total)).fold(0.0, f64::max), _ => 40.0 }).clamp(24.0, 90.0)) };
                least.push(small.max(head_word) + 2.0 * PAD + dent(t, i));
                most.push(whole.max(width(head, size - 0.5, false)) + 2.0 * PAD + dent(t, i));
            }
            let (low, high): (f64, f64) = (least.iter().sum(), most.iter().sum());
            if low <= w || size <= 4.5 {
                let share = if high > low { ((w - low) / (high - low)).clamp(0.0, 1.0) } else { 0.0 };
                let mut got: Vec<f64> = least.iter().zip(&most).map(|(a, b)| a + (b - a) * share).collect();
                let sum: f64 = got.iter().sum();
                got.iter_mut().for_each(|g| *g += (w - sum) / t.cols.len() as f64);
                return (size, got);
            }
            size -= 0.5;
        }
    }

    fn title(&self, s: &str, x: f64, w: f64) -> Piece {
        Piece { h: 16.0, ops: vec![write(x, 10.0, &fit(s, 9.5, true, w), 9.5, true, MAIN, "l", w)] }
    }

    fn head(&self, t: &Table, x: f64, size: f64, cols: &[f64]) -> Piece {
        if t.cols.iter().all(|c| c.0.is_empty()) {
            return Piece { h: 2.0, ops: vec![line(x, 0.0, x + cols.iter().sum::<f64>(), 0.0, 0.8, MAIN)] };
        }
        let size = size - 0.5;
        let cells: Vec<Vec<String>> = t.cols.iter().zip(cols).enumerate().map(|(i, (c, w))| wrap(&c.0, size, false, w - 2.0 * PAD - dent(t, i))).collect();
        let tall = cells.iter().map(Vec::len).max().unwrap_or(1) as f64 * size * LEAD + 5.0;
        let total: f64 = cols.iter().sum();
        let mut ops = vec![rect(x, 0.0, total, tall, Some(TINT), None), line(x, 0.0, x + total, 0.0, 0.8, MAIN)];
        let mut at = x;
        for (c, ((lines, w), (_, right))) in cells.iter().zip(cols).zip(&t.cols).enumerate() {
            let in_by = PAD + dent(t, c);
            for (i, s) in lines.iter().enumerate() {
                // One line stands on the floor of the head, next to the numbers.
                let y = tall - 4.5 - (lines.len() - 1 - i) as f64 * size * LEAD;
                ops.push(write(if *right { at + w - PAD } else { at + in_by }, y, s, size, false, SOFT, if *right { "r" } else { "l" }, w - PAD - in_by));
            }
            at += w;
        }
        Piece { h: tall, ops }
    }

    fn row(&self, t: &Table, r: &Row, x: f64, size: f64, cols: &[f64]) -> Piece {
        let mut ops = vec![];
        let mut at = x;
        let mut tall = 0f64;
        for (i, (c, w)) in r.cells.iter().zip(cols).enumerate() {
            let right = t.cols[i].1;
            let in_by = dent(t, i) + if r.under && i == 0 { 8.0 } else { 0.0 };
            let color = match c {
                Cell::Num(.., Some(true)) => GOOD,
                Cell::Num(.., Some(false)) => BAD,
                _ if r.under => SOFT,
                _ => INK,
            };
            let s = shown(c, self.lang);
            let lines = if right { vec![s] } else { wrap(&s, size, r.total, w - 2.0 * PAD - in_by) };
            for (n, s) in lines.iter().enumerate().filter(|l| !l.1.is_empty()) {
                let y = 3.0 + size + n as f64 * size * LEAD;
                ops.push(write(if right { at + w - PAD } else { at + PAD + in_by }, y, s, size, r.total, color, if right { "r" } else { "l" }, w - 2.0 * PAD - in_by));
            }
            tall = tall.max(lines.len() as f64 * size * LEAD + 5.0);
            at += w;
        }
        ops.insert(0, line(x, tall, at, tall, 0.5, RULE));
        if r.total {
            ops.insert(0, rect(x, 0.0, at - x, tall, Some(TINT), None));
        }
        Piece { h: tall, ops }
    }

    fn table(&mut self, t: &Table) {
        let (size, cols) = self.columns(t, self.inner());
        let head = self.head(t, MARGIN, size, &cols);
        let title = self.title(&t.title, MARGIN, self.inner());
        let rows: Vec<Piece> = t.rows.iter().map(|r| self.row(t, r, MARGIN, size, &cols)).collect();
        self.room(title.h + head.h + rows.first().map_or(0.0, |r| r.h));
        self.put(&title);
        self.put(&head);
        for r in &rows {
            if self.y + r.h > self.bottom() {
                self.page();
                self.put(&head);
            }
            self.put(r);
        }
        self.y += GAP;
    }

    fn side(&mut self, tables: &[Table]) {
        let gap = 12.0;
        // The fuel has four columns, the others two.
        let weigh = |t: &Table| if t.cols.len() > 2 { 1.2 } else { 1.0 };
        let all: f64 = tables.iter().map(weigh).sum();
        let mut x = MARGIN;
        let mut done = vec![];
        for t in tables {
            let w = (self.inner() - gap * (tables.len() as f64 - 1.0)) * weigh(t) / all;
            let (size, cols) = self.columns(t, w);
            let mut pieces = vec![self.title(&t.title, x, w), self.head(t, x, size, &cols)];
            pieces.extend(t.rows.iter().map(|r| self.row(t, r, x, size, &cols)));
            done.push(pieces);
            x += w + gap;
        }
        let tall = done.iter().map(|p| p.iter().map(|p| p.h).sum::<f64>()).fold(0.0, f64::max);
        if tall > self.bottom() - MARGIN {
            tables.iter().for_each(|t| self.table(t));
            return;
        }
        self.room(tall);
        let top = self.y;
        for pieces in &done {
            self.y = top;
            pieces.iter().for_each(|p| self.put(p));
        }
        self.y = top + tall + GAP;
    }

    fn band(&mut self, items: &[(String, Cell)], currency: &str) {
        let each = self.inner() / items.len().max(1) as f64;
        let mut ops = vec![rect(MARGIN, 0.0, self.inner(), 40.0, Some(TINT), None), rect(MARGIN, 0.0, 3.0, 40.0, Some(MAIN), None)];
        for (i, (name, c)) in items.iter().enumerate() {
            let x = MARGIN + each * i as f64 + 12.0;
            let w = each - 16.0;
            let bad = matches!(c, Cell::Num(x, ..) if *x < 0.0);
            let s = if i == 0 { format!("{} {currency}", shown(c, self.lang)) } else { shown(c, self.lang) };
            let size = [14.0, 13.0, 12.0, 11.0, 10.0, 9.0, 8.0, 7.0].into_iter().find(|z| width(&s, *z, true) <= w).unwrap_or(6.0);
            ops.push(write(x, 14.0, &fit(name, 8.0, false, w), 8.0, false, SOFT, "l", w));
            ops.push(write(x, 31.0, &s, size, true, if bad { BAD } else { INK }, "l", w));
        }
        self.room(40.0);
        self.put(&Piece { h: 40.0, ops });
        self.y += GAP;
    }

    fn words(&mut self, title: &str, s: &str) {
        let title = self.title(title, MARGIN, self.inner());
        self.room(title.h + 12.0);
        self.put(&title);
        for s in wrap(s, 8.5, false, self.inner()) {
            self.room(12.0);
            self.put(&Piece { h: 12.0, ops: if s.is_empty() { vec![] } else { vec![write(MARGIN, 9.0, &s, 8.5, false, INK, "l", self.inner())] } });
        }
        self.y += GAP;
    }

    /// The profit from zero to both sides on the left, the days at sea and in port on the right.
    fn bars(&mut self, bars: &[Bar], digits: usize, t: &dyn Fn(&str) -> String) {
        let half = (self.inner() - 24.0) / 2.0;
        let names = bars.iter().map(|b| width(&b.name, 8.0, false)).fold(0.0, f64::max).min(half * 0.3);
        let profits: Vec<String> = bars.iter().map(|b| num(self.lang, b.profit, digits)).collect();
        let figures = profits.iter().map(|p| width(p, 8.0, false)).fold(0.0, f64::max);
        let (low, high) = (bars.iter().map(|b| b.profit).fold(0.0, f64::min), bars.iter().map(|b| b.profit).fold(0.0, f64::max));
        let from = MARGIN + names + 8.0;
        let room = half - names - figures - 14.0;
        let scale = if high > low { room / (high - low) } else { 0.0 };
        let right = MARGIN + half + 24.0;
        let day_from = right + names + 8.0;
        let day_text = |b: &Bar| num(self.lang, b.sea + b.port, 2);
        let day_figures = bars.iter().map(|b| width(&day_text(b), 8.0, false)).fold(0.0, f64::max);
        let longest = bars.iter().map(|b| b.sea + b.port).fold(0.0, f64::max);
        let day_scale = if longest > 0.0 { (half - names - day_figures - 14.0) / longest } else { 0.0 };
        let mut ops = vec![write(MARGIN, 8.0, &t("pnl.profit"), 8.0, true, INK, "l", half)];
        let mut x = right;
        for (key, fill) in [("pnl.sea", MAIN), ("pnl.port", "#9db8cf")] {
            let s = t(key);
            ops.push(rect(x, 1.5, 7.0, 7.0, Some(fill), None));
            ops.push(write(x + 10.0, 8.0, &s, 8.0, false, SOFT, "l", half / 2.0));
            x += 22.0 + width(&s, 8.0, false);
        }
        let tall = 15.0;
        for (i, b) in bars.iter().enumerate() {
            let y = 16.0 + i as f64 * tall;
            let name = fit(&b.name, 8.0, false, names + 0.1);
            let zero = from - low * scale;
            let long = b.profit.abs() * scale;
            ops.push(write(MARGIN, y + 8.0, &name, 8.0, false, INK, "l", names + 0.1));
            ops.push(rect(if b.profit < 0.0 { zero - long } else { zero }, y, long, 10.0, Some(if b.profit < 0.0 { BAD } else { MAIN }), None));
            ops.push(write(MARGIN + half, y + 8.0, &profits[i], 8.0, false, INK, "r", figures + 0.1));
            ops.push(write(right, y + 8.0, &name, 8.0, false, INK, "l", names + 0.1));
            ops.push(rect(day_from, y, b.sea.max(0.0) * day_scale, 10.0, Some(MAIN), None));
            ops.push(rect(day_from + b.sea.max(0.0) * day_scale, y, b.port.max(0.0) * day_scale, 10.0, Some("#9db8cf"), None));
            ops.push(write(right + half, y + 8.0, &day_text(b), 8.0, false, INK, "r", day_figures + 0.1));
        }
        let h = 16.0 + bars.len() as f64 * tall;
        ops.push(line(from - low * scale, 14.0, from - low * scale, h, 0.5, SOFT));
        self.room(h);
        self.put(&Piece { h, ops });
        self.y += GAP;
    }

    fn top(&mut self, d: &Doc, company: &str, logo: Option<&str>) {
        let half = self.inner() * 0.5 - 10.0;
        let mut ops = vec![];
        let mut left = 0.0;
        if let Some((src, (w, h))) = logo.and_then(|l| Some((l, picture_size(l)?))) {
            let k = (130.0 / f64::from(w)).min(40.0 / f64::from(h));
            ops.push(json!({ "t": "pic", "x": MARGIN, "y": 0.0, "w": f64::from(w) * k, "h": f64::from(h) * k, "src": src }));
            left = f64::from(h) * k + 6.0;
        }
        for s in wrap(company, 9.0, true, half).iter().take(3).filter(|s| !s.is_empty()) {
            ops.push(write(MARGIN, left + 9.0, s, 9.0, true, INK, "l", half));
            left += 12.0;
        }
        let x = self.w - MARGIN;
        ops.push(write(x, 15.0, &fit(&d.title, 17.0, true, half), 17.0, true, INK, "r", half));
        let mut right = 21.0;
        for s in wrap(&d.name, 10.0, false, half).iter().take(3) {
            ops.push(write(x, right + 10.0, s, 10.0, false, INK, "r", half));
            right += 13.0;
        }
        ops.push(write(x, right + 10.0, &format!("{} · {}", d.date, d.currency), 8.5, false, SOFT, "r", half));
        let h = left.max(right + 14.0) + 6.0;
        ops.push(line(MARGIN, h, x, h, 1.2, MAIN));
        self.put(&Piece { h: h + GAP, ops });
    }

    fn approvals(&mut self, names: &[String]) {
        let (w, h) = (84.0, 58.0);
        let mut ops = vec![];
        for (i, s) in names.iter().enumerate() {
            let x = self.w - MARGIN - w * (names.len() - i) as f64;
            ops.push(rect(x, 0.0, w, h, None, Some(RULE)));
            ops.push(line(x, 16.0, x + w, 16.0, 0.75, RULE));
            ops.push(write(x + w / 2.0, 11.0, &fit(s, 8.0, false, w - 8.0), 8.0, false, SOFT, "c", w - 8.0));
        }
        self.room(h);
        self.put(&Piece { h, ops });
    }
}

struct Made {
    docs: Vec<Doc>,
    company: String,
    logo: Option<String>,
    approvals: Vec<String>,
    digits: usize,
    lang: String,
}

fn make(app: &App, src: &Value, args: &Value) -> Result<Made, plugin_kit::rpc::Fault> {
    let set = &src["settings"];
    let views: Vec<&Value> = list(&src["views"]).collect();
    if views.is_empty() {
        return Err(user("error.nothing"));
    }
    let lang = args["lang"].as_str().filter(|l| plugin_kit::LANGS.contains(l)).unwrap_or("en").to_string();
    let texts = app.env().texts;
    let t = |key: &str| texts.t(&lang, key, &[]);
    let digits = set["digits"].as_u64().unwrap_or(2).min(4) as usize;
    let maker = Maker { t: &t, digits, guess: args["guess"] != false, note: args["note"].as_bool(), reason: args["reason"] != false };
    let docs = views.iter().map(|v| maker.doc(v, &src["milestones"])).collect();
    let given = |k: &str| if args[k].is_null() { set[k].clone() } else { args[k].clone() };
    let approvals = if args["approvals"].is_array() { &args["approvals"] } else { &set["approvers"] };
    Ok(Made {
        docs,
        company: given("company").as_str().unwrap_or_default().trim().chars().take(120).collect(),
        logo: given("logo").as_str().map(String::from),
        approvals: list(approvals).filter_map(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).take(4).map(String::from).collect(),
        digits,
        lang,
    })
}

fn draw(app: &App, m: &Made, landscape: bool) -> Vec<Value> {
    let texts = app.env().texts;
    let t = |key: &str| texts.t(&m.lang, key, &[]);
    let (w, h) = if landscape { (A4.1, A4.0) } else { A4 };
    let mut pen = Pen { w, h, lang: &m.lang, pages: vec![], y: 0.0, stamp: None };
    let mut starts = vec![];
    for d in &m.docs {
        pen.stamp = d.sample.then(|| t("paper.doc.sample"));
        starts.push(pen.pages.len());
        pen.page();
        pen.top(d, &m.company, m.logo.as_deref());
        for b in &d.blocks {
            match b {
                Block::Table(x) => pen.table(x),
                Block::Side(x) => pen.side(x),
                Block::Band(x) => pen.band(x, &d.currency),
                Block::Words(a, s) => pen.words(a, s),
                Block::Bars(x) => pen.bars(x, m.digits, &t),
            }
        }
        let marked = d.blocks.iter().any(|b| matches!(b, Block::Table(x) if x.rows.iter().any(|r| r.cells.iter().any(|c| matches!(c, Cell::Num(_, _, true, _))))));
        if marked {
            let s = format!("* {}", t("paper.doc.guess"));
            for s in wrap(&s, 7.5, false, pen.inner()) {
                pen.room(10.0);
                pen.put(&Piece { h: 10.0, ops: vec![write(MARGIN, 7.0, &s, 7.5, false, SOFT, "l", pen.inner())] });
            }
            pen.y += GAP;
        }
        if !m.approvals.is_empty() {
            pen.approvals(&m.approvals);
        }
    }
    let all = pen.pages.len();
    let foot = h - MARGIN + 6.0;
    pen.pages.iter_mut().enumerate().map(|(i, ops)| {
        let d = &m.docs[starts.iter().rposition(|s| *s <= i).unwrap_or(0)];
        let mut ops = std::mem::take(ops);
        ops.push(write(MARGIN, foot, &fit(&d.name, 7.5, false, w * 0.6), 7.5, false, SOFT, "l", w * 0.6));
        ops.push(write(w - MARGIN, foot, &format!("{} / {all}", i + 1), 7.5, false, SOFT, "r", 60.0));
        json!({ "w": w, "h": h, "ops": ops })
    }).collect()
}

/// A name a file can have on every system.
fn file_name(m: &Made) -> String {
    let d = &m.docs[0];
    let clean: String = d.name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let clean: String = clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    let clean = clean.trim_matches(|c| c == '.' || c == ' ').to_string();
    if clean.is_empty() { "voyage-estimate".into() } else { clean }
}

/// `src`: `{views, milestones, settings}`. `args`: `Paper` of the contract.
pub fn pages(app: &App, src: &Value, args: &Value) -> Rpc {
    let m = make(app, src, args)?;
    Ok(json!({ "pages": draw(app, &m, args["landscape"] == true), "name": file_name(&m) }))
}

/// Papers made earlier were saved elsewhere by then.
fn sweep(dir: &std::path::Path) {
    let old = |p: &std::path::Path| p.metadata().and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|age| age > PAPERS_KEPT);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| old(&e.path())) {
        let _ = std::fs::remove_dir_all(e.path());
    }
}

/// `args` also has `as`: `pdf` or `xlsx`. The file is in the data folder, for the screen to hand over.
pub fn save(app: &App, src: &Value, args: &Value) -> Rpc {
    let m = make(app, src, args)?;
    let (bytes, ending) = match args["as"].as_str() {
        Some("xlsx") => (sheet::file(&m.docs, &app.env().texts.t(&m.lang, "paper.doc.sample", &[])).map_err(|e| {
            eprintln!("xlsx: {e}");
            user("error.failed")
        })?, "xlsx"),
        _ => (render(&draw(app, &m, args["landscape"] == true), &m.lang, &m.docs[0].name), "pdf"),
    };
    let all = app.env().data.join("paper");
    sweep(&all);
    let own = plugin_kit::unique();
    let name = format!("{}.{ending}", file_name(&m));
    let write = || std::fs::create_dir_all(all.join(&own)).and_then(|()| std::fs::write(all.join(&own).join(&name), &bytes));
    write().map_err(|e| {
        eprintln!("paper: {e}");
        user("error.failed")
    })?;
    Ok(json!({ "file": format!("paper/{own}/{name}"), "name": name }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::tests::logo;
    use crate::words::tests::{stub, view};
    use std::sync::Arc;

    fn app() -> Arc<App> {
        App::test(crate::app::This, env!("CARGO_MANIFEST_DIR"), "ko")
    }

    fn src(docs: &[&str]) -> Value {
        let s = stub();
        json!({ "views": docs.iter().map(|d| view(d)).collect::<Vec<_>>(), "milestones": s["milestones"], "settings": s["settings"] })
    }

    fn texts(page: &Value) -> Vec<String> {
        list(&page["ops"]).filter_map(|o| o["s"].as_str()).map(String::from).collect()
    }

    /// No text leaves the page or its own room, and no two texts are on each other.
    fn neat(pages: &Value) {
        for p in list(pages) {
            let (w, h) = (p["w"].as_f64().unwrap(), p["h"].as_f64().unwrap());
            let mut boxes: Vec<(f64, f64, f64, f64, String)> = vec![];
            for o in list(&p["ops"]).filter(|o| o["t"] == "text") {
                let n = |k: &str| o[k].as_f64().unwrap();
                let s = o["s"].as_str().unwrap();
                let wide = width(s, n("size"), o["bold"] == true);
                assert!(wide <= n("w") + 0.6, "{s} is {wide} wide in {}", o["w"]);
                let x = n("x") - match o["align"].as_str() { Some("r") => wide, Some("c") => wide / 2.0, _ => 0.0 };
                assert!(x >= MARGIN - 0.6 && x + wide <= w - MARGIN + 0.6 && n("y") <= h - 20.0 && n("y") > 15.0, "{s} at {x}, {}", n("y"));
                let b = (x, n("y") - n("size") * 0.7, x + wide, n("y"), s.to_string());
                if let Some(o) = boxes.iter().find(|o| o.0 < b.2 - 0.5 && b.0 < o.2 - 0.5 && o.1 < b.3 - 0.5 && b.1 < o.3 - 0.5) {
                    panic!("{} is on {}", b.4, o.4);
                }
                boxes.push(b);
            }
        }
    }

    #[test]
    fn everything_fits_in_every_shape_and_language() {
        let app = app();
        let mut long = src(&["option:11"]);
        let v = &mut long["views"][0];
        v["body"]["vessel"]["name"] = json!("한빛 스타 익스프레스 인터내셔널 트라이엄프");
        v["body"]["cargo"][0]["account"] = json!("AVeryLongCompanyNameWithoutAnySpaceInIt Trading and Shipping Company Limited");
        v["body"]["note"] = json!("화물은 우천 시 하역하지 않아요. ".repeat(120));
        v["body"]["note_on_paper"] = json!(true);
        v["calc"]["revenue"] = json!(797_500_000_000.25);
        v["body"]["legs"][1]["by"] = json!("guess");
        let legs: Vec<Value> = (0..60).map(|i| { let mut l = v["body"]["legs"][1 + i % 2].clone(); l["port"] = json!(format!("Porto São João {i}")); l }).collect();
        v["body"]["legs"] = json!(legs);
        for lang in plugin_kit::LANGS {
            for landscape in [false, true] {
                let args = json!({ "lang": lang, "landscape": landscape, "company": "가온 해운", "logo": logo(80), "approvals": ["담당", "팀장", "본부장", "대표"] });
                for s in [&src(&["option:11", "option:12", "option:13", "option:14"]), &src(&["voyage:1"]), &long] {
                    let got = pages(&app, s, &args).unwrap();
                    neat(&got["pages"]);
                }
            }
        }
    }

    #[test]
    fn says_what_the_calculation_says() {
        let app = app();
        let args = json!({ "lang": "ko" });
        let got = pages(&app, &src(&["option:11"]), &args).unwrap();
        let all = texts(&got["pages"][0]);
        for s in ["견적서", "한빛 스타", "Taboneo", "2,520", "392,050.08", "139,435.65 USD", "382.71", "2027-01-07 08:00", "예시", "1 / 1"] {
            assert!(all.iter().any(|t| t == s), "{s} is not in {all:?}");
        }
        assert!(!all.iter().any(|t| t.contains('*') || t.starts_with("paper.") || t.starts_with("pnl.") || t.starts_with("field.")), "{all:?}");
        assert_eq!(got["name"], "석탄 5만 5천 톤 – 1안");

        let mut guess = src(&["option:11"]);
        guess["views"][0]["body"]["legs"][2]["by"] = json!("guess");
        assert!(texts(&pages(&app, &guess, &args).unwrap()["pages"][0]).contains(&"2,520 *".into()));
        assert!(!texts(&pages(&app, &guess, &json!({ "lang": "ko", "guess": false })).unwrap()["pages"][0]).contains(&"2,520 *".into()));

        let report = pages(&app, &src(&["voyage:1"]), &args).unwrap();
        let all: Vec<String> = list(&report["pages"]).flat_map(texts).collect();
        for s in ["항차 보고서", "−19,112.30", "−5,775.00", "적하 마친 날", "일부"] {
            assert!(all.iter().any(|t| t == s), "{s} is not in {all:?}");
        }
        assert!(pages(&app, &json!({ "views": [] }), &args).is_err());
    }

    #[test]
    fn relet_and_charter_add_up_to_the_profit() {
        let app = app();
        let of = |doc: &str| {
            let m = make(&app, &src(&[doc]), &json!({ "lang": "en" })).unwrap();
            let Some(Block::Side(t)) = m.docs[0].blocks.iter().find(|b| matches!(b, Block::Side(_))) else { panic!("no columns") };
            for t in t {
                let v: Vec<f64> = t.rows.iter().map(|r| if let Cell::Num(x, ..) = r.cells[1] { x } else { 0.0 }).collect();
                let (last, rest) = v.split_last().unwrap();
                assert!((rest.iter().sum::<f64>() - last).abs() < 0.01, "{}: {v:?}", t.title);
            }
        };
        of("option:13");
        of("option:14");
    }

    #[test]
    fn saves_one_file_in_its_own_folder_and_sweeps_the_old() {
        let app = app();
        let mut s = src(&["option:11", "option:12"]);
        s["views"][0]["estimate"]["name"] = json!("../a/b:c");
        let old = app.env().data.join("paper/old");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::File::open(&old).unwrap().set_modified(SystemTime::now() - 2 * PAPERS_KEPT).unwrap();
        for (kind, head) in [("pdf", b"%PDF"), ("xlsx", b"PK\x03\x04")] {
            let got = save(&app, &s, &json!({ "as": kind })).unwrap();
            assert_eq!(got["name"], format!("a b c – 1안.{kind}"));
            let bytes = std::fs::read(app.env().data.join(got["file"].as_str().unwrap())).unwrap();
            assert!(bytes.starts_with(head));
        }
        assert!(!old.exists());
    }

    /// `PAPER_OUT=<folder> cargo test samples` writes files to look at.
    #[test]
    fn samples() {
        let Ok(out) = std::env::var("PAPER_OUT") else { return };
        let app = app();
        let mut one = src(&["option:11"]);
        one["views"][0]["body"]["legs"][2]["by"] = json!("guess");
        one["views"][0]["body"]["note"] = json!("São Luís, Açores, Señor, Zürich, Łódź\n石炭の積み込み、揚げ地の港湾費\n煤炭运输合同，费用由租家承担\n한글 — 5 €");
        one["views"][0]["body"]["note_on_paper"] = json!(true);
        let mut trip = src(&["voyage:1"]);
        trip["views"][0]["body"]["reason"] = json!("용선료에서 13,860.00 더 들었어요. 항비에서 7,300.00 더 들었어요.");
        let mut long = one.clone();
        let v = &mut long["views"][0];
        v["body"]["note"] = json!("화물은 우천 시 하역하지 않아요. ".repeat(60));
        let legs: Vec<Value> = (0..45).map(|i| { let mut l = v["body"]["legs"][1 + i % 2].clone(); l["port"] = json!(format!("Porto São João {i}")); l }).collect();
        v["body"]["legs"] = json!(legs);
        let four = src(&["option:11", "option:12", "option:13", "option:14"]);
        for (name, s, lang, wide) in [("ko", &one, "ko", false), ("en-wide", &one, "en", true), ("ja", &one, "ja", false), ("zh", &one, "zh-Hans", false), ("trip-ko", &trip, "ko", false), ("trip-en-wide", &trip, "en", true), ("four", &four, "ko", false), ("long", &long, "fr", false)] {
            let args = json!({ "lang": lang, "landscape": wide, "company": "가온 해운", "logo": logo(80), "approvals": ["담당", "팀장", "대표"] });
            for kind in ["pdf", "xlsx"] {
                let mut args = args.clone();
                args["as"] = json!(kind);
                let got = save(&app, s, &args).unwrap();
                std::fs::copy(app.env().data.join(got["file"].as_str().unwrap()), std::path::Path::new(&out).join(format!("{name}.{kind}"))).unwrap();
            }
        }
    }
}
