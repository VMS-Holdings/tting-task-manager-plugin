//! What leaves the plugin: the bundle of a project as a PDF or a workbook, and the list of requests.
use crate::book::{Book, Card, File, Split};
use crate::paint::{HEAD, INK, LINE, Paper, QUIET, lead};
use crate::sheet::{self, Cell, text};
use crate::{cards, dates, files, money, pictures, projects, requests};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env};
use std::fs;

/// Card uses of one PDF.
const MANY: usize = 50;
const WIDE: f32 = 595.28;
const HIGH: f32 = 841.89;
const SIDE: f32 = 38.0;
const END: f32 = HIGH - 46.0;
const BODY: f32 = 8.5;
const IN: f32 = 4.0;
/// Pixels on the longer side of a proof in a PDF.
const SHARP: u32 = 1400;

struct Bundle<'a> {
    env: &'a Env,
    book: &'a Book,
    name: String,
    number: String,
    period: String,
    lines: Vec<(&'a Card, &'a Split)>,
}

impl<'a> Bundle<'a> {
    fn new(env: &'a Env, book: &'a Book, args: &Value) -> Out<Self> {
        let id = args["project"].as_i64().unwrap_or(0);
        let project = book.project(Some(id));
        if id != 0 && project.is_none() {
            return Err(user("error.gone"));
        }
        // On paper the oldest comes first.
        let mut lines = projects::lines(book, id, args);
        lines.retain(|(_, l)| l.state != "excluded");
        lines.reverse();
        let (Some(first), Some(last)) = (lines.first(), lines.last()) else {
            return Err(user("error.no_lines"));
        };
        let day =
            |key: &str, or: &str| dates::day(&s(args, key)).map_or(or.to_string(), dates::iso);
        let period = format!("{}~{}", day("from", &first.0.day), day("to", &last.0.day));
        Ok(Bundle {
            env,
            book,
            name: project.map_or_else(
                || env.texts.t(&env.lang, "projects.none", &[]),
                |p| p.name.clone(),
            ),
            number: project.map(|p| p.number.clone()).unwrap_or_default(),
            period,
            lines,
        })
    }

    fn t(&self, key: &str) -> String {
        self.with(key, &[])
    }

    fn with(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }

    fn money(&self, n: i64, currency: &str) -> String {
        money::show(n, currency, &self.env.lang)
    }

    fn state(&self, card: &Card, line: &Split) -> String {
        self.t(&format!(
            "state.{}",
            if line.state == "settled" {
                "done"
            } else {
                card.state
            }
        ))
    }

    fn reasons(&self, card: &Card) -> String {
        card.whys
            .iter()
            .filter(|w| !matches!(w.code, "asked" | "answered"))
            .map(|w| requests::say(self.env, &w.json(), &card.currency))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn files(&self, card: &Card) -> Vec<&'a File> {
        let book = self.book;
        card.files
            .iter()
            .filter_map(|f| book.files.get(f))
            .collect()
    }

