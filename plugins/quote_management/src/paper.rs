//! What stands on a printed document. The screen draws this and `pdf` prints it: both show the same texts, in the language of the
//! documents.
use crate::{dates, docs, files, money, pays, pdf, report, store};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env, LANGS};

/// The most documents in one call.
const MOST: usize = 200;

/// Texts, days and amounts in the language of the documents.
pub struct Words {
    env: Env,
    pub lang: String,
    pub code: String,
}

impl Words {
    pub fn new(app: &App, settings: &Value) -> Self {
        let env = app.env();
        let lang = Some(s(&settings["company"], "lang")).filter(|l| LANGS.contains(&l.as_str())).unwrap_or_else(|| env.lang.clone());
        Words { env, lang, code: s(&settings["currency"], "code") }
    }

    /// The same in the language of the person, for what stays in the company.
    pub fn own(app: &App, settings: &Value) -> Self {
        let env = app.env();
        Words { lang: env.lang.clone(), env, code: s(&settings["currency"], "code") }
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.lang, key, vars)
    }

    fn p(&self, key: &str) -> String {
        self.t(&format!("paper.{key}"), &[])
    }

    pub fn day(&self, day: &str) -> String {
        dates::written(day, &self.lang)
    }

    pub fn amount(&self, n: i64) -> String {
        minus(money::amount(n, &self.code, &self.lang))
    }

    pub fn money(&self, n: i64) -> String {
        minus(money::money(n, &self.code, &self.lang))
    }

    pub fn number(&self, text: &str) -> String {
        minus(money::grouped(text, &self.lang))
    }

    /// A price has the places of the currency at least.
    fn price(&self, text: &str) -> String {
        let places = money::digits(&self.code);
        match money::parse(text, 4) {
            Ok(n) if text.split_once('.').map_or(0, |(_, rest)| rest.trim_end_matches('0').len()) < places as usize => self.number(&money::fixed(n / 10i64.pow(4 - places), places)),
            Ok(n) => self.number(&money::text(n, 4)),
            Err(_) => text.to_string(),
        }
    }

    fn terms(&self, terms: &str) -> Option<String> {
        match terms {
            "" | "own" => None,
            "now" | "month_end" | "next_month_end" => Some(self.p(&format!("terms.{terms}"))),
            days => Some(self.t("paper.terms.days", &[("n", days.into())])),
        }
    }
}

fn minus(text: String) -> String {
    text.strip_prefix('-').map(|rest| format!("−{rest}")).unwrap_or(text)
}

pub fn settings(app: &App) -> Rpc {
    store::settings(&app.db()?)
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn lines(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from)
}

fn fact(label: impl Into<String>, value: impl Into<String>) -> Value {
    json!({ "label": label.into(), "value": value.into() })
}

fn sum(label: impl Into<String>, value: impl Into<String>, strong: bool) -> Value {
    json!({ "label": label.into(), "value": value.into(), "strong": strong })
}

fn column(key: &str, label: impl Into<String>, num: bool) -> Value {
    json!({ "key": key, "label": label.into(), "num": num })
}

/// What every paper begins with.
fn sheet(w: &Words, settings: &Value, title: String) -> Value {
    let c = &settings["company"];
    let joined = |parts: Vec<String>| Some(parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")).filter(|l| !l.is_empty());
    let named = |key: &str, var: &str, of: &str| Some(s(c, of)).filter(|v| !v.is_empty()).map(|v| w.t(key, &[(var, v)])).unwrap_or_default();
    let mut about: Vec<String> = joined(vec![named("paper.tax_no", "no", "tax_no"), named("paper.owner", "name", "owner")]).into_iter().collect();
    about.extend(lines(&s(c, "address")));
    about.extend(joined(vec![s(c, "phone"), s(c, "email")]));
    json!({
        "title": title, "lang": w.lang, "number": "", "status": null, "color": c["color"], "logo": c["logo"], "sign": false, "size": c["paper"],
        "company": { "name": c["name"], "lines": about }, "big": null, "to": { "label": "", "name": "", "lines": [] }, "ship": null, "facts": [],
        "columns": [], "rows": [], "sums": [], "notes": [], "sign_label": null, "closing": ""
    })
}

fn customer(w: &Words, kind: &str, who: &Value) -> Value {
    let no = s(who, "tax_no");
    let about: Vec<String> = (!no.is_empty()).then(|| w.t("paper.tax_no", &[("no", no)])).into_iter().chain(lines(&s(who, "bill_to"))).collect();
    json!({ "label": w.p(&format!("to.{kind}")), "name": who["name"], "lines": about })
}

/// The switches of the delivery note and the packing slip: which parts are on, and by what name.
struct Parts<'a>(&'a [Value]);

