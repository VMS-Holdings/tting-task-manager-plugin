//! The printed page as a list of texts, boxes and lines with every place decided. The screen and the PDF draw the same list,
//! so lines break, pages turn and numbers read the same in both.
use crate::fmt;
use crate::fonts;
use crate::pdf;
use crate::rpc::s;
use crate::text::Texts;
use serde_json::{Value, json};

const W: f32 = 794.0;
const H: f32 = 1123.0;
const INK: &str = "#23262e";
const GRAY: &str = "#6a6f7c";
const LINE: &str = "#dfe1e7";
const TINT: &str = "#f1f2f5";
const LOGO: (f32, f32) = (240.0, 86.0);
/// Text in the table, and what stands on both sides of it in a cell.
const CELL: f32 = 12.5;
const PAD: f32 = 10.0;

#[derive(Clone, Copy, PartialEq)]
enum At {
    Start,
    Middle,
    End,
}

/// How a text looks: size, weight, color.
type Look<'a> = (f32, u16, &'a str);

struct Column {
    title: String,
    wide: f32,
    at: At,
}

/// One line of a cell and whether it is the small gray kind.
type CellLine = (String, bool);

struct Row {
    cells: Vec<Vec<CellLine>>,
    /// A title inside the table: one bold line over all columns.
    title: bool,
}

struct Paper<'a> {
    texts: &'a Texts,
    lang: &'a str,
    sheet: &'a Value,
    currency: String,
    margin: f32,
    compact: bool,
    grid: bool,
    color: &'static str,
    pages: Vec<Vec<Value>>,
    y: f32,
    me_box: Value,
}

fn round(n: f32) -> f64 {
    (f64::from(n) * 100.0).round() / 100.0
}

/// Line breaks may stand between two of these letters, and not only at a space.
fn breaks_anywhere(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
}

fn cannot_start(c: char) -> bool {
    "、。，．・：；？！）」』】〉》〕］｝ー々ゝヽぁぃぅぇぉっゃゅょァィゥェォッャュョ%,.!?:;)]}".contains(c)
}

fn cannot_end(c: char) -> bool {
    "（「『【〈《〔［｛([{".contains(c)
}

fn wrap(lang: &str, weight: u16, size: f32, text: &str, wide: f32) -> Vec<String> {
    let mut out = vec![];
    for part in text.trim_end().split('\n') {
        let part: Vec<char> = part.chars().map(|c| if c == '\t' { ' ' } else { c }).filter(|c| !c.is_control()).collect();
        let (mut from, mut cut, mut used) = (0, 0, 0.0);
        let mut i = 0;
        while i < part.len() {
            let c = part[i];
            if i > from && (part[i - 1] == ' ' || ((breaks_anywhere(c) || breaks_anywhere(part[i - 1])) && !cannot_start(c) && !cannot_end(part[i - 1]))) {
                cut = i;
            }
            used += fonts::width(lang, weight, size, c.encode_utf8(&mut [0; 4]));
            if used > wide && i > from && c != ' ' {
                let end = if cut > from { cut } else { i };
                out.push(part[from..end].iter().collect::<String>().trim_end().to_string());
                (from, cut, used, i) = (end, end, 0.0, end);
                continue;
            }
            i += 1;
        }
        out.push(part[from..].iter().collect::<String>().trim_end().to_string());
    }
    out
}

fn zero(value: &str) -> bool {
    !value.bytes().any(|b| (b'1'..=b'9').contains(&b))
}

impl<'a> Paper<'a> {
    fn new(texts: &'a Texts, lang: &'a str, sheet: &'a Value) -> Self {
        let style = s(&sheet["look"], "style");
        let color = match s(&sheet["look"], "color").as_str() {
            "orange" => "#c2570c",
            "blue" => "#2a5bc4",
            "green" => "#1d7a4d",
            "red" => "#b3261e",
            _ => "#2b303c",
        };
        let compact = style == "compact";
        let mut paper = Paper {
            texts,
            lang,
            sheet,
            currency: s(sheet, "currency"),
            margin: if compact { 36.0 } else { 54.0 },
            compact,
            grid: style == "table",
            color,
            pages: vec![],
            y: 0.0,
            me_box: Value::Null,
        };
        paper.turn();
        paper
    }

    fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }

    fn turn(&mut self) {
        self.pages.push(vec![]);
        self.y = self.margin;
        if self.sheet["void"].as_bool().unwrap_or(false) {
            let word = self.t("state.void");
            let size = (150.0f32).min(150.0 * 560.0 / fonts::width(self.lang, 600, 150.0, &word).max(1.0));
            self.text(W / 2.0, H / 2.0 + 60.0, (size, 600, "#eceef2"), At::Middle, &word);
            if let Some(op) = self.ops().last_mut() {
                op["rot"] = json!(-30);
            }
        }
    }

    fn ops(&mut self) -> &mut Vec<Value> {
        self.pages.last_mut().expect("there is always a page")
    }

    fn bottom(&self) -> f32 {
        H - self.margin.max(44.0)
    }

    fn right(&self) -> f32 {
        W - self.margin
    }

    fn inner(&self) -> f32 {
        W - 2.0 * self.margin
    }

    fn width(&self, (size, weight, _): Look, text: &str) -> f32 {
        fonts::width(self.lang, weight, size, text)
    }

    fn text(&mut self, x: f32, y: f32, look: Look, at: At, text: &str) {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if text.trim().is_empty() {
            return;
        }
        let w = self.width(look, &text);
        let anchor = match at {
            At::Start => "start",
            At::Middle => "middle",
            At::End => "end",
        };
        let op = json!({ "t": "text", "x": round(x), "y": round(y), "w": round(w), "size": round(look.0), "weight": look.1, "color": look.2, "anchor": anchor, "s": text });
        self.ops().push(op);
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, fill: &str) {
        let op = json!({ "t": "rect", "x": round(x), "y": round(y), "w": round(w), "h": round(h), "fill": fill });
        self.ops().push(op);
    }

    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        let op = json!({ "t": "line", "x1": round(x1), "y1": round(y1), "x2": round(x2), "y2": round(y2), "color": LINE, "width": 1 });
        self.ops().push(op);
    }

    /// Lines of text one under another from `self.y`, which ends below the last one.
    fn stack(&mut self, x: f32, wide: f32, look: Look, tall: f32, text: &str) {
        for l in wrap(self.lang, look.1, look.0, text, wide) {
            self.y += tall;
            self.text(x, self.y - tall * 0.3, look, At::Start, &l);
        }
    }

    /// The logo and who sends it on the left, the title on the right.
    fn head(&mut self, title: &str, under: &str) {
        let (left, right, top) = (self.margin, self.right(), self.margin);
        let color = if self.color == "#2b303c" { INK } else { self.color };
        let size = 37.0f32.min(37.0 * self.inner() * 0.55 / self.width((37.0, 300, ""), title));
        self.text(right, top + 42.0, (size, 300, color), At::End, title);
        let room = self.inner() * 0.5;
        let mut title_end = top + 48.0;
        for l in wrap(self.lang, 600, 13.0, under, room) {
            title_end += 20.0;
            self.text(right, title_end, (13.0, 600, INK), At::End, &l);
        }

        let me = &self.sheet["me"];
        let wide = self.inner() - room.min(self.width((size, 300, ""), title).max(self.width((13.0, 600, ""), under))) - 24.0;
        let tall = if self.compact { 18.5 } else { 21.5 };
        self.y = top + 42.0 - 15.0;
        if let Some((w, h)) = pdf::logo_size(&s(me, "logo")) {
            let by = (LOGO.0 / w).min(LOGO.1 / h).min(1.0);
            let op = json!({ "t": "image", "x": round(left), "y": round(top), "w": round(w * by), "h": round(h * by) });
            self.ops().push(op);
            self.y = top + h * by + 12.0;
        }
        let (company, name) = (s(me, "company"), s(me, "name"));
        let biz_no = s(me, "biz_no");
        let biz = if biz_no.is_empty() { String::new() } else { self.texts.t(self.lang, "paper.biz_no", &[("n", biz_no)]) };
        let bold = if company.is_empty() { &name } else { &company };
        let rest = [if company.is_empty() { "" } else { &name }, &s(me, "address"), &s(me, "email"), &s(me, "phone"), &biz].map(String::from);
        if bold.is_empty() && rest.iter().all(String::is_empty) {
            self.me_box = json!({ "x": round(left), "y": round(self.y), "w": 260, "h": 84 });
            self.y += 84.0;
        } else {
            if !bold.is_empty() {
                self.stack(left, wide, (15.0, 600, INK), tall, bold);
            }
            for l in rest.iter().filter(|l| !l.is_empty()) {
                self.stack(left, wide, (13.0, 400, GRAY), tall, l);
            }
        }
        self.y = self.y.max(title_end) + if self.compact { 22.0 } else { 38.0 };
    }

    /// Who gets it on the left, and named values on the right.
    fn who(&mut self, values: &[(String, String, bool)]) {
        let (left, right, top) = (self.margin, self.right(), self.y);
        let tall = if self.compact { 19.0 } else { 23.0 };
        let room = self.inner() * 0.5 - 12.0;
        let (gray, ink, bold) = ((13.0, 400, GRAY), (13.0, 400, INK), (13.0, 600, INK));
        let to = &self.sheet["to"];
        let (company, name) = (s(to, "company"), s(to, "name"));
        self.stack(left, room, gray, tall, &self.t("paper.to"));
        self.stack(left, room, bold, tall, if company.is_empty() { &name } else { &company });
        for l in [if company.is_empty() { "" } else { &name }, &s(to, "address")].iter().filter(|l| !l.is_empty()) {
            self.stack(left, room, ink, tall, l);
        }
        let end = self.y;

        let labels = values.iter().map(|v| self.width(gray, &v.0)).fold(0.0, f32::max);
        let space = room - labels - 26.0;
        let column = values.iter().map(|v| self.width(bold, &v.1)).fold(0.0, f32::max).min(space.max(120.0));
        self.y = top;
        for (label, value, strong) in values {
            let look = if *strong { bold } else { ink };
            self.text(right - column - 26.0, self.y + tall * 0.7, gray, At::End, label);
            for l in wrap(self.lang, look.1, look.0, value, column + 0.5) {
                self.y += tall;
                self.text(right, self.y - tall * 0.3, look, At::End, &l);
            }
        }
        self.y = self.y.max(end) + if self.compact { 12.0 } else { 18.0 };
    }

    fn table_head(&mut self, columns: &[Column]) {
        let tall = if self.compact { 26.0 } else { 32.0 };
        let (left, wide, y, color) = (self.margin, self.inner(), self.y, self.color);
        self.rect(left, y, wide, tall, color);
        let mut x = left;
        for c in columns {
            self.cell(c, x, y + tall / 2.0 + 4.5, (CELL, 600, "#ffffff"), &c.title);
            x += c.wide;
        }
        self.y += tall;
    }

    fn cell(&mut self, column: &Column, x: f32, y: f32, look: Look, text: &str) {
        let x = match column.at {
            At::Start => x + PAD,
            At::Middle => x + column.wide / 2.0,
            At::End => x + column.wide - PAD,
        };
        self.text(x, y, look, column.at, text);
    }

    fn row_pad(&self) -> f32 {
        if self.compact { 5.0 } else { 9.0 }
    }

    fn row_height(&self, row: &Row) -> f32 {
        let of = |cell: &Vec<CellLine>| cell.iter().map(line_height).sum::<f32>();
        2.0 * self.row_pad() + row.cells.iter().map(of).fold(0.0, f32::max)
    }

    fn table(&mut self, columns: &[Column], rows: Vec<Row>) {
        if self.y + 90.0 > self.bottom() {
            self.turn();
        }
        self.table_head(columns);
        let whole = self.bottom() - self.margin - 32.0;
        let heights: Vec<f32> = rows.iter().map(|r| self.row_height(r)).collect();
        for (i, mut row) in rows.into_iter().enumerate() {
            // A title goes to the next page with the row under it.
            let with = if row.title { heights.get(i + 1).map_or(0.0, |h| h.min(whole / 2.0)) } else { 0.0 };
            loop {
                let tall = self.row_height(&row);
                let room = self.bottom() - self.y;
                if tall + with <= room || (tall <= room && tall + with > whole) {
                    self.row(columns, &row, tall);
                    break;
                }
                if tall > whole && room > 90.0 {
                    let rest = self.cut(&mut row, room);
                    let tall = self.row_height(&row);
                    self.row(columns, &row, tall);
                    row = rest;
                }
                self.turn();
                self.table_head(columns);
            }
        }
    }

    /// Keeps in `row` the lines that fit into `room` and gives back the others.
    fn cut(&self, row: &mut Row, room: f32) -> Row {
        let room = room - 2.0 * self.row_pad();
        let cells = row.cells.iter_mut().map(|cell| {
            let mut used = 0.0;
            let fit = cell.iter().take_while(|l| { used += line_height(l); used <= room }).count();
            cell.split_off(fit)
        });
        Row { cells: cells.collect(), title: row.title }
    }

    fn row(&mut self, columns: &[Column], row: &Row, tall: f32) {
        let (left, right, top) = (self.margin, self.right(), self.y);
        let mut x = left;
        for (column, cell) in columns.iter().zip(&row.cells) {
            let mut y = top + self.row_pad();
            for l in cell {
                let look = if l.1 { (11.0, 400, GRAY) } else { (CELL, if row.title { 600 } else { 400 }, INK) };
                self.cell(column, x, y + line_height(l) * 0.72, look, &l.0);
                y += line_height(l);
            }
            if self.grid && (!row.title || x == left) {
                self.line(x, top, x, top + tall);
            }
            x += column.wide;
        }
        if self.grid {
            self.line(right, top, right, top + tall);
        }
        self.y += tall;
        self.line(left, self.y, right, self.y);
    }

    /// Sums under the table on the right, never split between pages. Each: name, value, bold, on a tint.
    fn sums(&mut self, rows: &[(String, String, bool, bool)]) {
        let tall = if self.compact { 24.0 } else { 30.0 };
        if self.y + 12.0 + tall * rows.len() as f32 > self.bottom() {
            self.turn();
        }
        self.y += 12.0;
        let right = self.right();
        let look = |bold: bool| (13.0, if bold { 600 } else { 400 }, INK);
        let values = rows.iter().map(|r| self.width(look(r.2), &r.1)).fold(110.0, f32::max);
        let wide = (self.inner() * 0.46).max(values + 150.0);
        for (name, value, bold, tint) in rows {
            if *tint {
                self.rect(right - wide, self.y, wide, tall, TINT);
            }
            let y = self.y + tall / 2.0 + 4.5;
            let name = wrap(self.lang, look(*bold).1, 13.0, name, wide - values - 40.0).swap_remove(0);
            self.text(right - values - 34.0, y, look(*bold), At::End, &name);
            self.text(right - PAD, y, look(*bold), At::End, value);
            self.y += tall;
        }
    }

    fn section(&mut self, title: &str, body: &str) {
        if body.trim().is_empty() {
            return;
        }
        let tall = if self.compact { 17.0 } else { 19.0 };
        if self.y + 28.0 + 2.0 * tall > self.bottom() {
            self.turn();
        } else {
            self.y += 18.0;
        }
        let (left, wide) = (self.margin, self.inner());
        self.stack(left, wide, (12.0, 600, INK), tall, title);
        for l in wrap(self.lang, 400, 12.0, body, wide) {
            if self.y + tall > self.bottom() {
                self.turn();
            }
            self.stack(left, f32::MAX, (12.0, 400, GRAY), tall, &l);
        }
    }

    fn done(mut self) -> Vec<Value> {
        let count = self.pages.len();
        let lang = self.lang;
        let mut out = vec![];
        for (n, ops) in std::mem::take(&mut self.pages).into_iter().enumerate() {
            self.pages.push(ops);
            if count > 1 {
                self.text(W / 2.0, H - 26.0, (11.0, 400, GRAY), At::Middle, &format!("{} / {count}", n + 1));
            }
            let me_box = if n == 0 { self.me_box.take() } else { Value::Null };
            let ops = self.pages.pop();
            // `lang` tells the PDF whose letters to draw first: Japanese and Chinese share characters but not their shapes.
            out.push(json!({ "w": W as i32, "h": H as i32, "lang": lang, "ops": ops, "me_box": me_box }));
        }
        out
    }

    fn amount(&self, value: &str) -> String {
        fmt::amount(self.lang, &self.currency, value)
    }

    fn money(&self, value: &str) -> String {
        fmt::money(self.lang, &self.currency, value)
    }

    fn percent(&self, value: &str) -> String {
        self.texts.t(self.lang, "paper.percent", &[("n", fmt::number(self.lang, value))])
    }

    /// The width a column of numbers needs, between `least` and `most`.
    fn fit(&self, title: &str, cells: impl Iterator<Item = String>, least: f32, most: f32) -> f32 {
        let head = self.width((CELL, 600, ""), title);
        cells.map(|c| self.width((CELL, 400, ""), &c)).fold(head, f32::max).ceil().clamp(least, most) + 2.0 * PAD
    }

    fn document(mut self) -> Vec<Value> {
        let sheet = self.sheet;
        let kind = s(sheet, "kind");
        let invoice = kind == "invoice";
        self.head(&self.t(&format!("kind.{kind}")), &format!("# {}", s(sheet, "number")));
        let day = |k: &str| fmt::date(self.lang, &s(sheet, k));
        let mut values = vec![(self.t("col.date"), day("date"), false), (self.t(if invoice { "col.due" } else { "col.expiry" }), day("due"), false)];
        values.push((self.t(if invoice { "col.ref_invoice" } else { "col.ref_quote" }), s(sheet, "ref"), false));
        values.retain(|v| !v.1.is_empty());
        self.who(&values);
        self.lines();
        self.totals(invoice);
        self.section(&self.t("paper.note"), &s(sheet, "note"));
        if invoice {
            self.section(&self.t("paper.bank"), &s(&sheet["me"], "bank"));
        }
        self.section(&self.t("paper.conditions"), &s(sheet, "conditions"));
        self.done()
    }

    fn lines(&mut self) {
        let empty = vec![];
        let lines = self.sheet["lines"].as_array().unwrap_or(&empty);
        let items = || lines.iter().filter(|l| l["kind"] != "header");
        let qty = |l: &Value| format!("{} {}", fmt::number(self.lang, &s(l, "qty")), s(l, "unit")).trim().to_string();
        let disc = |l: &Value| match s(l, "disc") {
            d if zero(&d) => String::new(),
            d if l["disc_kind"] == "amt" => self.amount(&d),
            d => self.percent(&d),
        };
        let tax = |l: &Value| if l["tax"].is_object() { self.percent(&s(&l["tax"], "rate")) } else { String::new() };
        let rate = |l: &Value| self.amount(&s(l, "rate"));
        let amount = |l: &Value| self.amount(&s(l, "amount"));

        type Cell<'x> = Box<dyn Fn(&Value) -> String + 'x>;
        let mut numbers: Vec<(&str, f32, Cell)> = vec![("col.qty", 34.0, Box::new(qty)), ("col.rate", 66.0, Box::new(rate))];
        if items().any(|l| !disc(l).is_empty()) {
            numbers.push(("col.disc", 40.0, Box::new(disc)));
        }
        if items().any(|l| l["tax"].is_object()) {
            numbers.push(("col.tax", 34.0, Box::new(tax)));
        }
        numbers.push(("col.amount", 80.0, Box::new(amount)));

        let mut columns = vec![Column { title: "#".into(), wide: 36.0, at: At::Middle }, Column { title: self.t("paper.item"), wide: 0.0, at: At::Start }];
        for (key, least, cell) in &numbers {
            let title = self.t(key);
            let most = if *key == "col.qty" { 90.0 } else { 150.0 };
            let wide = self.fit(&title, items().map(cell), *least, most);
            columns.push(Column { title, wide, at: At::End });
        }
        columns[1].wide = (self.inner() - columns.iter().map(|c| c.wide).sum::<f32>()).max(120.0);
        let room = columns[1].wide - 2.0 * PAD;
        let whole = self.inner() - columns[0].wide - 2.0 * PAD;

        let mut rows = vec![];
        let mut n = 0;
        for l in lines {
            let plain = |weight, wide, text: &str| wrap(self.lang, weight, CELL, text, wide).into_iter().map(|t| (t, false)).collect::<Vec<_>>();
            if l["kind"] == "header" {
                rows.push(Row { cells: vec![vec![], plain(600, whole, &s(l, "name"))], title: true });
                continue;
            }
            n += 1;
            let (name, about) = (s(l, "name"), s(l, "description"));
            let mut item = if name.is_empty() { vec![] } else { plain(400, room, &name) };
            if !about.is_empty() {
                item.extend(wrap(self.lang, 400, 11.0, &about, room).into_iter().map(|t| (t, true)));
            }
            let mut cells = vec![vec![(n.to_string(), false)], item];
            cells.extend(numbers.iter().zip(&columns[2..]).map(|((_, _, cell), c)| plain(400, c.wide - 2.0 * PAD + 0.5, &cell(l))));
            rows.push(Row { cells, title: false });
        }
        drop(numbers);
        self.table(&columns, rows);
    }

    fn totals(&mut self, invoice: bool) {
        let (sheet, sum) = (self.sheet, &self.sheet["totals"]);
        let inclusive = sheet["inclusive"].as_bool().unwrap_or(false);
        let mut rows = vec![];
        let mut add = |name: String, value: String| rows.push((name, value, false, false));
        let subtotal = self.t("sums.subtotal");
        add(if inclusive { format!("{subtotal} ({})", self.t("sums.inclusive")) } else { subtotal }, self.amount(&s(sum, "subtotal")));
        let less = |v: &str| if v.starts_with('-') { v.to_string() } else { format!("-{v}") };
        if !zero(&s(sum, "discount")) {
            add(self.t("sums.discount"), self.amount(&less(&s(sum, "discount"))));
        }
        for tax in sum["taxes"].as_array().into_iter().flatten() {
            let (name, rate, amount) = (s(tax, "name"), s(tax, "rate"), s(tax, "amount"));
            if zero(&amount) && !zero(&rate) {
                continue;
            }
            let name = if name.contains(['%', '％']) { name } else { format!("{name} {}", self.percent(&rate)) };
            add(if inclusive { self.texts.t(self.lang, "paper.included", &[("tax", name)]) } else { name }, self.amount(&amount));
        }
        let adjust = s(sheet, "adjust_name");
        for (key, name) in [("shipping", String::new()), ("adjust", adjust), ("rounding", String::new())] {
            if !zero(&s(sum, key)) {
                add(if name.is_empty() { self.t(&format!("sums.{key}")) } else { name }, self.amount(&s(sum, key)));
            }
        }
        rows.push((self.t("sums.total"), self.money(&s(sum, "total")), true, true));
        if invoice && !zero(&s(sheet, "paid")) {
            rows.push((self.t("sums.paid"), self.amount(&less(&s(sheet, "paid"))), false, false));
            rows.push((self.t("sums.balance"), self.money(&s(sheet, "balance")), true, false));
        }
        self.sums(&rows);
    }

    fn statement(mut self) -> Vec<Value> {
        let sheet = self.sheet;
        let day = |k: &str| fmt::date(self.lang, &s(sheet, k));
        let span = self.texts.t(self.lang, "paper.span", &[("from", day("from")), ("to", day("to_date"))]);
        self.head(&self.t("paper.statement"), &span);
        let sums: Vec<_> = ["opening", "invoiced", "received", "written_off", "closing"]
            .into_iter()
            .filter(|k| *k != "written_off" || !zero(&s(sheet, k)))
            .map(|k| (self.t(&format!("paper.{k}")), self.money(&s(sheet, k)), k == "closing"))
            .collect();
        self.who(&sums);

        let empty = vec![];
        let entries = sheet["rows"].as_array().unwrap_or(&empty);
        let blank = |v: String| if zero(&v) { String::new() } else { self.amount(&v) };
        let mut cells = vec![[day("from"), self.t("paper.opening"), String::new(), String::new(), self.amount(&s(sheet, "opening"))]];
        for e in entries {
            let what = self.texts.t(self.lang, &format!("paper.what_{}", s(e, "what")), &[("number", s(e, "number"))]);
            cells.push([fmt::date(self.lang, &s(e, "date")), what, blank(s(e, "charge")), blank(s(e, "credit")), self.amount(&s(e, "balance"))]);
        }
        let titles = ["col.date", "paper.what", "paper.charge", "paper.credit", "paper.left"].map(|k| self.t(k));
        let fit = |i: usize, least: f32| self.fit(&titles[i], cells.iter().map(|c| c[i].clone()), least, 160.0);
        let wide = [fit(0, 60.0), 0.0, fit(2, 80.0), fit(3, 80.0), fit(4, 90.0)];
        let rest = self.inner() - wide.iter().sum::<f32>();
        let columns: Vec<Column> = titles.iter().zip(wide).enumerate().map(|(i, (title, w))| Column { title: title.clone(), wide: if i == 1 { rest } else { w }, at: if i < 2 { At::Start } else { At::End } }).collect();
        let rows = cells.into_iter().map(|c| Row {
            cells: c.iter().zip(&columns).map(|(text, col)| wrap(self.lang, 400, CELL, text, col.wide - 2.0 * PAD + 0.5).into_iter().map(|t| (t, false)).collect()).collect(),
            title: false,
        });
        let rows = rows.collect();
        self.table(&columns, rows);
        self.sums(&[(self.t("paper.closing"), self.money(&s(sheet, "closing")), true, true)]);
        self.done()
    }
}