    fn numbers(&self, card: &Card) -> String {
        self.files(card)
            .iter()
            .filter(|f| !f.doc_number.is_empty())
            .map(|f| format!("{} {}", self.t(&format!("proof.{}", f.kind)), f.doc_number))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn proofs(&self, card: &Card) -> String {
        cards::proofs(self.book, card)
            .iter()
            .filter(|p| p["have"] == true)
            .map(|p| self.t(&format!("proof.{}", s(p, "kind"))))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The name of a file, before its ending. A `/` in a project's name is no folder.
    fn file_name(&self, end: &str) -> String {
        let (from, to) = self.period.split_once('~').unwrap_or_default();
        let short: String = self.name.chars().take(60).collect();
        let name = self.with(
            "out.project_file",
            &[("project", short), ("from", from.into()), ("to", to.into())],
        );
        format!("{}{end}", name.replace(['/', '\\'], "-"))
    }

    fn sums(&self) -> Vec<(String, i64, i64)> {
        projects::sums(&self.lines)
            .iter()
            .map(|s| {
                (
                    s["currency"].as_str().unwrap_or_default().to_string(),
                    s["amount"].as_i64().unwrap_or(0),
                    s["settled"].as_i64().unwrap_or(0),
                )
            })
            .collect()
    }

    /// The card uses in the order of the table, each with its number.
    fn uses(&self) -> Vec<&'a Card> {
        let mut out: Vec<&Card> = vec![];
        for (card, _) in &self.lines {
            if out.last().is_none_or(|l| l.id != card.id) {
                out.push(card);
            }
        }
        out
    }
}

pub fn project(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let book = Book::read(&app.db()?)?;
    let bundle = Bundle::new(&env, &book, args)?;
    let made = match s(args, "kind").as_str() {
        "xlsx" => vec![files::hand_out(
            &env,
            &bundle.file_name(".xlsx"),
            &workbook(&bundle)?,
        )?],
        "pdf" => papers(&bundle)?,
        _ => return Err(user("error.failed")),
    };
    Ok(json!({ "files": made }))
}

fn workbook(b: &Bundle) -> Out<Vec<u8>> {
    let mut above = vec![
        vec![text(b.t("out.project")), text(&b.name)],
        vec![text(b.t("out.number")), text(&b.number)],
        vec![text(b.t("out.period")), text(&b.period)],
        vec![text(b.t("out.made")), text(dates::iso(dates::today()))],
    ];
    above.push(vec![text(b.t("out.count")), Cell::Count(b.uses().len())]);
    for (currency, all, settled) in b.sums() {
        above.push(vec![
            text(b.t("out.sum")),
            Cell::Money(all, currency.clone()),
            text(&currency),
        ]);
        above.push(vec![
            text(b.t("out.settled")),
            Cell::Money(settled, currency.clone()),
            text(&currency),
        ]);
    }
    let short = projects::short(&b.lines).len();
    if short > 0 {
        above.push(vec![text(b.with("out.short", &[("n", short.to_string())]))]);
    }
    let heads = [
        ("out.no", 14),
        ("field.day", 14),
        ("field.time", 8),
        ("field.shop", 22),
        ("field.card", 14),
        ("field.approval", 14),
        ("field.purpose", 14),
        ("field.note", 30),
        ("field.user", 12),
        ("field.money", 14),
        ("field.supply", 14),
        ("field.vat", 12),
        ("field.claim", 14),
        ("field.currency", 8),
        ("field.proofs", 18),
        ("doc.number", 22),
        ("out.state", 12),
        ("out.reasons", 40),
    ];
    let heads: Vec<(String, u16)> = heads.iter().map(|(k, w)| (b.t(k), *w)).collect();
    let uses = b.uses();
    let rows: Vec<Vec<Cell>> = b
        .lines
        .iter()
        .map(|(c, l)| {
            let no = uses.iter().position(|u| u.id == c.id).map_or(0, |n| n + 1);
            let money = |n: Option<i64>| n.map_or(text(""), |n| Cell::Money(n, c.currency.clone()));
            let purpose = b
                .book
                .purpose(l.purpose)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            let mut row = vec![
                Cell::Count(no),
                text(&c.day),
                text(c.time.clone().unwrap_or_default()),
                text(&c.shop),
                text(cards::card_name(c)),
                text(&c.approval),
                text(purpose),
                text(&l.note),
                text(&l.user),
            ];
            row.extend([
                money(Some(l.amount)),
                money(l.supply),
                money(l.vat),
                money(Some(l.claimed())),
                text(&c.currency),
                text(b.proofs(c)),
                text(b.numbers(c)),
                text(b.state(c, l)),
                text(if projects::is_short(c, l) {
                    b.reasons(c)
                } else {
                    String::new()
                }),
            ]);
            row
        })
        .collect();
    sheet::book(&b.name, &above, &heads, &rows)
}

/// One file for each 50 card uses.
fn papers(b: &Bundle) -> Out<Vec<String>> {
    let uses = b.uses();
    let parts: Vec<&[&Card]> = uses.chunks(MANY).collect();
    let mut out = vec![];
    for (n, part) in parts.iter().enumerate() {
        let (of, end) = if parts.len() > 1 {
            (
                format!(" {}/{}", n + 1, parts.len()),
                format!(" {}-{}.pdf", n + 1, parts.len()),
            )
        } else {
            (String::new(), ".pdf".to_string())
        };
        out.push(files::hand_out(
            b.env,
            &b.file_name(&end),
            &paper(b, part, n * MANY, &of)?,
        )?);
    }
    Ok(out)
}

struct Page<'a> {
    b: &'a Bundle<'a>,
    p: Paper,
    y: f32,
}