impl Parts<'_> {
    fn on(&self, key: &str) -> bool {
        self.0.iter().any(|p| p["key"] == key && (p["on"] == true || p["fixed"] == true))
    }

    fn name(&self, key: &str, usual: String) -> String {
        self.0.iter().find(|p| p["key"] == key).map(|p| s(p, "name")).filter(|n| !n.is_empty()).unwrap_or(usual)
    }
}

/// Fields the person added. Short values stand with the dates, long ones have their own paragraph.
fn own_fields(settings: &Value, doc: &Value) -> (Vec<Value>, Vec<Value>) {
    let (mut facts, mut notes) = (vec![], vec![]);
    for f in list(&settings["fields"][doc["kind"].as_str().unwrap_or_default()]) {
        let (name, value) = (s(f, "name"), s(&doc["fields"], &s(f, "name")));
        if f["print"] != true || value.is_empty() {
            continue;
        }
        if value.chars().count() > 30 || value.contains('\n') { notes.push(json!({ "label": name, "text": value })) } else { facts.push(fact(name, value)) }
    }
    (facts, notes)
}

fn note(label: String, text: String) -> Option<Value> {
    (!text.is_empty()).then(|| json!({ "label": label, "text": text }))
}

fn rate(w: &Words, of: &Value) -> String {
    let rate = of["rate"].as_str().or(of["tax_rate"].as_str()).unwrap_or_default();
    let name = of["name"].as_str().filter(|_| of["rate"].is_string()).or(of["tax_name"].as_str()).unwrap_or_default();
    if rate.is_empty() || rate == "0" { name.to_string() } else { format!("{name} {}%", w.number(rate)) }
}

fn quantity(w: &Words, line: &Value) -> String {
    [w.number(&s(line, "qty")), s(line, "unit")].join(" ").trim().to_string()
}

