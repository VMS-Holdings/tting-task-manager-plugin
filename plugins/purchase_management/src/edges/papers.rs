//! What the person saves as a file: requests for a quote and orders as PDF, lists and the table of what is owed as PDF or spreadsheet.
use super::pdf::{Column, Paper, Row, print};
use super::sheet::{Cell, xlsx};
use super::{files, words};
use crate::app::run;
use crate::cx::{Cx, Own, ids_of};
use crate::{calc, dates};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, LANGS};

const PAGE: i64 = 100;
const MOST_ROWS: i64 = 20_000;

/// The texts of a paper in its language, and how it writes amounts.
pub struct Said<'a> {
    cx: &'a Cx<'a>,
    pub lang: String,
    pub own: Own,
}

impl<'a> Said<'a> {
    pub fn new(cx: &'a Cx<'a>, lang: &str) -> Out<Self> {
        let lang = if LANGS.contains(&lang) { lang } else { cx.env.lang.as_str() };
        Ok(Said { cx, lang: lang.to_string(), own: cx.own()? })
    }

    pub fn t(&self, key: &str) -> String {
        self.with(key, &[])
    }

    pub fn with(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.cx.env.texts.t(&self.lang, key, vars)
    }

    fn money(&self, n: &Value) -> String {
        words::money(&self.lang, &self.own.currency, n.as_i64().unwrap_or(0))
    }

    fn amount(&self, n: &Value) -> String {
        words::amount_in(&self.lang, n.as_i64().unwrap_or(0), calc::digits(&self.own.currency))
    }

    pub fn day(&self, day: &str) -> String {
        words::day(&self.lang, day)
    }

    pub fn qty(&self, line: &Value) -> String {
        format!("{} {}", words::qty_in(&self.lang, line["qty"].as_i64().unwrap_or(0)), s(line, "unit")).trim().to_string()
    }

    pub fn terms(&self, terms: &str) -> String {
        match terms.split_once(':') {
            Some((kind, n)) => self.with(&format!("paper.terms_{kind}"), &[("n", n.to_string())]),
            None if terms.is_empty() => String::new(),
            None => self.t(&format!("paper.terms_{terms}")),
        }
    }
}

pub fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn filled(texts: impl IntoIterator<Item = String>) -> Vec<String> {
    texts.into_iter().filter(|t| !t.is_empty()).collect()
}

/// A request for a quote until the order is confirmed: it has no prices.
pub fn order_paper(w: &Said, order: &Value) -> Out<Paper> {
    let asks = order["confirmed_at"].is_null();
    let vendor = run(w.cx, "vendors.get", &json!({ "id": order["vendor_id"] }))?["vendor"].take();
    let label = |key: &str| w.t(&format!("paper.{key}"));
    let discounted = !asks && rows(&order["lines"]).any(|l| l["discount"].as_i64().unwrap_or(0) != 0);
    let taxed = !asks && rows(&order["lines"]).any(|l| l["kind"] == "item" && l["tax"].as_i64().unwrap_or(0) != 0);
    let number = |label: String| Column { label, number: true };
    let mut columns = vec![Column { label: label("item"), number: false }, number(label("qty"))];
    if asks {
        columns.push(number(label("arrival")));
    } else {
        columns.push(number(label("price")));
        columns.extend(discounted.then(|| number(label("discount"))));
        columns.extend(taxed.then(|| number(label("rate"))));
        columns.push(number(label("amount")));
    }
    let digits = calc::digits(&w.own.currency);
    let row = |l: &Value| match l["kind"].as_str() {
        Some("section") => Row::Heading(s(l, "name")),
        Some("note") => Row::Remark(s(l, "name")),
        _ => {
            let mut cells = vec![s(l, "name"), w.qty(l)];
            if asks {
                cells.push(w.day(&s(l, "arrival")));
            } else {
                cells.push(words::price_in(&w.lang, l["price"].as_i64().unwrap_or(0), digits));
                cells.extend(discounted.then(|| words::rate_in(&w.lang, l["discount"].as_i64().unwrap_or(0))));
                cells.extend(taxed.then(|| words::rate_in(&w.lang, l["tax"].as_i64().unwrap_or(0))));
                cells.push(w.amount(&l["amount"]));
            }
            Row::Cells(cells, filled([s(l, "code"), s(l, "body")]).join("\n"))
        }
    };
    let created = order["created_at"].as_i64().and_then(chrono::DateTime::from_timestamp_millis).map(|t| dates::text(t.with_timezone(&chrono::Local).date_naive())).unwrap_or_default();
    let first = if asks { [("written", created), ("deadline", s(order, "deadline"))] } else { [("ordered", s(order, "confirmed_day")), ("arrival", s(order, "arrival"))] };
    let facts = [("buyer", s(order, "buyer"))].into_iter().chain(first.map(|(k, d)| (k, w.day(&d)))).chain([("vendor_ref", s(order, "vendor_ref"))]);
    let sums = if asks {
        vec![]
    } else {
        let taxes = rows(&order["taxes"]).filter(|t| t["rate"].as_i64().unwrap_or(0) != 0);
        let rate = |t: &Value| w.with("paper.tax_of", &[("rate", words::rate_in(&w.lang, t["rate"].as_i64().unwrap_or(0)))]);
        std::iter::once((label("net"), w.money(&order["net"]))).chain(taxes.map(|t| (rate(t), w.money(&t["tax"])))).chain([(label("total"), w.money(&order["total"]))]).collect()
    };
    Ok(Paper {
        lang: w.lang.clone(),
        company: (w.own.company.clone(), filled([w.own.address.clone(), filled([w.own.phone.clone(), w.own.tax_id.clone()]).join(" · ")])),
        parties: vec![
            (label("ship_to"), s(order, "ship_to").lines().map(String::from).collect()),
            (label("vendor"), filled([s(&vendor, "name"), s(&vendor, "contact"), s(&vendor, "address"), filled([s(&vendor, "phone"), s(&vendor, "email")]).join(" · "), s(&vendor, "tax_id")])),
        ],
        title: title(w, order),
        number: s(order, "number"),
        facts: facts.filter(|(_, v)| !v.is_empty()).map(|(k, v)| (label(k), v)).collect(),
        columns,
        rows: rows(&order["lines"]).map(row).collect(),
        sums,
        notes: vec![(label("terms"), w.terms(&s(order, "terms"))), (label("note"), s(order, "note"))],
        lying: false,
    })
}

