//! A paper as data, written once and given as HTML or as CSV. Every text is escaped on its way out.
use crate::format;

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Text(String),
    /// A number and how many digits it is shown with.
    Num(f64, usize),
    Percent(f64),
    /// With the sign of its currency.
    Money(f64, &'static str),
    /// Not known, or it does not apply.
    None,
}

impl Cell {
    pub fn some(x: Option<f64>, digits: usize) -> Cell {
        x.map_or(Cell::None, |x| Cell::Num(x, digits))
    }
}

pub fn text(s: impl Into<String>) -> Cell {
    Cell::Text(s.into())
}

#[derive(Debug, Clone)]
pub struct Line {
    pub cells: Vec<Cell>,
    pub sum: bool,
}

pub enum Part {
    /// `strong`, then the rest of the line.
    Lead(String, String),
    Head(String),
    Say(String),
    Dim(String),
    Table { head: Vec<String>, rows: Vec<Line> },
    /// What is to be paid: label, how it was worked out, amount.
    Due { label: String, how: String, amount: Cell },
}

#[derive(Default)]
pub struct Doc {
    pub lang: String,
    pub title: String,
    pub number: String,
    /// Label, name and a line below.
    pub who: Vec<(String, String, String)>,
    pub parts: Vec<Part>,
    /// The last one stands out.
    pub foot: Vec<String>,
}

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if c.is_control() && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

/// A text a spreadsheet must not take for a formula.
pub fn quiet(s: &str) -> String {
    if s.starts_with(['=', '+', '-', '@', '\'', '\t', '\r']) { format!("'{s}") } else { s.to_string() }
}

/// Takes the mark of `quiet` off again.
pub fn unquiet(s: &str) -> &str {
    s.strip_prefix('\'').filter(|r| r.starts_with(['=', '+', '-', '@', '\'', '\t', '\r'])).unwrap_or(s)
}

pub fn csv_line(cells: &[String]) -> String {
    let one = |c: &String| if c.contains([',', '"', '\n', '\r', ';', '\t']) || c != c.trim() { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.clone() };
    cells.iter().map(one).collect::<Vec<_>>().join(",") + "\r\n"
}

impl Doc {
    fn cell(&self, c: &Cell) -> String {
        match c {
            Cell::Text(s) => escape(s),
            Cell::Num(x, d) => format::num(&self.lang, *x, *d),
            Cell::Percent(x) => format!("{}%", format::short(&self.lang, *x, 2)),
            Cell::Money(x, sign) => format::money(&self.lang, *x, sign),
            Cell::None => "–".into(),
        }
    }

    pub fn html(&self) -> String {
        let mut o = format!("<article class=\"paper\" lang=\"{}\"><header class=\"head\"><h1>{}</h1>", escape(&self.lang), escape(&self.title));
        if !self.number.is_empty() {
            o += &format!("<p class=\"n dim\">{}</p>", escape(&self.number));
        }
        o += "</header>";
        if !self.who.is_empty() {
            o += "<div class=\"who\">";
            for (label, name, more) in &self.who {
                o += &format!("<div><span class=\"dim\">{}</span><b>{}</b>", escape(label), escape(name));
                if !more.is_empty() {
                    o += &format!("<span class=\"dim\">{}</span>", escape(more));
                }
                o += "</div>";
            }
            o += "</div>";
        }
        for p in &self.parts {
            match p {
                Part::Lead(strong, rest) => o += &format!("<p><b>{}</b> {}</p>", escape(strong), escape(rest)),
                Part::Head(t) => o += &format!("<h2>{}</h2>", escape(t)),
                Part::Say(t) => t.split('\n').filter(|l| !l.trim().is_empty()).for_each(|l| o += &format!("<p>{}</p>", escape(l))),
                Part::Dim(t) => o += &format!("<p class=\"dim\">{}</p>", escape(t)),
                Part::Table { head, rows } => o += &self.table(head, rows),
                Part::Due { label, how, amount } => {
                    o += &format!("<div class=\"due\"><p>{}<span class=\"dim\">{}</span></p><b class=\"n\">{}</b></div>", escape(label), escape(how), self.cell(amount));
                }
            }
        }
        o += "<footer class=\"foot\">";
        for (n, t) in self.foot.iter().enumerate() {
            let t = escape(t);
            o += &if n + 1 == self.foot.len() { format!("<p><b>{t}</b></p>") } else { format!("<p>{t}</p>") };
        }
        o + "</footer></article>"
    }