impl Page<'_> {
    fn next(&mut self) {
        self.p.page();
        self.y = SIDE;
    }

    fn room(&mut self, high: f32) -> bool {
        let full = self.y + high > END;
        if full {
            self.next();
        }
        full
    }

    fn block(
        &mut self,
        x: f32,
        wide: f32,
        said: &str,
        size: f32,
        bold: bool,
        color: crate::paint::Color,
    ) {
        for line in self.p.wrap(said, size, bold, wide) {
            self.room(lead(size));
            self.p.text(x, self.y, &line, size, bold, color);
            self.y += lead(size);
        }
    }

    /// The first page: what the bundle is and what it comes to. `of` tells which part of several this is.
    fn cover(&mut self, of: &str) {
        let b = self.b;
        let wide = WIDE - 2.0 * SIDE;
        self.block(SIDE, wide, &format!("{}{of}", b.name), 18.0, true, INK);
        self.y += 10.0;
        let mut facts = vec![
            (b.t("out.project"), b.name.clone()),
            (b.t("out.number"), b.number.clone()),
            (b.t("out.period"), b.period.clone()),
            (b.t("out.made"), dates::iso(dates::today())),
            (b.t("out.count"), b.uses().len().to_string()),
        ];
        facts.retain(|(_, v)| !v.is_empty());
        for (currency, all, settled) in b.sums() {
            facts.push((b.t("out.sum"), b.money(all, &currency)));
            facts.push((b.t("out.settled"), b.money(settled, &currency)));
        }
        let label = facts
            .iter()
            .map(|(l, _)| self.p.wide(l, 10.0, false))
            .fold(60.0, f32::max)
            .min(170.0)
            + 18.0;
        for (name, v) in facts {
            let y = self.y;
            self.block(SIDE, label - 12.0, &name, 10.0, false, QUIET);
            let below = std::mem::replace(&mut self.y, y);
            self.block(SIDE + label, wide - label, &v, 10.0, true, INK);
            self.y = self.y.max(below) + 4.0;
        }
        let short = projects::short(&b.lines);
        if short.is_empty() {
            return;
        }
        self.y += 14.0;
        self.block(
            SIDE,
            wide,
            &b.with("out.short", &[("n", short.len().to_string())]),
            11.0,
            true,
            INK,
        );
        self.y += 3.0;
        for card in short.iter().rev() {
            let said = format!("{}  {}  {}", card.day, card.shop, b.reasons(card));
            self.block(SIDE, wide, &said, 9.0, false, INK);
        }
    }

    /// Room for the widest of these in a cell.
    fn widest(&self, all: impl Iterator<Item = String>) -> f32 {
        all.map(|t| self.p.wide(&t, BODY, false))
            .fold(0.0, f32::max)
            + 2.0 * IN
            + 0.5
    }

    fn table(&mut self, uses: &[&Card], from: usize) {
        let b = self.b;
        self.next();
        let mut widths = [26.0, 54.0, 92.0, 58.0, 62.0, 100.0, 78.0, 49.2];
        // A day or an amount is never broken in two: how wide they are depends on the font. The shop and the note give way.
        let money = b.lines.iter().map(|(c, l)| b.money(l.amount, &c.currency));
        let (day, amount) = (
            self.widest(b.lines.iter().map(|(c, _)| c.day.clone())),
            self.widest(money),
        );
        for (n, need) in [(1, day), (6, amount)] {
            let more = (need - widths[n]).clamp(0.0, 50.0);
            widths[n] += more;
            widths[2] -= more / 2.0;
            widths[5] -= more / 2.0;
        }
        let heads = [
            "out.no",
            "field.day",
            "field.shop",
            "field.card",
            "field.purpose",
            "field.note",
            "field.money",
            "out.state",
        ]
        .map(|k| b.t(k));
        self.row(&widths, &heads, true);
        for (n, card) in uses.iter().enumerate() {
            for (_, line) in b.lines.iter().filter(|(c, _)| c.id == card.id) {
                let part = if line.amount == card.left {
                    String::new()
                } else {
                    format!(
                        "\n{}",
                        b.with(
                            "projects.part",
                            &[
                                ("all", b.money(card.left, &card.currency)),
                                ("part", b.money(line.amount, &card.currency))
                            ]
                        )
                    )
                };
                let about = [line.note.clone(), b.numbers(card)]
                    .into_iter()
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                let day = [Some(card.day.clone()), card.time.clone()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join("\n");
                let purpose = b
                    .book
                    .purpose(line.purpose)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                let cells = [
                    (from + n + 1).to_string(),
                    day,
                    card.shop.clone(),
                    cards::card_name(card),
                    purpose,
                    about,
                    format!("{}{part}", b.money(line.amount, &card.currency)),
                    b.state(card, line),
                ];
                self.row(&widths, &cells, false);
            }
        }
    }

    fn row(&mut self, widths: &[f32; 8], cells: &[String; 8], head: bool) {
        let lines: Vec<Vec<String>> = cells
            .iter()
            .zip(widths)
            .map(|(c, w)| self.p.wrap(c, BODY, head, w - 2.0 * IN))
            .collect();
        let high = lines.iter().map(Vec::len).max().unwrap_or(1) as f32 * lead(BODY) + 2.0 * IN;
        if !head && self.room(high) {
            let heads = [
                "out.no",
                "field.day",
                "field.shop",
                "field.card",
                "field.purpose",
                "field.note",
                "field.money",
                "out.state",
            ]
            .map(|k| self.b.t(k));
            self.row(widths, &heads, true);
        }
        if head {
            self.p.fill(SIDE, self.y, WIDE - 2.0 * SIDE, high, HEAD);
        }
        let mut x = SIDE;
        for (n, (cell, w)) in lines.iter().zip(widths).enumerate() {
            for (at, line) in cell.iter().enumerate() {
                let y = self.y + IN + at as f32 * lead(BODY);
                if n == 6 {
                    self.p.text_right(
                        x + w - IN,
                        y,
                        line,
                        BODY,
                        head,
                        if at > 0 && !head { QUIET } else { INK },
                    );
                } else {
                    self.p.text(x + IN, y, line, BODY, head, INK);
                }
            }
            x += w;
        }
        self.y += high;
        self.p
            .fill(SIDE, self.y - 0.5, WIDE - 2.0 * SIDE, 0.5, LINE);
    }

    /// The proofs under the numbers of the table: receipts two on a page, documents each on its own. One that belongs to several
    /// uses is there once, with all their numbers.
    fn proofs(&mut self, uses: &[&Card], from: usize) {
        let mut seen: Vec<(&File, Vec<usize>)> = vec![];
        for (n, card) in uses.iter().enumerate() {
            for f in self.b.files(card).into_iter().filter(|f| f.path.is_some()) {
                match seen.iter_mut().find(|(s, _)| s.id == f.id) {
                    Some((_, nos)) => nos.push(from + n + 1),
                    None => seen.push((f, vec![from + n + 1])),
                }
            }
        }
        let half = (END - SIDE) / 2.0;
        let mut upper = true;
        for (f, nos) in seen {
            let no = nos
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let title = format!(
                "{} · {}",
                self.b.with("out.proof_title", &[("no", no)]),
                self.b.t(&format!("proof.{}", f.kind))
            );
            let whole = matches!(f.kind.as_str(), "decision" | "approval");
            let bytes = f
                .path
                .as_ref()
                .and_then(|p| fs::read(self.b.env.data.join(p)).ok())
                .unwrap_or_default();
            let drawn: Vec<Vec<u8>> = (0..f.pages as usize)
                .filter_map(|n| pictures::jpeg(bytes.clone(), n, SHARP, f.turn))
                .collect();
            let missing = drawn.is_empty().then(Vec::new);
            for picture in drawn.into_iter().chain(missing) {
                if whole || upper {
                    self.next();
                }
                let y = if whole || upper { SIDE } else { SIDE + half };
                let high = if whole { 2.0 * half } else { half - 12.0 };
                let mut below = y;
                for line in self
                    .p
                    .wrap(&title, 10.0, true, WIDE - 2.0 * SIDE)
                    .into_iter()
                    .take(3)
                {
                    self.p.text(SIDE, below, &line, 10.0, true, INK);
                    below += lead(10.0);
                }
                below += 4.0;
                if picture.is_empty()
                    || !self
                        .p
                        .picture(picture, SIDE, below, WIDE - 2.0 * SIDE, y + high - below)
                {
                    for line in self.p.wrap(
                        &self.b.with("out.no_picture", &[("name", f.name.clone())]),
                        10.0,
                        false,
                        WIDE - 2.0 * SIDE,
                    ) {
                        self.p.text(SIDE, below, &line, 10.0, false, QUIET);
                        below += lead(10.0);
                    }
                }
                upper = whole || !upper;
            }
        }
    }
}

