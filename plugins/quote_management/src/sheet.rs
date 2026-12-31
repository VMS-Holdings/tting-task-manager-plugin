//! Lists, reports and statements as CSV and XLSX. A list can be read back with `import`: it has the same columns.
use crate::paper::{self, plain};
use crate::table::{self, Cell};
use crate::{dates, docs, files, money, pays, people, recurring, report};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, Row};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};
use std::collections::HashMap;

pub use crate::import::{check as import_check, guess as import_guess, open as import_open, run as import_run, template as import_template};

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

type Table = (Vec<String>, Vec<Vec<Cell>>);

/// Texts of the person's language, and amounts in the company's currency.
struct Shown<'a> {
    app: &'a App,
    digits: u32,
}

impl Shown<'_> {
    fn col(&self, key: &str) -> String {
        self.app.t(&format!("col.{key}"), &[])
    }

    fn state(&self, state: &str) -> Cell {
        if state.is_empty() { Cell::Empty } else { Cell::text(self.app.t(&format!("st.{state}"), &[])) }
    }

    fn amount(&self, n: i64) -> Cell {
        Cell::Amount(money::fixed(n, self.digits))
    }

    fn json_amount(&self, v: &Value) -> Cell {
        v.as_i64().map_or(Cell::Empty, |n| self.amount(n))
    }
}

/// Every row of a list method, asked for one page after the other.
fn whole(app: &App, method: fn(&App, &Value) -> Rpc, given: &Value) -> Out<Vec<Value>> {
    let mut a = if given.is_object() { given.clone() } else { json!({}) };
    let mut out: Vec<Value> = vec![];
    a["limit"] = json!(100);
    loop {
        a["offset"] = json!(out.len());
        let page = method(app, &a)?;
        let rows = list(&page["rows"]);
        out.extend_from_slice(rows);
        if page["more"] != true || rows.is_empty() {
            return Ok(out);
        }
    }
}

/// What to ask the list for: everything, a time, or what the screen shows.
fn asked(a: &Value, kind: Option<&str>) -> Value {
    let mut out = match a["scope"].as_str() {
        Some("view") if a["list"].is_object() => a["list"].clone(),
        Some("range") => json!({ "filter": { "from": a["from"], "to": a["to"] }, "sort": "date", "desc": true }),
        _ => json!({ "hidden": true }),
    };
    if let Some(kind) = kind {
        out["kind"] = json!(kind);
    }
    out
}

fn ids(rows: &[Value]) -> String {
    rows.iter().filter_map(|r| r["id"].as_i64()).map(|n| n.to_string()).collect::<Vec<_>>().join(",")
}

struct Line {
    part: bool,
    name: String,
    detail: String,
    qty: i64,
    unit: String,
    price: i64,
    by_amount: bool,
    off: i64,
    tax: String,
    rate: Option<i64>,
    amount: i64,
}

fn line(r: &Row) -> plugin_kit::rusqlite::Result<(i64, Line)> {
    Ok((r.get(0)?, Line { part: r.get(1)?, name: r.get(2)?, detail: r.get(3)?, qty: r.get(4)?, unit: r.get(5)?, price: r.get(6)?, by_amount: r.get::<_, String>(7)? == "amount", off: r.get(8)?, tax: r.get(9)?, rate: r.get(10)?, amount: r.get(11)? }))
}

fn lines_of(c: &Connection, ids: &str) -> Out<HashMap<i64, Vec<Line>>> {
    let mut out: HashMap<i64, Vec<Line>> = HashMap::new();
    let sql = format!("SELECT doc_id, part, name, detail, qty, unit, price, discount_kind, discount, tax_name, tax_rate, amount FROM doc_lines WHERE doc_id IN ({ids}) ORDER BY doc_id, pos");
    for (doc, l) in db::all(c, &sql, [], line)? {
        out.entry(doc).or_default().push(l);
    }
    Ok(out)
}

/// The texts of a document that its row in the list does not have.
fn texts_of(c: &Connection, ids: &str) -> Out<HashMap<i64, [String; 4]>> {
    let sql = format!("SELECT d.id, d.terms, coalesce(p.name, ''), d.notes, d.terms_text FROM docs d LEFT JOIN staff p ON p.id = d.staff_id WHERE d.id IN ({ids})");
    Ok(db::all(c, &sql, [], |r| Ok((r.get(0)?, [r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?])))?.into_iter().collect())
}