/// The quote or invoice as the customer gets it.
pub fn own(w: &Words, settings: &Value, doc: &Value) -> Value {
    let kind = doc["kind"].as_str().unwrap_or("quote");
    let mut out = sheet(w, settings, w.p(&format!("title.{kind}")));
    let totals = &doc["totals"];
    let n = |key: &str| totals[key].as_i64().unwrap_or(0);
    out["number"] = doc["number"].clone();
    out["sign"] = settings["company"]["sign"].clone();
    out["closing"] = settings["company"]["closing"].clone();
    out["to"] = customer(w, kind, &doc["who"]);
    let ship: Vec<String> = lines(&s(&doc["who"], "ship_to")).collect();
    if !ship.is_empty() && s(&doc["who"], "ship_to") != s(&doc["who"], "bill_to") {
        out["ship"] = json!({ "label": w.p("ship_to"), "lines": ship });
    }
    let (own_facts, own_notes) = own_fields(settings, doc);
    let mut facts = vec![fact(w.p(&format!("date.{kind}")), w.day(&s(doc, "date")))];
    if kind == "invoice" {
        facts.extend(w.terms(&s(doc, "terms")).map(|t| fact(w.p("terms.label"), t)));
    }
    facts.extend(Some(s(doc, "due")).filter(|d| !d.is_empty()).map(|d| fact(w.p(&format!("due.{kind}")), w.day(&d))));
    for (key, label) in [("order_no", "order_no"), ("ref", "ref"), ("staff_name", "staff")] {
        facts.extend(Some(s(doc, key)).filter(|v| !v.is_empty()).map(|v| fact(w.p(label), v)));
    }
    facts.extend(own_facts);
    out["facts"] = json!(facts);

    let rows = list(&doc["lines"]);
    let taxes = list(&totals["taxes"]);
    let off = |l: &Value| !s(l, "discount").trim_matches(['0', '.']).is_empty();
    let (any_off, many_taxes) = (rows.iter().any(off), taxes.len() > 1);
    let mut columns = vec![column("n", "#", false), column("item", w.p("item"), false), column("qty", w.p("qty"), true), column("price", w.p("price"), true)];
    columns.extend(any_off.then(|| column("discount", w.p("discount"), true)));
    columns.extend(many_taxes.then(|| column("tax", w.p("tax"), true)));
    columns.push(column("amount", w.p("amount"), true));
    out["columns"] = json!(columns);
    out["rows"] = numbered(rows, |l| {
        let cut = if !off(l) { String::new() } else if l["discount_kind"] == "amount" { w.price(&s(l, "discount")) } else { format!("{}%", w.number(&s(l, "discount"))) };
        json!({ "qty": quantity(w, l), "price": w.price(&s(l, "price")), "discount": cut, "tax": rate(w, l), "amount": w.amount(l["amount"].as_i64().unwrap_or(0)) })
    }, true);

    let mut sums = vec![sum(w.p("subtotal"), w.amount(n("subtotal")), false)];
    let inclusive = doc["tax_mode"] == "inclusive";
    let discount = (n("discount") != 0).then(|| sum(discount_name(w, doc), w.amount(-n("discount")), false));
    let after = doc["discount_when"] == "after";
    sums.extend(discount.clone().filter(|_| !after));
    if !inclusive {
        sums.extend(taxes.iter().map(|t| sum(rate(w, t), w.amount(t["tax"].as_i64().unwrap_or(0)), false)));
    }
    sums.extend(discount.filter(|_| after));
    sums.extend(rest(w, doc));
    sums.push(sum(w.p("total"), w.money(n("total")), true));
    if inclusive {
        sums.extend(taxes.iter().map(|t| sum(w.t("paper.included", &[("name", rate(w, t))]), w.amount(t["tax"].as_i64().unwrap_or(0)), false)));
    }
    if kind == "invoice" {
        let paid = doc["paid"].as_i64().unwrap_or(0);
        // What the company wrote off stays between it and its books: to the customer it is still open.
        let left = n("total").saturating_sub(paid);
        if paid > 0 {
            sums.push(sum(w.p("paid"), w.amount(-paid), false));
            sums.push(sum(w.p("left"), w.money(left), false));
        }
        out["big"] = fact(w.p("left"), w.money(left));
    }
    out["sums"] = json!(sums);
    let bank = if kind == "invoice" { s(&settings["company"], "bank") } else { String::new() };
    let mut notes = own_notes;
    notes.extend([(w.p("bank"), bank), (w.p("notes"), s(doc, "notes")), (w.p("terms_text"), s(doc, "terms_text"))].into_iter().filter_map(|(l, t)| note(l, t)));
    out["notes"] = json!(notes);
    out
}

fn discount_name(w: &Words, doc: &Value) -> String {
    if doc["discount_kind"] == "percent" && doc["discount_place"] == "doc" { format!("{} {}%", w.p("discount"), w.number(&s(doc, "discount"))) } else { w.p("discount") }
}

/// What is added after the lines and the taxes.
fn rest(w: &Words, doc: &Value) -> Vec<Value> {
    let named = Some(s(doc, "adjust_name")).filter(|n| !n.is_empty()).unwrap_or_else(|| w.p("adjust"));
    [("shipping", w.p("shipping")), ("adjust", named), ("rounding", w.p("rounding"))]
        .into_iter()
        .filter_map(|(key, label)| doc["totals"][key].as_i64().filter(|n| *n != 0).map(|n| sum(label, w.amount(n), false)))
        .collect()
}