pub fn title(w: &Said, order: &Value) -> String {
    w.t(if order["confirmed_at"].is_null() { "paper.request" } else { "paper.order" })
}

pub fn order_of(cx: &Cx, id: i64) -> Rpc {
    Ok(run(cx, "orders.get", &json!({ "id": id }))?["order"].take())
}

fn order_pdf(cx: &Cx, a: &Value) -> Out<(String, Vec<u8>)> {
    let w = Said::new(cx, &s(a, "lang"))?;
    let orders = ids_of(a, "ids", 100)?.into_iter().map(|id| order_of(cx, id)).collect::<Out<Vec<_>>>()?;
    let name = format!("{} {}", title(&w, &orders[0]), s(&orders[0], "number"));
    let name = if orders.len() > 1 { w.with("paper.and_more", &[("name", name), ("n", (orders.len() - 1).to_string())]) } else { name };
    Ok((name, print(&orders.iter().map(|o| order_paper(&w, o)).collect::<Out<Vec<_>>>()?)?))
}

/// Every row of a list that is read in parts.
fn all(cx: &Cx, method: &str, a: &Value) -> Out<Vec<Value>> {
    let mut args = if a.is_object() { a.clone() } else { json!({}) };
    (args["limit"], args["group"]) = (json!(PAGE), Value::Null);
    let mut out: Vec<Value> = vec![];
    loop {
        args["offset"] = json!(out.len());
        let mut part = run(cx, method, &args)?;
        if part["n"].as_i64().unwrap_or(0) > MOST_ROWS {
            return Err(user("error.sheet_long"));
        }
        match part["rows"].take() {
            Value::Array(found) if !found.is_empty() => out.extend(found),
            _ => return Ok(out),
        }
        if part["n"].as_i64().unwrap_or(0) <= out.len() as i64 {
            return Ok(out);
        }
    }
}

fn state(w: &Said, group: &str, v: &Value) -> Cell {
    Cell::Text(v.as_str().filter(|t| !t.is_empty()).map(|t| w.t(&format!("{group}.{t}"))).unwrap_or_default())
}

fn orders_xlsx(cx: &Cx, a: &Value) -> Out<(String, Vec<u8>)> {
    let w = Said::new(cx, "")?;
    let orders = if a["ids"].is_array() { ids_of(a, "ids", 100)?.into_iter().map(|id| order_of(cx, id)).collect::<Out<Vec<_>>>()? } else { all(cx, "orders.list", a)? };
    let digits = cx.digits()?;
    let head = ["number", "vendor", "buyer", "state", "deadline", "arrival", "total", "received", "billed", "first"].map(|k| w.t(&format!("paper.{k}")));
    let rows: Vec<Vec<Cell>> = orders.iter().map(|o| {
        vec![Cell::Text(s(o, "number")), Cell::Text(s(o, "vendor")), Cell::Text(s(o, "buyer")), state(&w, "order_state", &o["state"]), Cell::Day(s(o, "deadline")), Cell::Day(s(o, "arrival")),
            Cell::Number(o["total"].as_i64().unwrap_or(0), digits), state(&w, "received", &o["received"]), state(&w, "billed", &o["billed"]), Cell::Text(s(o, "first"))]
    }).collect();
    let name = w.t("paper.orders");
    Ok((format!("{name} {}", cx.day()), xlsx(&name, &head, &rows)?))
}