fn line_height(line: &CellLine) -> f32 {
    if line.1 { 15.5 } else { 18.0 }
}

pub fn pages(texts: &Texts, lang: &str, sheet: &Value) -> Vec<Value> {
    let paper = Paper::new(texts, lang, sheet);
    if sheet["kind"] == "statement" { paper.statement() } else { paper.document() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn texts() -> Texts {
        Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")))
    }

    fn line(name: &str, about: &str) -> Value {
        json!({ "kind": "item", "name": name, "description": about, "qty": "3", "unit": "장", "rate": "150000", "disc": "0", "disc_kind": "pct", "tax": null, "amount": "450000" })
    }

    fn sheet(lines: Vec<Value>) -> Value {
        json!({ "kind": "invoice", "number": "INV-000009", "ref": "", "date": "2026-12-08", "due": "2026-12-23", "currency": "KRW", "inclusive": false, "void": false,
            "me": { "company": "윤슬 디자인", "bank": "가나은행 000" }, "to": { "company": "초록지붕 카페" }, "look": { "style": "basic", "color": "black" }, "lines": lines, "note": "", "conditions": "",
            "totals": { "subtotal": "450000", "discount": "0", "taxes": [], "shipping": "0", "adjust": "0", "rounding": "0", "total": "450000" }, "adjust_name": "", "paid": "0", "balance": "450000" })
    }

    fn words(page: &Value) -> Vec<(f64, String)> {
        page["ops"].as_array().unwrap().iter().filter(|o| o["t"] == "text").map(|o| (o["y"].as_f64().unwrap(), s(o, "s"))).collect()
    }

    fn all(pages: &[Value]) -> Vec<String> {
        pages.iter().flat_map(words).map(|w| w.1).collect()
    }

    #[test]
    fn only_what_is_there_is_printed() {
        let plain = all(&pages(&texts(), "ko", &sheet(vec![line("상세 페이지", "")])));
        let has = |w: &[String], t: &str| w.iter().any(|x| x == t);
        for t in ["청구서", "# INV-000009", "윤슬 디자인", "초록지붕 카페", "2026. 12. 23.", "3 장", "150,000", "소계", "450,000원", "입금 계좌", "가나은행 000"] {
            assert!(has(&plain, t), "{t}: {plain:?}");
        }
        for t in ["할인", "세금", "배송비", "받은 돈", "남은 금액", "메모", "1 / 1", "주문 번호"] {
            assert!(!has(&plain, t), "{t}");
        }

        let mut full = sheet(vec![line("상세 페이지", "")]);
        full["lines"][0]["disc"] = json!("10");
        full["lines"][0]["tax"] = json!({ "name": "부가세", "rate": "10", "parts": [] });
        full["totals"] = json!({ "subtotal": "405000", "discount": "5000", "taxes": [{ "name": "부가세", "rate": "10", "amount": "40000" }, { "name": "면세", "rate": "0", "amount": "0" }], "shipping": "3000", "adjust": "-500", "rounding": "0", "total": "442500" });
        full["adjust_name"] = json!("깎아 드림");
        full["paid"] = json!("100000");
        let w = all(&pages(&texts(), "ko", &full));
        for t in ["할인", "10%", "-5,000", "부가세 10%", "면세 0%", "배송비", "깎아 드림", "-500", "받은 돈", "-100,000", "남은 금액"] {
            assert!(has(&w, t), "{t}: {w:?}");
        }
        assert!(!has(&w, "끝수"));
        full["kind"] = json!("quote");
        full["inclusive"] = json!(true);
        let w = all(&pages(&texts(), "ko", &full));
        assert!(has(&w, "견적서") && has(&w, "유효 기한") && has(&w, "소계 (세금 포함)") && has(&w, "부가세 10% (포함)"), "{w:?}");
        assert!(!has(&w, "받은 돈") && !has(&w, "입금 계좌"));
    }

    #[test]
    fn long_papers_repeat_the_head_and_keep_the_sums_together() {
        for count in 1..45 {
            for style in ["basic", "table", "compact"] {
                let mut sheet = sheet((0..count).map(|i| line(&format!("일 {i}"), if i % 3 == 0 { "설명이 한 줄 있어요" } else { "" })).collect());
                sheet["look"]["style"] = json!(style);
                let pages = pages(&texts(), "ko", &sheet);
                let mut rows = 0;
                for (n, page) in pages.iter().enumerate() {
                    let words = words(page);
                    let items = words.iter().filter(|w| w.1.starts_with("일 ")).count();
                    rows += items;
                    assert_eq!(words.iter().any(|w| w.1 == "품목과 설명"), items > 0 || n == 0, "{count} {style}");
                    let number = format!("{} / {}", n + 1, pages.len());
                    assert_eq!(words.iter().any(|w| w.1 == number), pages.len() > 1);
                    assert!(words.iter().all(|w| w.0 < f64::from(H) - 36.0 || w.1 == number), "{count} {style}");
                    let sum = |t: &str| words.iter().any(|w| w.1 == t);
                    assert_eq!(sum("소계"), sum("합계"));
                }
                assert_eq!(rows, count);
            }
        }
    }

    #[test]
    fn a_text_longer_than_a_page_goes_on() {
        let long = (0..900).map(|i| format!("낱말{i}")).collect::<Vec<_>>().join(" ");
        let pages = pages(&texts(), "ko", &sheet(vec![line("앞", ""), line("긴 것", &long), line("뒤", "")]));
        let text = all(&pages).join(" ");
        assert!(pages.len() > 1 && text.contains("낱말0 ") && text.contains("낱말899") && text.contains("뒤"));
        assert_eq!((0..900).filter(|i| text.split(' ').any(|w| w == format!("낱말{i}"))).count(), 900);
    }

    #[test]
    fn lines_break_where_the_language_allows() {
        let korean = wrap("ko", 400, 12.0, "서울 마포구 연남로", 70.0);
        assert!(korean.len() > 1 && korean.iter().all(|l| ["서울", "마포구", "연남로", "서울 마포구", "마포구 연남로"].contains(&l.as_str())), "{korean:?}");
        let japanese = wrap("ja", 400, 12.0, "納品後の修正は、二回までです。それ以降は別途です。", 62.0);
        assert!(japanese.len() > 2 && japanese.iter().all(|l| !l.starts_with(['、', '。'])), "{japanese:?}");
        assert_eq!(wrap("en", 400, 12.0, "one\n\ntwo", 500.0), ["one", "", "two"]);
        assert!(wrap("en", 400, 12.0, &"x".repeat(80), 60.0).len() > 4);
    }

    #[test]
    fn a_place_for_my_own_details_and_the_void_word() {
        let mut empty = sheet(vec![line("일", "")]);
        assert_eq!(pages(&texts(), "ko", &empty)[0]["me_box"], Value::Null);
        empty["me"] = json!({});
        empty["void"] = json!(true);
        let page = pages(&texts(), "ko", &empty).swap_remove(0);
        assert_eq!((&page["me_box"]["x"], &page["lang"]), (&json!(54.0), &json!("ko")));
        assert_eq!((&page["ops"][0]["s"], &page["ops"][0]["rot"]), (&json!("무효"), &json!(-30)));
    }

    #[test]
    fn a_statement_shows_the_running_balance() {
        let sheet = json!({ "kind": "statement", "me": { "company": "윤슬 디자인" }, "to": { "company": "초록지붕 카페" }, "look": {}, "currency": "KRW", "from": "2026-12-01", "to_date": "2026-12-31",
            "opening": "300000", "invoiced": "1835500", "received": "1000000", "closing": "1135500",
            "rows": [{ "date": "2026-12-08", "what": "invoice", "number": "INV-9", "charge": "1835500", "credit": "0", "balance": "2135500" }, { "date": "2026-12-10", "what": "payment", "number": "INV-9", "charge": "0", "credit": "1000000", "balance": "1135500" }] });
        let w = all(&pages(&texts(), "ko", &sheet));
        for t in ["거래 명세", "2026. 12. 1. - 2026. 12. 31.", "이월 금액", "청구서 INV-9", "2,135,500", "1,000,000", "1,135,500원"] {
            assert!(w.iter().any(|x| x == t), "{t}: {w:?}");
        }
    }
}