/// The rows of the table. Headings are not counted.
fn numbered(rows: &[Value], cells: impl Fn(&Value) -> Value, detail: bool) -> Value {
    let mut n = 0;
    let rows = rows.iter().map(|l| {
        // A line may have a description only.
        let (name, about) = (s(l, "name"), s(l, "detail"));
        let (name, about) = if name.is_empty() { (about, String::new()) } else { (name, about) };
        if l["part"] == true {
            return json!({ "part": true, "cells": { "item": name }, "detail": about });
        }
        n += 1;
        let mut cells = cells(l);
        cells["n"] = json!(n.to_string());
        cells["item"] = json!(name);
        json!({ "part": false, "cells": cells, "detail": if detail { about } else { String::new() } })
    });
    Value::Array(rows.collect())
}

/// Each line's amount without tax, and its part of the tax. Together they are what the document comes to before shipping.
fn supplies(doc: &Value) -> Vec<(i64, i64)> {
    let rows = list(&doc["lines"]);
    let amounts: Vec<i64> = rows.iter().map(|l| l["amount"].as_i64().unwrap_or(0)).collect();
    let discount = doc["totals"]["discount"].as_i64().filter(|_| doc["discount_when"] != "after").unwrap_or(0);
    let mut out: Vec<(i64, i64)> = if discount == 0 { amounts.iter().map(|a| (*a, 0)).collect() } else { amounts.iter().zip(money::share(discount, &amounts)).map(|(a, d)| (a - d, 0)).collect() };
    let mut kinds: Vec<(String, String, i64)> = vec![];
    for t in list(&doc["totals"]["taxes"]) {
        let (name, rate, tax) = (s(t, "name"), s(t, "rate"), t["tax"].as_i64().unwrap_or(0));
        match kinds.iter_mut().find(|k| k.0 == name && k.1 == rate) {
            Some(k) => k.2 += tax,
            None => kinds.push((name, rate, tax)),
        }
    }
    for (name, rate, tax) in kinds {
        let of: Vec<usize> = (0..rows.len()).filter(|i| rows[*i]["part"] != true && s(&rows[*i], "tax_name") == name && s(&rows[*i], "tax_rate") == rate).collect();
        let nets: Vec<i64> = of.iter().map(|i| out[*i].0).collect();
        let mut parts = money::share(tax, &nets);
        let missing = tax - parts.iter().sum::<i64>();
        if let Some(first) = parts.first_mut() {
            *first += missing;
        }
        for (i, part) in of.into_iter().zip(parts) {
            out[i].1 = part;
        }
    }
    if doc["tax_mode"] == "inclusive" {
        for (net, tax) in &mut out {
            *net -= *tax;
        }
    }
    out
}