fn paper(b: &Bundle, uses: &[&Card], from: usize, of: &str) -> Out<Vec<u8>> {
    let failed = || user("error.failed");
    let p = Paper::new(&b.env.lang, WIDE, HIGH).ok_or_else(|| user("error.font"))?;
    let mut page = Page { b, p, y: SIDE };
    page.cover(of);
    page.table(uses, from);
    page.proofs(uses, from);
    page.p.feet(HIGH - 24.0, |n, all| {
        b.with(
            "out.page",
            &[("n", n.to_string()), ("all", all.to_string())],
        )
    });
    // Proof with question marks for letters is worse than none.
    if page.p.lacks_letters() {
        return Err(user("error.font"));
    }
    page.p
        .print(&format!("{}{of}", b.name), &b.env.lang)
        .ok_or_else(failed)
}

/// A cell of a copied table. A spreadsheet would run what begins like a formula.
fn copied(cell: &str) -> String {
    let flat = cell.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.starts_with(['=', '+', '-', '@']) {
        format!("'{flat}")
    } else {
        flat
    }
}

pub fn requests(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let book = Book::read(&app.db()?)?;
    let state = s(args, "state");
    let all: Vec<_> = book
        .requests
        .iter()
        .filter(|r| state.is_empty() || r.state == state)
        .filter_map(|r| Some((r, book.card(r.card)?)))
        .collect();
    if all.is_empty() {
        return Err(user("error.no_lines"));
    }
    let t = |key: &str| env.texts.t(&env.lang, key, &[]);
    let heads: Vec<(String, u16)> = [
        ("out.who", 14),
        ("field.day", 12),
        ("field.shop", 22),
        ("field.amount", 14),
        ("field.currency", 8),
        ("out.reasons", 36),
        ("out.due", 12),
        ("out.text", 50),
        ("out.answer", 40),
        ("out.state", 12),
    ]
    .iter()
    .map(|(k, w)| (t(k), *w))
    .collect();
    let (mut rows, mut plain) = (
        vec![],
        vec![
            heads
                .iter()
                .map(|h| h.0.clone())
                .collect::<Vec<_>>()
                .join("\t"),
        ],
    );
    for (r, card) in all {
        let why = r
            .reasons
            .iter()
            .map(|w| requests::say(&env, w, &card.currency))
            .collect::<Vec<_>>()
            .join(", ");
        let state = t(&format!("requests.{}", r.state));
        plain.push(
            [
                copied(&r.who),
                card.day.clone(),
                copied(&card.shop),
                money::plain(card.amount, &card.currency).to_string(),
                card.currency.clone(),
                copied(&why),
                r.due.clone(),
                copied(&r.text),
                copied(&r.answer),
                state.clone(),
            ]
            .join("\t"),
        );
        rows.push(vec![
            text(&r.who),
            text(&card.day),
            text(&card.shop),
            Cell::Money(card.amount, card.currency.clone()),
            text(&card.currency),
            text(why),
            text(&r.due),
            text(&r.text),
            text(&r.answer),
            text(state),
        ]);
    }
    let name = env.texts.t(
        &env.lang,
        "out.requests_file",
        &[("day", dates::iso(dates::today()))],
    );
    let file = files::hand_out(
        &env,
        &format!("{}.xlsx", name.replace(['/', '\\'], "-")),
        &sheet::book(&name, &[], &heads, &rows)?,
    )?;
    Ok(json!({ "files": [file], "text": plain.join("\n") }))
}