/// One row for each line. What belongs to the document stands in all of them, its sums only in the first, so that a column adds up.
fn documents(show: &Shown, settings: &Value, kind: &str, a: &Value) -> Out<Table> {
    let app = show.app;
    let found = whole(app, docs::list, &asked(a, Some(kind)))?;
    let c = app.db()?;
    let own: Vec<String> = list(&settings["fields"][kind]).iter().map(|f| s(f, "name")).collect();
    let invoice = kind == "invoice";
    let mut head: Vec<String> = ["number", "date"].map(|k| show.col(k)).into();
    match kind {
        "quote" => head.push(show.col("expires")),
        "invoice" => head.extend(["due", "terms", "order_no"].map(|k| show.col(k))),
        _ => {}
    }
    head.extend(["customer", "ref", "staff", "status", "item", "detail", "qty", "unit", "price", "discount", "tax", "amount", "total"].map(|k| show.col(k)));
    head.extend(invoice.then(|| show.col("left")));
    head.extend(["notes", "terms_text"].map(|k| show.col(k)));
    head.extend(own.iter().cloned());
    let mut out = vec![];
    for part in found.chunks(200) {
        let ids = ids(part);
        let (mut lines, texts) = (lines_of(&c, &ids)?, texts_of(&c, &ids)?);
        for d in part {
            let id = d["id"].as_i64().unwrap_or(0);
            let [terms, staff, notes, terms_text] = texts.get(&id).cloned().unwrap_or_default();
            let of = lines.remove(&id).unwrap_or_default();
            for n in 0..of.len().max(1) {
                let mut row = vec![Cell::text(s(d, "number")), Cell::day(s(d, "date"))];
                match kind {
                    "quote" => row.push(Cell::day(s(d, "due"))),
                    "invoice" => row.extend([Cell::day(s(d, "due")), Cell::text(terms_shown(app, &terms)), Cell::text(s(d, "order_no"))]),
                    _ => {}
                }
                row.extend([Cell::text(s(d, "customer_name")), Cell::text(s(d, "ref")), Cell::text(staff.clone()), show.state(&s(d, "status"))]);
                row.extend(of.get(n).map_or_else(|| vec![Cell::Empty; 8], |l| line_cells(show, l)));
                let first = |cell: Cell| if n == 0 { cell } else { Cell::Empty };
                row.push(first(show.json_amount(&d["total"])));
                row.extend(invoice.then(|| first(show.json_amount(&d["left"]))));
                row.extend([first(Cell::text(notes.clone())), first(Cell::text(terms_text.clone()))]);
                row.extend(own.iter().map(|name| Cell::text(plain(&d["fields"][name]))));
                out.push(row);
            }
        }
    }
    Ok((head, out))
}

fn terms_shown(app: &App, terms: &str) -> String {
    match terms {
        "" | "own" => String::new(),
        "now" | "month_end" | "next_month_end" => app.t(&format!("paper.terms.{terms}"), &[]),
        days => app.t("paper.terms.days", &[("n", days.into())]),
    }
}

fn line_cells(show: &Shown, l: &Line) -> Vec<Cell> {
    if l.part {
        let mut out = vec![Cell::Empty; 8];
        out[0] = Cell::text(l.name.clone());
        return out;
    }
    let off = match (l.off, l.by_amount) {
        (0, _) => Cell::Empty,
        (n, true) => show.amount(n),
        (n, false) => Cell::text(format!("{}%", money::text(n, 3))),
    };
    let tax = l.rate.map_or(Cell::Empty, |rate| Cell::text(format!("{} {}%", l.tax, money::text(rate, 3)).trim()));
    vec![Cell::text(l.name.clone()), Cell::text(l.detail.clone()), Cell::Number(money::text(l.qty, 4)), Cell::text(l.unit.clone()), Cell::Number(money::text(l.price, 4)), off, tax, show.amount(l.amount)]
}