/// The delivery note, or without amounts the packing slip.
pub fn note_of_goods(w: &Words, settings: &Value, doc: &Value, packing: bool, left: Option<i64>) -> Value {
    let kind = if packing { "packing" } else { "delivery" };
    let parts = Parts(list(&settings[if packing { "columns_packing" } else { "columns_delivery" }]));
    let on = |key: &str| parts.on(key) && !(packing && matches!(key, "price" | "supply" | "tax" | "left"));
    let name = |key: &str, usual: &str| parts.name(key, w.p(usual));
    let mut out = sheet(w, settings, if on("title") { name("title", &format!("title.{kind}")) } else { String::new() });
    let totals = &doc["totals"];
    let n = |key: &str| totals[key].as_i64().unwrap_or(0);
    out["number"] = doc["number"].clone();
    out["sign"] = json!(!packing && settings["company"]["sign"] == true);
    out["closing"] = settings["company"]["closing"].clone();
    out["to"] = customer(w, kind, &doc["who"]);
    out["to"]["label"] = json!(name("bill_to", &format!("to.{kind}")));
    if !on("bill_to") {
        out["to"]["lines"] = json!([]);
    }
    let ship: Vec<String> = lines(&s(&doc["who"], "ship_to")).collect();
    if on("ship_to") && !ship.is_empty() {
        out["ship"] = json!({ "label": name("ship_to", "ship_to"), "lines": ship });
    }
    let (own_facts, own_notes) = own_fields(settings, doc);
    let mut facts = vec![];
    facts.extend(on("date").then(|| fact(name("date", &format!("date.{kind}")), w.day(&s(doc, "date")))));
    facts.extend(Some(s(doc, "ref")).filter(|v| on("ref") && !v.is_empty()).map(|v| fact(name("ref", "ref"), v)));
    facts.extend(Some(s(doc, "staff_name")).filter(|v| !packing && !v.is_empty()).map(|v| fact(w.p("staff"), v)));
    facts.extend(own_facts);
    out["facts"] = json!(facts);

    let mut columns = vec![column("n", "#", false), column("item", name("item", "item"), false), column("qty", name("qty", "qty"), true)];
    for (key, usual) in [("price", "price"), ("supply", "supply"), ("tax", "tax_amount")] {
        columns.extend(on(key).then(|| column(key, name(key, usual), true)));
    }
    out["columns"] = json!(columns);
    let shares = supplies(doc);
    let mut at = shares.iter();
    let rows: Vec<Value> = list(&doc["lines"]).iter().map(|l| { let mut l = l.clone(); l["share"] = json!(at.next().copied().unwrap_or_default()); l }).collect();
    out["rows"] = numbered(&rows, |l| {
        let mut cells = json!({ "qty": quantity(w, l) });
        for (key, value) in [("price", w.price(&s(l, "price"))), ("supply", w.amount(l["share"][0].as_i64().unwrap_or(0))), ("tax", w.amount(l["share"][1].as_i64().unwrap_or(0)))] {
            if on(key) {
                cells[key] = json!(value);
            }
        }
        cells
    }, on("detail"));

    let mut sums = vec![sum(w.p("total_qty"), w.number(&s(totals, "qty")), packing)];
    if on("price") || on("supply") || on("tax") {
        sums.extend(on("supply").then(|| sum(name("supply", "supply"), w.amount(shares.iter().map(|p| p.0).sum()), false)));
        sums.extend(on("tax").then(|| sum(name("tax", "tax_amount"), w.amount(shares.iter().map(|p| p.1).sum()), false)));
        sums.extend((doc["discount_when"] == "after" && n("discount") != 0).then(|| sum(discount_name(w, doc), w.amount(-n("discount")), false)));
        sums.extend(rest(w, doc));
        sums.push(sum(w.p("total"), w.money(n("total")), true));
        sums.extend(left.filter(|_| on("left")).map(|left| sum(name("left", "left"), w.money(left), false)));
    }
    out["sums"] = json!(sums);
    let mut notes = own_notes;
    notes.extend(note(name("notes", "notes"), if on("notes") { s(doc, "notes") } else { String::new() }));
    out["notes"] = json!(notes);
    if on("sign") {
        out["sign_label"] = json!(name("sign", "sign"));
    }
    out
}

/// What is still open on the invoice of a delivery note, or on the invoice itself.
fn left_of(app: &App, doc: &Value) -> Out<Option<i64>> {
    if doc["kind"] == "invoice" {
        return Ok(doc["totals"]["total"].as_i64().map(|total| total - doc["paid"].as_i64().unwrap_or(0)));
    }
    let billed = list(&doc["links"]).iter().find(|l| l["kind"] == "invoice" && l["status"] != "void").and_then(|l| l["id"].as_i64());
    Ok(match billed {
        Some(id) => docs::get_in(&app.db()?, &app.env(), &json!({ "id": id }))?["left"].as_i64(),
        None => None,
    })
}

fn draw(app: &App, w: &Words, settings: &Value, doc: &Value, how: &str) -> Rpc {
    Ok(match (how, doc["kind"].as_str()) {
        ("packing", _) => note_of_goods(w, settings, doc, true, None),
        ("delivery", _) | (_, Some("delivery")) => note_of_goods(w, settings, doc, false, left_of(app, doc)?),
        _ => own(w, settings, doc),
    })
}