    fn table(&self, head: &[String], rows: &[Line]) -> String {
        // A column is one of numbers when nothing in it is a text.
        let wide = head.len().max(rows.iter().map(|r| r.cells.len()).max().unwrap_or(0));
        let numeric: Vec<bool> = (0..wide).map(|c| !rows.is_empty() && rows.iter().all(|r| !matches!(r.cells.get(c), Some(Cell::Text(t)) if !t.is_empty()))).collect();
        let class = |c: usize| if numeric.get(c) == Some(&true) { " class=\"n\"" } else { "" };
        let mut o = String::from("<table>");
        if !head.is_empty() {
            o += "<thead><tr>";
            for (c, t) in head.iter().enumerate() {
                o += &format!("<th scope=\"col\"{}>{}</th>", class(c), escape(t));
            }
            o += "</tr></thead>";
        }
        o += "<tbody>";
        for r in rows {
            o += if r.sum { "<tr class=\"sum\">" } else { "<tr>" };
            for (c, x) in r.cells.iter().enumerate() {
                o += &format!("<td{}>{}</td>", class(c), self.cell(x));
            }
            o += "</tr>";
        }
        o + "</tbody></table>"
    }

    /// The same content, its numbers with a point and without marks for the thousands.
    pub fn csv(&self) -> String {
        let plain = |c: &Cell| match c {
            Cell::Text(s) => quiet(s),
            Cell::Num(x, d) => {
                let t = format!("{:.d$}", format::nudged(*x));
                if t.trim_start_matches(['-', '0', '.']).is_empty() { t.trim_start_matches('-').into() } else { t }
            }
            Cell::Percent(x) => format!("{}", (x * 100.0).round() / 100.0),
            Cell::Money(x, _) => format!("{:.2}", format::nudged(*x)),
            Cell::None => String::new(),
        };
        let mut o = String::from("\u{feff}");
        let mut line = |cells: &[String]| o += &csv_line(cells);
        let q = |s: &String| quiet(s);
        line(&[q(&self.title), q(&self.number)]);
        for (label, name, more) in &self.who {
            line(&[q(label), q(name), q(more)]);
        }
        for p in &self.parts {
            match p {
                Part::Lead(a, b) => line(&[q(a), q(b)]),
                Part::Head(t) => {
                    line(&[]);
                    line(&[q(t)]);
                }
                Part::Say(t) | Part::Dim(t) => line(&[q(t)]),
                Part::Table { head, rows } => {
                    if !head.is_empty() {
                        line(&head.iter().map(q).collect::<Vec<_>>());
                    }
                    rows.iter().for_each(|r| line(&r.cells.iter().map(plain).collect::<Vec<_>>()));
                }
                Part::Due { label, how, amount } => {
                    let sign = if let Cell::Money(_, s) = amount { if *s == "£" { "GBP" } else { "EUR" } } else { "" };
                    line(&[]);
                    line(&[q(label), q(how), plain(amount), sign.into()]);
                }
            }
        }
        line(&[]);
        self.foot.iter().for_each(|t| line(&[q(t)]));
        o
    }

    /// As plain lines for the model, the numbers the way the reader sees them.
    pub fn said(&self) -> String {
        let cell = |c: &Cell| if let Cell::Text(t) = c { t.clone() } else { self.cell(c) };
        let line = |r: &Line| r.cells.iter().map(cell).collect::<Vec<_>>().join(" | ");
        let part = |p: &Part| match p {
            Part::Lead(a, b) => format!("{a}. {b}"),
            Part::Head(t) | Part::Say(t) | Part::Dim(t) => t.clone(),
            Part::Table { head, rows } => std::iter::once(head.join(" | ")).chain(rows.iter().map(line)).collect::<Vec<_>>().join("\n"),
            Part::Due { label, how, amount } => format!("{label}: {}. {how}", cell(amount)),
        };
        self.who.iter().map(|(label, name, more)| format!("{label}: {name}. {more}")).chain(self.parts.iter().map(part)).collect::<Vec<_>>().join("\n")
    }

    /// One file that needs nothing from outside and prints on A4.
    pub fn file(&self) -> String {
        format!(
            "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n<title>{}</title>\n<style>\n@page {{ size: A4; margin: 16mm 14mm; }}\nbody {{ margin: 0; background: #fff; }}\n{}</style>\n</head>\n<body>\n{}\n</body>\n</html>\n",
            escape(&self.lang),
            escape(format!("{} {}", self.title, self.number).trim()),
            include_str!("../ui/paper.css"),
            self.html()
        )
    }
}