fn bills_xlsx(cx: &Cx, a: &Value) -> Out<(String, Vec<u8>)> {
    let w = Said::new(cx, "")?;
    let digits = cx.digits()?;
    let head = ["number", "vendor", "bill_ref", "bill_day", "due", "net", "total", "left", "state", "paid"].map(|k| w.t(&format!("paper.{k}")));
    let amount = |v: &Value| Cell::Number(v.as_i64().unwrap_or(0), digits);
    let rows: Vec<Vec<Cell>> = all(cx, "bills.list", a)?.iter().map(|b| {
        vec![Cell::Text(s(b, "number")), Cell::Text(s(b, "vendor")), Cell::Text(s(b, "vendor_ref")), Cell::Day(s(b, "day")), Cell::Day(s(b, "due")), amount(&b["net"]), amount(&b["total"]), amount(&b["left"]),
            state(&w, "bill_state", &b["state"]), state(&w, "pay", &b["pay"])]
    }).collect();
    let name = w.t("paper.bills");
    Ok((format!("{name} {}", cx.day()), xlsx(&name, &head, &rows)?))
}

struct Owed {
    name: String,
    head: Vec<String>,
    /// The name of a vendor and its amounts. The last row is the sum of all.
    rows: Vec<(String, Vec<i64>)>,
    day: String,
    by: String,
}

fn owed(w: &Said, a: &Value) -> Out<Owed> {
    let v = run(w.cx, "owed.get", &json!({ "day": a["day"], "by": a["by"], "span": a["span"] }))?;
    let span = v["span"].as_i64().unwrap_or(30);
    let by_due = v["by"] != "day";
    let mut head = vec![w.t("paper.vendor"), w.t(if by_due { "paper.owed_before" } else { "paper.owed_same" })];
    head.extend((0..4).map(|n| if span == 1 { (n + 1).to_string() } else { format!("{}-{}", n * span + 1, (n + 1) * span) }).map(|range| w.with("paper.owed_days", &[("range", range)])));
    head.extend([w.with("paper.owed_over", &[("n", (4 * span).to_string())]), w.t("paper.total")]);
    let amounts = |r: &Value| rows(&r["buckets"]).chain([&r["sum"]]).map(|n| n.as_i64().unwrap_or(0)).collect();
    let list = rows(&v["rows"]).map(|r| (s(r, "vendor"), amounts(r))).chain([(w.t("paper.total"), amounts(&v))]).collect();
    Ok(Owed { name: w.t("paper.owed"), head, rows: list, day: s(&v, "day"), by: w.t(if by_due { "paper.owed_by_due" } else { "paper.owed_by_day" }) })
}

fn owed_file(cx: &Cx, a: &Value, sheet: bool) -> Out<(String, Vec<u8>)> {
    let w = Said::new(cx, "")?;
    let o = owed(&w, a)?;
    let digits = cx.digits()?;
    let name = format!("{} {}", o.name, o.day);
    if sheet {
        let rows: Vec<Vec<Cell>> = o.rows.into_iter().map(|(name, amounts)| std::iter::once(Cell::Text(name)).chain(amounts.into_iter().map(|n| Cell::Number(n, digits))).collect()).collect();
        return Ok((name, xlsx(&o.name, &o.head, &rows)?));
    }
    let last = o.rows.len() - 1;
    let row = |(n, (name, amounts)): (usize, (String, Vec<i64>))| {
        let cells = std::iter::once(name).chain(amounts.into_iter().map(|n| words::amount_in(&w.lang, n, digits))).collect();
        if n == last { Row::Sum(cells) } else { Row::Cells(cells, String::new()) }
    };
    let paper = Paper {
        lang: w.lang.clone(), company: (w.own.company.clone(), vec![]), title: o.name, lying: true,
        facts: vec![(w.t("paper.as_of"), w.day(&o.day)), (w.t("paper.counted_by"), o.by), (w.t("paper.currency"), w.own.currency.clone())],
        columns: o.head.into_iter().enumerate().map(|(n, label)| Column { label, number: n > 0 }).collect(),
        rows: o.rows.into_iter().enumerate().map(row).collect(),
        ..Paper::default()
    };
    Ok((name, print(&[paper])?))
}

/// `file.save`: makes the file and gives its path. The app puts it into the downloads folder.
pub fn save(app: &App, who: &'static str, a: &Value) -> Rpc {
    let env = app.env();
    let c = app.db()?;
    let cx = Cx::new(&c, &env, who);
    let what = s(a, "what");
    let (name, bytes) = match what.as_str() {
        "order_pdf" => order_pdf(&cx, a),
        "orders_xlsx" => orders_xlsx(&cx, a),
        "bills_xlsx" => bills_xlsx(&cx, a),
        "owed_pdf" => owed_file(&cx, a, false),
        "owed_xlsx" => owed_file(&cx, a, true),
        _ => Err(user("error.failed")),
    }?;
    let end = if what.ends_with("pdf") { "pdf" } else { "xlsx" };
    Ok(json!({ "files": [files::hand_out(app, &name, end, &bytes)?] }))
}