/// Made up, for the preview in the settings.
fn sample(w: &Words, settings: &Value, kind: &str) -> Value {
    let p = |key: &str| w.p(&format!("sample.{key}"));
    let one = 10i64.pow(money::digits(&w.code));
    let small = if one == 1 { 1000 } else { 1 };
    let line = |at: &str, qty: &str, price: i64, amount: i64| {
        json!({ "part": false, "name": p(&format!("item{at}")), "detail": p(&format!("detail{at}")), "qty": qty, "unit": p(&format!("unit{at}")), "price": (price * small).to_string(),
            "discount": "0", "discount_kind": "percent", "tax_name": p("tax"), "tax_rate": "10", "amount": amount * small * one })
    };
    let today = dates::today();
    let start = s(&settings["numbers"][kind], "prefix");
    json!({
        "kind": kind, "number": format!("{start}0001"), "date": dates::text(today), "due": dates::text(dates::plus(today, 30)), "terms": "30", "ref": "", "order_no": "",
        "who": { "name": p("customer"), "tax_no": "", "bill_to": p("bill_to"), "ship_to": p("ship_to") }, "tax_mode": "exclusive", "lines": [line("1", "8", 180, 1440), line("2", "1", 360, 360)],
        "notes": p("notes"), "terms_text": "", "fields": {}, "paid": 0,
        "totals": { "subtotal": 1800 * small * one, "discount": 0, "taxes": [{ "name": p("tax"), "rate": "10", "tax": 180 * small * one }], "tax": 180 * small * one, "total": 1980 * small * one, "qty": "9" }
    })
}

pub fn paper(app: &App, a: &Value) -> Rpc {
    let settings = settings(app)?;
    let w = Words::new(app, &settings);
    if let Some(what) = a["sample"].as_str() {
        let kind = if matches!(what, "quote" | "delivery") { what } else { "invoice" };
        let how = if what == "packing" { what } else { "own" };
        return draw(app, &w, &settings, &sample(&w, &settings, if how == "packing" { "delivery" } else { kind }), how);
    }
    let how = a["as"].as_str().unwrap_or("own");
    if a["doc"].is_object() {
        let doc = docs::calc(app, &json!({ "doc": a["doc"] }))?["doc"].take();
        return draw(app, &w, &settings, &doc, how);
    }
    let doc = docs::get_in(&app.db()?, &app.env(), a)?;
    let mut out = draw(app, &w, &settings, &doc, how)?;
    if how == "own" {
        out["status"] = doc["status"].clone();
    }
    Ok(out)
}

/// What the customer paid, and for which invoices.
fn receipt(w: &Words, settings: &Value, p: &Value) -> Value {
    let mut out = sheet(w, settings, w.p("title.receipt"));
    let typed = |key: &str| money::parse(&s(p, key), money::digits(&w.code)).unwrap_or(0);
    let (amount, withheld, left) = (typed("amount"), typed("withheld"), p["left"].as_i64().unwrap_or(0));
    out["number"] = p["number"].clone();
    out["sign"] = settings["company"]["sign"].clone();
    out["closing"] = settings["company"]["closing"].clone();
    out["to"] = json!({ "label": w.p("to.receipt"), "name": p["customer_name"], "lines": [] });
    out["big"] = fact(w.p("received"), w.money(amount));
    let mut facts = vec![fact(w.p("date.receipt"), w.day(&s(p, "date")))];
    for (key, label) in [("method_name", "method"), ("ref", "ref")] {
        facts.extend(Some(s(p, key)).filter(|v| !v.is_empty()).map(|v| fact(w.p(label), v)));
    }
    out["facts"] = json!(facts);
    let allocs = list(&p["allocs"]);
    if !allocs.is_empty() {
        out["columns"] = json!([column("item", w.p("bill_number"), false), column("date", w.p("date.invoice"), false), column("total", w.p("billed"), true), column("amount", w.p("applied"), true)]);
        let row = |a: &Value| json!({ "part": false, "detail": "", "cells": { "item": a["number"], "date": w.day(&s(a, "date")), "total": w.amount(a["total"].as_i64().unwrap_or(0)), "amount": w.amount(a["amount"].as_i64().unwrap_or(0)) } });
        out["rows"] = allocs.iter().map(row).collect();
    }
    let mut sums = vec![sum(w.p("received"), w.money(amount), true)];
    sums.extend((withheld != 0).then(|| sum(w.p("withheld"), w.amount(withheld), false)));
    sums.extend((left != 0).then(|| sum(w.p("credit"), w.amount(left), false)));
    out["sums"] = json!(sums);
    out
}

