//! Made-up invoices to look around with. Everything carries `sample`, so one press takes all of it away again.
use crate::dates;
use crate::files;
use crate::model::{self, Cost, Invoice, Line, Order, OrderLine};
use crate::num::{self, Dec};
use crate::recheck::{self, Touch, event};
use crate::suppliers;
use crate::words;
use crate::world;
use chrono::{Days, NaiveDate};
use plugin_kit::Env;
use plugin_kit::db::{all, count};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use std::path::Path;

const DAY_MS: i64 = 86_400_000;
const TL: &str = "Tidewell Lubricants";
const NV: &str = "Norvane Marine Parts";
const PC: &str = "Pinecove Ship Stores";
const KB: &str = "Kestrel Bay Agency";

/// text, part number, quantity, unit, price
type Row = (&'static str, &'static str, &'static str, &'static str, &'static str);
const OIL: [Row; 3] = [("Cylinder oil BN 70", "TL-7050", "5000", "L", "2.15"), ("System oil SAE 30", "TL-3010", "3000", "L", "1.98"), ("Compressor oil 100", "TL-1000", "120", "L", "18.35")];
const RING: Row = ("O-ring", "", "2", "PC", "3600");
const SHAFT: [Row; 5] = [("Propeller shaft sleeve", "NV-4410", "1", "PC", "412000"), RING, RING, RING, ("Gland packing, 12 mm", "NV-0912", "5", "SET", "4850")];
const STORES: [Row; 3] = [("Cotton working gloves, size L", "", "200", "PR", "0.52"), ("Safety harness", "PC-3140", "6", "PC", "31.40"), ("LED hand lamp", "PC-1400", "10", "PC", "14.00")];
const ROPE: [Row; 2] = [("Mooring rope 40 mm", "PC-7740", "2", "PC", "318.00"), ("Paint brush set", "PC-2215", "12", "SET", "4.25")];
const FILTER: Row = ("Lube oil filter", "PC-4200", "100", "PC", "42.00");

struct Paper {
    number: &'static str,
    supplier: &'static str,
    order: Option<i64>,
    order_no: &'static str,
    ship: &'static str,
    voyage: &'static str,
    currency: &'static str,
    rate: Option<&'static str>,
    account: &'static str,
    /// Days before today.
    received: u64,
    issued: u64,
    /// Days from today.
    due: i64,
    terms: &'static str,
    rows: Vec<Row>,
    kind: &'static str,
}

fn dec(t: &str) -> Option<Dec> {
    Dec::of(t)
}

fn day(today: NaiveDate, by: i64) -> String {
    let n = Days::new(by.unsigned_abs());
    dates::iso(if by < 0 { today.checked_sub_days(n) } else { today.checked_add_days(n) }.unwrap_or(today))
}

fn order(c: &Connection, number: &str, supplier: i64, ship: &str, currency: &str, rows: &[Row], received: &[Option<&str>]) -> Out<i64> {
    let line = |(i, r): (usize, &Row)| OrderLine {
        id: 0, text: r.0.into(), part_no: r.1.into(), qty: dec(r.2), unit: r.3.into(), price: dec(r.4), amount: model::product(dec(r.4), dec(r.2), None, currency), received: received.get(i).copied().flatten().and_then(dec),
    };
    let mut o = Order { number: number.into(), supplier_id: Some(supplier), ship: ship.into(), currency: currency.into(), lines: rows.iter().enumerate().map(line).collect(), sample: true, at: plugin_kit::now_ms(), rev: 1, ..Order::default() };
    o.subtotal = o.line_sum();
    o.total = o.subtotal;
    model::put_order(c, &mut o)?;
    Ok(o.id)
}

fn invoice(c: &Connection, p: &Paper, today: NaiveDate, ship: &str) -> Out<i64> {
    let supplier = suppliers::ensure(c, p.supplier, true)?;
    let line = |r: &Row| Line {
        text: r.0.into(), part_no: r.1.into(), qty: dec(r.2), unit: r.3.into(), price: dec(r.4), amount: model::product(dec(r.4), dec(r.2), None, p.currency), ship: if p.kind.is_empty() { String::new() } else { ship.into() },
        voyage: if p.kind.is_empty() { "" } else { p.voyage }.into(), kind: p.kind.into(), origin: "read".into(), ..Line::default()
    };
    let received = day(today, -(p.received as i64));
    let issued = day(today, -(p.issued as i64));
    let mut v = Invoice {
        number: p.number.into(), supplier_id: supplier, supplier: p.supplier.into(), order_no: p.order_no.into(), order_id: p.order, mode: if p.kind.is_empty() { "order" } else { "cost" }.into(), bill_to: "Harborline Shipping".into(),
        issued: Some(issued.clone()), due: Some(day(today, p.due)), terms: p.terms.into(), currency: p.currency.into(), rate: p.rate.and_then(dec), rate_date: p.rate.map(|_| issued), ship: p.ship.into(), voyage: p.voyage.into(),
        account: p.account.into(), read_by: "model".into(), rev: 1, lines: p.rows.iter().map(line).collect(), ..Invoice::new(true, &received)
    };
    v.at = plugin_kit::now_ms() - p.received as i64 * DAY_MS;
    v.subtotal = v.line_sum();
    v.total = v.subtotal;
    let read = ["number", "supplier", "order_no", "bill_to", "issued", "due", "terms", "currency", "subtotal", "total", "ship", "account"];
    v.origin = read.iter().filter(|f| (**f != "order_no" || !p.order_no.is_empty()) && (**f != "terms" || !p.terms.is_empty())).map(|f| ((*f).to_string(), "read".to_string())).collect();
    recheck::pair(c, &mut v)?;
    model::put(c, &mut v)?;
    // The freight line was not in the order. That it is a freight cost is only a suggestion.
    c.execute("UPDATE invoice_lines SET maybe_kind = 'cargo' WHERE invoice_id = ?1 AND text = 'Freight charge'", [v.id])?;
    c.execute(
        "INSERT INTO files (what, invoice_id, name, type, text, sample, at) VALUES ('invoice', ?1, ?2, 'doc', ?3, 1, ?4)",
        params![v.id, format!("{}.pdf", p.number.replace(' ', "-")), paper(&v).to_string(), v.at],
    )?;
    for (what, now) in [("added", ""), ("read", ""), ("linked", p.order_no)] {
        if what != "linked" || p.order.is_some() {
            event(c, v.id, if what == "added" { "me" } else { "plugin" }, what, "", "", now)?;
        }
    }
    c.execute("UPDATE events SET at = ?2 WHERE invoice_id = ?1", params![v.id, v.at])?;
    Ok(v.id)
}

/// The document the original pane draws, with the same values.
fn paper(v: &Invoice) -> Value {
    let facts: Vec<[String; 2]> = [("Order", v.order_no.clone()), ("Vessel", v.ship.clone()), ("Date", v.issued.clone().unwrap_or_default()), ("Terms", if v.terms.is_empty() { String::new() } else { format!("Net {}", v.terms) })]
        .into_iter().filter(|(_, t)| !t.is_empty()).map(|(k, t)| [k.to_string(), t]).collect();
    let money = |n: Option<i64>| n.map(|n| num::money_text(n.into(), &v.currency));
    json!({ "title": "INVOICE", "number": v.number, "from": v.supplier, "address": "4 Dockside Row", "facts": facts, "currency": v.currency, "lines": v.lines.iter().map(|l| crate::tables::line_json(l, None, &v.currency)).collect::<Vec<_>>(),
        "subtotal": money(v.subtotal), "tax": money(v.tax), "total": money(v.total), "account": v.account, "note": "" })
}

fn papers(o: [i64; 4]) -> Vec<Paper> {
    let base = |number, supplier, account, received, issued, due, terms, rows| Paper { number, supplier, order: None, order_no: "", ship: "Haneulbit", voyage: "", currency: "USD", rate: None, account, received, issued, due, terms, rows, kind: "" };
    let on = |p: Paper, order: i64, order_no| Paper { order: Some(order), order_no, ..p };
    let (tl, nv, pc) = ("GB29 TIDE 6016 1331 9268 19", "JP82 0310 4471 2290", "NL44 PINE 0417 1643 00");
    let filter = |qty| vec![(FILTER.0, FILTER.1, qty, FILTER.3, FILTER.4)];
    let mut shaft = SHAFT.to_vec();
    shaft.push(("Freight charge", "", "1", "", "380"));
    let mut stores = STORES.to_vec();
    stores[2].4 = "14.70";
    let fee = |text, price| vec![(text, "", "1", "", price)];
    let port = |p: Paper, kind| Paper { ship: "Saebyeok", voyage: "26-07", kind, ..p };
    // In the order they came in: an earlier one is never compared with a later one.
    vec![
        Paper { voyage: "26-11", kind: "stores", ..base("PC-5440", PC, pc, 21, 26, 4, "30", vec![("Deck cleaning set", "", "3", "SET", "30.00")]) },
        on(base("PC-5470", PC, pc, 19, 23, 7, "30", filter("60")), o[3], "PO-26-0109"),
        Paper { ship: "M/V Saebyeok", ..on(base("TL-2041", TL, tl, 17, 21, 9, "30", OIL.to_vec()), o[0], "PO-26-0117") },
        Paper { ship: "M/V Saebyeok", ..on(base("TL 2041", TL, tl, 6, 21, 9, "30", OIL.to_vec()), o[0], "PO-26-0117") },
        on(base("PC-5512", PC, pc, 5, 11, 19, "30", stores), o[2], "PO-26-0125"),
        port(base("KB-318", KB, "SG71 0021 8890 1170", 4, 9, 5, "14", fee("Port dues and pilotage", "17200.00")), "port"),
        on(base("PC-5519", PC, pc, 3, 5, -3, "", filter("50")), o[3], "PO-26-0109"),
        Paper { ship: "M/V Saebyeok", currency: "JPY", rate: Some("0.0064"), ..on(base("NV-8830", NV, nv, 2, 7, 38, "45", shaft), o[1], "PO-26-0121") },
        port(base("KB-319", KB, "SG71 0099 5512 0043", 1, 3, 27, "30", fee("Port agency fee", "1850.00")), "agency"),
    ]
}

pub fn load(c: &Connection, env: &Env) -> Rpc {
    if count(c, "SELECT count(*) FROM orders WHERE sample = 1", [])? > 0 {
        return Ok(json!({ "added": 0 }));
    }
    let today = dates::today();
    let t = |k: &str| env.texts.t(&env.lang, k, &[]);
    let (ship_a, ship_b) = (t("sample.ship_a"), t("sample.ship_b"));
    let both = |own: &str, latin: &str| if words::same_ship(own, latin) { own.to_string() } else { format!("{own} ({latin})") };
    let (long_a, long_b) = (both(&ship_a, "Saebyeok"), both(&ship_b, "Haneulbit"));
    let limits = world::limits(c)?;
    let n = recheck::around(c, Touch { all: true, ..Touch::default() }, |c| {
        let mut ids = [0; 4];
        for (i, name) in [TL, NV, PC, KB].iter().enumerate() {
            ids[i] = suppliers::ensure(c, name, true)?.ok_or_else(|| user("error.failed"))?;
        }
        suppliers::learn(c, ids[0], "terms", "30")?;
        suppliers::learn(c, ids[1], "currency", "JPY")?;
        suppliers::learn(c, ids[2], "terms", "30")?;
        c.execute("UPDATE suppliers SET aliases = '[\"Pinecove Stores Ltd\"]' WHERE id = ?1", [ids[2]])?;
        order(c, "PO-26-0127", ids[2], &long_b, "USD", &ROPE, &[])?;
        let orders = [
            order(c, "PO-26-0117", ids[0], &long_a, "USD", &OIL, &[Some("5000"), Some("3000"), Some("120")])?,
            order(c, "PO-26-0121", ids[1], &long_a, "JPY", &SHAFT, &[Some("1"), Some("2"), Some("2"), Some("2"), None])?,
            order(c, "PO-26-0125", ids[2], &long_b, "USD", &STORES, &[])?,
            order(c, "PO-26-0109", ids[2], &long_b, "USD", &[FILTER], &[])?,
        ];
        let note = json!({ "title": "DELIVERY NOTE", "number": "DN-0121", "from": NV, "address": "4 Dockside Row", "facts": [["Order", "PO-26-0121"], ["Vessel", "M/V Saebyeok"]], "currency": "", "note": "", "account": "",
            "lines": SHAFT.iter().take(4).map(|r| json!({ "text": r.0, "part_no": r.1, "qty": r.2, "unit": r.3 })).collect::<Vec<_>>() });
        c.execute("INSERT INTO files (what, order_id, name, type, text, sample, at) VALUES ('note', ?1, 'DN-0121.pdf', 'doc', ?2, 1, ?3)", params![orders[1], note.to_string(), plugin_kit::now_ms()])?;
        // In dollars: another base currency keeps the numbers.
        let minor = |n: i64| n * 10i64.pow(num::digits(&limits.base));
        for (ship, voyage, kind, first, revised, before) in [(&ship_a, "26-07", "port", 45_000, Some(48_000), 31_500), (&ship_a, "26-07", "agency", 6_000, None, 0), (&ship_a, "26-07", "fuel", 120_000, None, 0), (&ship_b, "26-11", "stores", 2_000, None, 0)] {
            let mut x = Cost { ship: ship.clone(), voyage: voyage.into(), kind: kind.into(), first: minor(first), revised: revised.map(minor), before: minor(before), sample: true, rev: 1, ..Cost::default() };
            crate::costs::put(c, &mut x)?;
        }
        let papers = papers(orders);
        for p in &papers {
            let id = invoice(c, p, today, if p.voyage == "26-11" { &ship_b } else { &ship_a })?;
            let decided = match p.number {
                "PC-5440" => Some(("rejected", "sample.other_ship")),
                "PC-5470" => Some(("approved", "sample.part")),
                "TL-2041" => Some(("approved", "sample.agreed")),
                "TL 2041" => Some(("hold", "sample.holding")),
                _ => None,
            };
            if let Some((state, opinion)) = decided {
                decide(c, id, state, &t(opinion), p.received as i64)?;
            }
            // The first account of the agency was checked long ago.
            if p.number == "KB-318" {
                suppliers::trust(c, ids[3], p.account, "")?;
            }
        }
        Ok((papers.len(), Touch::default()))
    })?;
    // Loading is not a change of a result.
    c.execute("DELETE FROM events WHERE what = 'result' AND invoice_id IN (SELECT id FROM invoices WHERE sample = 1)", [])?;
    Ok(json!({ "added": n }))
}

fn decide(c: &Connection, id: i64, state: &str, opinion: &str, days: i64) -> Out<()> {
    let mut v = model::get(c, id)?;
    let (_, f) = crate::invoices::found(c, &v)?;
    let at = plugin_kit::now_ms() - days * DAY_MS + DAY_MS / 24;
    (v.state, v.opinion, v.decided_at, v.decided_result) = (state.into(), opinion.into(), Some(at), Some(f.result.into()));
    model::put(c, &mut v)?;
    if let (true, Some(s)) = (state == "approved", v.supplier_id) {
        suppliers::trust(c, s, &v.account, "")?;
    }
    event(c, id, "me", "state", "state", "new", state)?;
    c.execute("UPDATE events SET at = ?2 WHERE invoice_id = ?1 AND what = 'state'", params![id, at])?;
    Ok(())
}

pub fn clear(c: &Connection, data: &Path) -> Rpc {
    let paths = all(c, "SELECT path FROM files WHERE path <> '' AND (invoice_id IN (SELECT id FROM invoices WHERE sample = 1) OR order_id IN (SELECT id FROM orders WHERE sample = 1))", [], |r| r.get::<_, String>(0))?;
    recheck::around(c, Touch::default(), |c| {
        for sql in ["DELETE FROM invoices WHERE sample = 1", "DELETE FROM orders WHERE sample = 1", "DELETE FROM costs WHERE sample = 1", "DELETE FROM suppliers WHERE sample = 1"] {
            c.execute(sql, [])?;
        }
        Ok(((), Touch::default()))
    })?;
    files::remove(c, data, &paths)?;
    Ok(json!({}))
}

/// A made-up invoice as plain text, to see the reading at work.
pub fn text() -> String {
    let today = dates::today();
    format!(
        "{PC}\n4 Dockside Row\nINVOICE\nInvoice No: PC-5525\nDate: {}\nOrder No: PO-26-0127\nBill to: Harborline Shipping\nVessel: M/V Haneulbit\nTerms: Net 30\n\nDescription  Part no  Qty  Unit  Price  Amount\n\
         Mooring rope 40 mm  PC-7740  2  PC  318.00  636.00\nPaint brush set  PC-2215  12  SET  4.25  51.00\n\nSubtotal: 687.00 USD\nTotal: 687.00 USD\nAccount: NL44 PINE 0417 1643 00\n",
        day(today, -1)
    )
}