fn customers(show: &Shown, settings: &Value, a: &Value) -> Out<Table> {
    let found = whole(show.app, people::customer_list, &asked(a, None))?;
    let c = show.app.db()?;
    let own: Vec<String> = list(&settings["fields"]["customer"]).iter().map(|f| s(f, "name")).collect();
    let mut head: Vec<String> = ["display", "kind", "name", "company", "tax_no", "email", "phone", "mobile", "bill_to", "ship_to", "terms", "contact", "payer", "memo", "left", "credit"].map(|k| show.col(k)).into();
    head.extend(own.iter().cloned());
    let mut out = vec![];
    for part in found.chunks(200) {
        let sql = format!(
            "SELECT c.id, c.display, c.kind, c.name, c.company, c.tax_no, c.email, c.phone, c.mobile, c.bill_to, CASE WHEN c.ship_same THEN '' ELSE c.ship_to END, c.terms,
                coalesce((SELECT group_concat(email, ', ') FROM contacts WHERE customer_id = c.id AND email <> ''), ''), coalesce((SELECT group_concat(name, ', ') FROM payers WHERE customer_id = c.id), ''), c.memo, c.fields
             FROM customers c WHERE c.id IN ({})", ids(part));
        let mut rows: HashMap<i64, Vec<String>> = db::all(&c, &sql, [], |r| Ok((r.get(0)?, (1..16).map(|n| r.get(n)).collect::<Result<_, _>>()?)))?.into_iter().collect();
        for given in part {
            let Some(mut t) = given["id"].as_i64().and_then(|id| rows.remove(&id)) else { continue };
            let fields: Value = plugin_kit::serde_json::from_str(&t.pop().unwrap_or_default()).unwrap_or(Value::Null);
            t[1] = show.col(if t[1] == "person" { "kind_person" } else { "kind_company" });
            t[10] = terms_shown(show.app, &t[10]);
            let mut row: Vec<Cell> = t.into_iter().map(Cell::text).collect();
            row.extend([show.json_amount(&given["receivable"]), show.json_amount(&given["credit"])]);
            row.extend(own.iter().map(|name| Cell::text(plain(&fields[name]))));
            out.push(row);
        }
    }
    Ok((head, out))
}

fn items(show: &Shown, settings: &Value, a: &Value) -> Out<Table> {
    let found = whole(show.app, people::item_list, &asked(a, None))?;
    let c = show.app.db()?;
    let own: Vec<String> = list(&settings["fields"]["item"]).iter().map(|f| s(f, "name")).collect();
    let mut head: Vec<String> = ["name", "kind", "sku", "unit", "price", "detail", "tax"].map(|k| show.col(k)).into();
    head.extend(own.iter().cloned());
    let mut out = vec![];
    for part in found.chunks(200) {
        let sql = format!("SELECT i.id, i.name, i.kind, i.sku, i.unit, i.price, i.detail, t.name, t.rate, i.fields FROM items i LEFT JOIN taxes t ON t.id = i.tax_id WHERE i.id IN ({})", ids(part));
        let mut rows: HashMap<i64, (Vec<Cell>, Value)> = db::all(&c, &sql, [], |r| {
            let text = |n: usize| r.get::<_, String>(n).map(Cell::text);
            let kind = show.col(if r.get::<_, String>(2)? == "service" { "kind_service" } else { "kind_goods" });
            let tax = r.get::<_, Option<String>>(7)?.zip(r.get::<_, Option<i64>>(8)?).map_or(Cell::Empty, |(name, rate)| Cell::text(format!("{name} {}%", money::text(rate, 3))));
            let fields = plugin_kit::serde_json::from_str(&r.get::<_, String>(9)?).unwrap_or(Value::Null);
            Ok((r.get(0)?, (vec![text(1)?, Cell::text(kind), text(3)?, text(4)?, Cell::Number(money::text(r.get(5)?, 4)), text(6)?, tax], fields)))
        })?.into_iter().collect();
        for given in part {
            let Some((mut row, fields)) = given["id"].as_i64().and_then(|id| rows.remove(&id)) else { continue };
            row.extend(own.iter().map(|name| Cell::text(plain(&fields[name]))));
            out.push(row);
        }
    }
    Ok((head, out))
}

fn payments(show: &Shown, a: &Value) -> Out<Table> {
    let found = whole(show.app, pays::list, &asked(a, None))?;
    let c = show.app.db()?;
    let head = ["number", "date", "customer", "received", "fee", "withheld", "method", "ref", "invoice", "payer", "memo", "credit"].map(|k| show.col(k)).into();
    let mut out = vec![];
    for part in found.chunks(200) {
        let sql = format!("SELECT id, fee, withheld, payer, memo FROM payments WHERE id IN ({})", ids(part));
        let more: HashMap<i64, (i64, i64, String, String)> = db::all(&c, &sql, [], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))))?.into_iter().collect();
        for p in part {
            let (fee, withheld, payer, memo) = p["id"].as_i64().and_then(|id| more.get(&id)).cloned().unwrap_or_default();
            let invoices = list(&p["invoices"]).iter().map(plain).collect::<Vec<_>>().join(", ");
            out.push(vec![Cell::text(s(p, "number")), Cell::day(s(p, "date")), Cell::text(s(p, "customer_name")), show.json_amount(&p["amount"]), show.amount(fee), show.amount(withheld), Cell::text(s(p, "method")), Cell::text(s(p, "ref")),
                Cell::text(invoices), Cell::text(payer), Cell::text(memo), show.json_amount(&p["left"])]);
        }
    }
    Ok((head, out))
}