/// What a customer was billed and paid in some time, with the balance after each.
fn statement(w: &Words, settings: &Value, r: &Value) -> Value {
    let mut out = sheet(w, settings, w.p("title.statement"));
    let n = |key: &str| r[key].as_i64().unwrap_or(0);
    out["to"] = customer(w, "statement", &r["who"]);
    out["to"]["name"] = r["customer_name"].clone();
    out["facts"] = json!([fact(w.p("period"), format!("{} – {}", w.day(&s(r, "from")), w.day(&s(r, "to"))))]);
    let (label, closing) = if n("closing") < 0 { (w.p("ahead"), -n("closing")) } else { (w.p("closing"), n("closing")) };
    out["big"] = fact(label.clone(), w.money(closing));
    out["columns"] = json!([column("date", w.p("date.delivery"), false), column("item", w.p("what"), false), column("charge", w.p("charge"), true), column("paid", w.p("payment"), true), column("balance", w.p("balance"), true)]);
    let mut balance = n("opening");
    let part = |v: &Value| v.as_i64().unwrap_or(0);
    let shown = |n: i64| if n == 0 { String::new() } else { w.amount(n) };
    out["rows"] = list(&r["rows"]).iter().map(|row| {
        let opening = row["kind"] == "opening";
        if !opening {
            balance += part(&row["charge"]) - part(&row["paid"]);
        }
        let what = [w.p(&format!("kind.{}", s(row, "kind"))), s(row, "number")].join(" ").trim().to_string();
        // Why something was written off is for the company alone.
        let detail = if row["kind"] == "lost" { String::new() } else { s(row, "detail") };
        json!({ "part": false, "detail": detail, "cells": { "date": w.day(&s(row, "date")), "item": what, "charge": if opening { String::new() } else { shown(part(&row["charge"])) }, "paid": if opening { String::new() } else { shown(part(&row["paid"])) }, "balance": w.amount(balance) } })
    }).collect();
    out["sums"] = json!([sum(w.p("opening"), w.amount(n("opening")), false), sum(w.p("charge"), w.amount(n("charged")), false), sum(w.p("payment"), w.amount(-n("received")), false), sum(label, w.money(closing), true)]);
    out
}

/// A report as a table, for the company itself.
fn report_sheet(w: &Words, settings: &Value, name: &str, r: &Value) -> Value {
    let mut out = sheet(w, settings, w.t(&format!("report.{name}"), &[]));
    out["logo"] = json!(false);
    out["company"]["lines"] = json!([]);
    out["wide"] = json!(true);
    let day = |key: &str| Some(s(&r["params"], key)).filter(|d| !d.is_empty()).map(|d| w.day(&d));
    let when = match (day("from"), day("to"), day("at")) {
        (None, None, None) => None,
        (None, None, Some(at)) => Some(fact(w.p("at"), at)),
        (from, to, _) => Some(fact(w.p("period"), format!("{} – {}", from.unwrap_or_default(), to.unwrap_or_default()))),
    };
    out["facts"] = Value::Array(when.into_iter().collect());
    let columns = list(&r["columns"]);
    out["columns"] = columns.iter().map(|c| column(&s(c, "key"), s(c, "title"), matches!(c["kind"].as_str(), Some("money" | "number" | "percent")))).collect();
    let cells = |of: &Value| -> Value { columns.iter().map(|c| (s(c, "key"), json!(cell(w, &s(c, "kind"), &of[s(c, "key")])))).collect::<plugin_kit::serde_json::Map<_, _>>().into() };
    out["rows"] = list(&r["rows"]).iter().map(|row| json!({ "part": false, "detail": "", "cells": cells(&row["cells"]) })).collect();
    if r["totals"].as_object().is_some_and(|t| !t.is_empty()) {
        out["foot"] = cells(&r["totals"]);
        if let Some(first) = columns.first().filter(|c| s(&out["foot"], &s(c, "key")).is_empty()) {
            out["foot"][s(first, "key")] = json!(w.t("report.total", &[]));
        }
    }
    out
}

/// A value of a report as a person reads it.
pub fn cell(w: &Words, kind: &str, v: &Value) -> String {
    match (kind, v) {
        (_, Value::Null) => String::new(),
        ("money", v) => v.as_i64().map(|n| w.amount(n)).unwrap_or_default(),
        ("day", v) => w.day(v.as_str().unwrap_or_default()),
        ("status", v) => v.as_str().filter(|v| !v.is_empty()).map(|v| w.t(&format!("st.{v}"), &[])).unwrap_or_default(),
        ("percent", v) => format!("{}%", w.number(&plain(v))),
        ("number", v) => w.number(&plain(v)),
        (_, v) => plain(v),
    }
}

pub fn plain(v: &Value) -> String {
    v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, String::from)
}

/// The papers to print, each with the name of its file.
pub fn papers(app: &App, a: &Value) -> Out<Vec<(String, Value)>> {
    let settings = settings(app)?;
    let w = Words::new(app, &settings);
    let ids = || -> Out<Vec<i64>> {
        let ids: Vec<i64> = list(&a["ids"]).iter().filter_map(Value::as_i64).chain(a["id"].as_i64()).collect();
        match ids.len() {
            0 => Err(user("error.failed")),
            n if n > MOST => Err(user("error.pdf_many")),
            _ => Ok(ids),
        }
    };
    Ok(match a["what"].as_str() {
        Some("docs") => {
            let how = a["as"].as_str().unwrap_or("own");
            ids()?.into_iter().map(|id| {
                let doc = docs::get_in(&app.db()?, &app.env(), &json!({ "id": id }))?;
                let paper = draw(app, &w, &settings, &doc, how)?;
                let kind = if matches!(how, "delivery" | "packing") { how } else { doc["kind"].as_str().unwrap_or("quote") };
                Ok((format!("{} {}", w.p(&format!("title.{kind}")), s(&doc, "number")), paper))
            }).collect::<Out<_>>()?
        }
        Some("receipt") => ids()?.into_iter().map(|id| {
            let p = pays::get_in(&app.db()?, &app.env(), &json!({ "id": id }))?;
            Ok((w.t("paper.file.receipt", &[("number", s(&p, "number"))]), receipt(&w, &settings, &p)))
        }).collect::<Out<_>>()?,
        Some("statement") => {
            let mut params = a["params"].clone();
            if params["customer"].is_null() {
                params["customer"] = a["id"].clone();
            }
            let r = report::statement(app, &params)?;
            vec![(w.t("paper.file.statement", &[("name", s(&r, "customer_name"))]), statement(&w, &settings, &r))]
        }
        Some("report") => {
            let own = Words::own(app, &settings);
            let r = report::run(app, &a["params"])?;
            let name = Some(s(&r, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| s(&a["params"], "name"));
            vec![(own.t(&format!("report.{name}"), &[]), report_sheet(&own, &settings, &name, &r))]
        }
        _ => return Err(user("error.failed")),
    })
}

pub fn pdf(app: &App, a: &Value) -> Rpc {
    files::sweep(app)?;
    let sheets = papers(app, a)?;
    let files = if a["merged"] == true && sheets.len() > 1 {
        let words = Words::new(app, &settings(app)?);
        let first = s(&sheets[0].1, "title");
        let alike = sheets.iter().all(|(_, p)| p["title"] == sheets[0].1["title"]) && !first.is_empty();
        let n = sheets.len().to_string();
        let name = if alike { words.t("paper.file.merged", &[("kind", first), ("n", n)]) } else { words.t("paper.file.many", &[("n", n)]) };
        let all: Vec<Value> = sheets.into_iter().map(|(_, p)| p).collect();
        vec![pdf::save(app, &name, &all)?]
    } else {
        sheets.into_iter().map(|(name, paper)| pdf::save(app, &name, &[paper])).collect::<Out<_>>()?
    };
    if a["what"] == "docs" {
        app.write(|c| {
            for id in list(&a["ids"]).iter().filter_map(Value::as_i64).chain(a["id"].as_i64()) {
                store::event(c, "doc", id, "pdf", json!({ "as": a["as"].as_str().unwrap_or("own") }))?;
            }
            Ok(Value::Null)
        })?;
    }
    Ok(json!({ "files": files }))
}