fn repeated(show: &Shown, a: &Value) -> Out<Table> {
    let head = ["name", "customer", "every", "next", "last", "status", "total"].map(|k| show.col(k)).into();
    let rows = whole(show.app, recurring::list, &asked(a, None))?.iter().map(|r| {
        let every = show.app.t(&format!("col.unit_{}", s(r, "unit")), &[("n", plain(&r["every"]))]);
        vec![Cell::text(s(r, "name")), Cell::text(s(r, "customer_name")), Cell::text(every), Cell::day(s(r, "next")), Cell::day(s(r, "last")), show.state(&s(r, "status")), show.json_amount(&r["total"])]
    }).collect();
    Ok((head, rows))
}

fn reported(show: &Shown, settings: &Value, a: &Value) -> Out<(String, Table)> {
    let r = report::run(show.app, &a["params"])?;
    let w = paper::Words::own(show.app, settings);
    let columns = list(&r["columns"]);
    let cell = |c: &Value, of: &Value| {
        let v = &of[s(c, "key")];
        match c["kind"].as_str().unwrap_or_default() {
            _ if v.is_null() => Cell::Empty,
            // The first column of the sums holds a word.
            "money" if v.is_i64() => show.json_amount(v),
            "number" if money::parse(&plain(v), 4).is_ok() => Cell::Number(plain(v)),
            "day" => Cell::day(plain(v)),
            kind => Cell::text(paper::cell(&w, kind, v)),
        }
    };
    let row = |of: &Value| columns.iter().map(|c| cell(c, of)).collect::<Vec<_>>();
    let mut rows: Vec<Vec<Cell>> = list(&r["rows"]).iter().map(|x| row(&x["cells"])).collect();
    if r["totals"].as_object().is_some_and(|t| !t.is_empty()) {
        rows.push(row(&r["totals"]));
    }
    let name = Some(s(&r, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| s(&a["params"], "name"));
    Ok((show.app.t(&format!("report.{name}"), &[]), (columns.iter().map(|c| s(c, "title")).collect(), rows)))
}

fn balance(show: &Shown, a: &Value) -> Out<(String, Table)> {
    let r = report::statement(show.app, &a["params"])?;
    let t = |key: &str| show.app.t(&format!("paper.{key}"), &[]);
    let mut balance = r["opening"].as_i64().unwrap_or(0);
    let rows = list(&r["rows"]).iter().map(|x| {
        let opening = x["kind"] == "opening";
        let part = |k: &str| x[k].as_i64().filter(|_| !opening);
        balance += part("charge").unwrap_or(0) - part("paid").unwrap_or(0);
        let sum = |n: Option<i64>| n.filter(|n| *n != 0).map_or(Cell::Empty, |n| show.amount(n));
        vec![Cell::day(s(x, "date")), Cell::text(t(&format!("kind.{}", s(x, "kind")))), Cell::text(s(x, "number")), Cell::text(s(x, "detail")), sum(part("charge")), sum(part("paid")), show.amount(balance)]
    }).collect();
    let head = vec![t("date.delivery"), t("what"), t("number"), show.col("detail"), t("charge"), t("payment"), t("balance")];
    Ok((show.app.t("paper.file.statement", &[("name", s(&r, "customer_name"))]), (head, rows)))
}

/// Writes a table into a file the person gets.
pub fn hand_out(app: &App, name: &str, format: &str, (head, rows): &Table) -> Rpc {
    let (end, bytes) = if format == "csv" { ("csv", table::csv(head, rows)?) } else { ("xlsx", table::xlsx(name, head, rows)?) };
    Ok(json!({ "files": [files::hand_out(app, name, end, &bytes)?] }))
}

pub fn export(app: &App, a: &Value) -> Rpc {
    files::sweep(app)?;
    let settings = paper::settings(app)?;
    let code = s(&settings["currency"], "code");
    let show = Shown { app, digits: money::digits(&code) };
    if a["scope"] == "range" {
        for key in ["from", "to"] {
            if !s(a, key).is_empty() {
                dates::parse(&s(a, key))?;
            }
        }
    }
    let what = s(a, "what");
    let titled = |key: &str| format!("{} {}", app.t(key, &[]), dates::text(dates::today()));
    let (name, table) = match what.as_str() {
        "quote" | "delivery" | "invoice" => (titled(&format!("kind.{what}")), documents(&show, &settings, &what, a)?),
        "customer" => (titled("nav.customers"), customers(&show, &settings, a)?),
        "item" => (titled("nav.items"), items(&show, &settings, a)?),
        "payment" => (titled("kind.payment"), payments(&show, a)?),
        "recurring" => (titled("kind.recurring"), repeated(&show, a)?),
        "report" => reported(&show, &settings, a)?,
        "statement" => balance(&show, a)?,
        _ => return Err(user("error.failed")),
    };
    if table.1.is_empty() {
        return Err(user("error.sheet_none"));
    }
    hand_out(app, &name, a["format"].as_str().unwrap_or("xlsx"), &table)
}
