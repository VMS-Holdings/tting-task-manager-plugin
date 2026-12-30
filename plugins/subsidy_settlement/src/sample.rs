//! A made-up project to look around in, with something for most of the rules to find. It is a project of its own, so
//! removing it leaves the person's own ones alone.
use crate::budget::{self, Budget};
use crate::checks::{self, RULES};
use crate::rpc::{Out, user};
use crate::text::Say;
use crate::util::comma;
use crate::{expense, files, project, review, util};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;

/// In January and February last year's project is the one being settled.
pub fn year_of(today: &str) -> i64 {
    let (year, month) = (today[..4].parse::<i64>().unwrap_or(2000), &today[5..7]);
    if month >= "03" { year } else { year - 1 }
}

fn shares(n: i64) -> Value {
    let part = n / 5;
    json!({ "national": n - 2 * part, "metro": part, "own": part })
}

struct One {
    value: Value,
    docs: Vec<&'static str>,
}

fn all(say: Say, y: i64, item: &HashMap<&str, i64>) -> Vec<One> {
    let t = |k: &str| say.t(&format!("sample.{k}"));
    let day = |m: i64, d: i64| format!("{y}-{m:02}-{d:02}");
    let next = |m: i64, d: i64| format!("{}-{m:02}-{d:02}", y + 1);
    let mut out: Vec<One> = vec![];
    let mut vendors: Vec<String> = vec![];
    // Everything not said here: an invoice with a full number, paid the same day to the vendor's own account.
    let mut add = |code: &str, purpose: String, vendor: String, date: String, supply: i64, vat: i64, more: Value, docs: Vec<&'static str>| {
        let n = out.len() + 1;
        if !vendors.contains(&vendor) {
            vendors.push(vendor.clone());
        }
        let no = vendors.iter().position(|v| *v == vendor).unwrap_or(0) + 1;
        let kind = more["kind"].as_str().unwrap_or("etax");
        let person = more["person"] == true;
        let or = |k: &str, first: Value| if more[k].is_null() { first } else { more[k].clone() };
        let number = if kind == "other" { String::new() } else { format!("{}{n:016}", date.replace('-', "")) };
        let mut line = json!({ "line_id": item[code], "supply": supply, "vat": vat, "auto": true });
        if !more["exec"].is_null() {
            line["auto"] = json!(false);
            line["funds"] = shares(more["exec"].as_i64().unwrap_or(0));
        }
        let value = json!({
            "purpose": purpose, "vendor": vendor, "vendor_type": if person { "person" } else { "corp" }, "biz_no": if person { String::new() } else { format!("000-00-{no:05}") },
            "sector": or("sector", json!("")), "pay_method": if kind == "card" { "card" } else { "vendor" }, "holder": if kind == "card" { json!("") } else { or("holder", json!(vendor)) },
            "paid": date, "withholding": or("withholding", json!(0)), "lines": [line],
            "evidence": { "kind": kind, "number": or("number", json!(number)), "date": date, "issued": or("issued", json!("")), "amount": or("amount", json!(supply + vat)), "subs": or("subs", json!([])) },
        });
        out.push(One { value, docs });
    };
    let month = |k: &str, m: i64| say.with(&format!("sample.{k}"), &[("m", m.to_string())]);
    for m in 3..=12 {
        let last = if m == 11 { "income_report" } else { "withholding_receipt" };
        add("110-01", month("pay", m), t("pay_to"), day(m, 25), 1_840_000, 0, json!({ "kind": "other", "person": true, "subs": ["withholding_receipt"], "withholding": 60_720 }), vec!["approval", last]);
    }
    for m in 3..=12 {
        let more = match m {
            6 => json!({ "number": format!("{y}0628000000000000014") }),
            12 => json!({ "issued": next(1, 4) }),
            _ => json!({}),
        };
        add("210-07", month("rent", m), t("rent_to"), day(m, if m == 12 { 31 } else { 28 }), 1_100_000, 110_000, more, vec!["approval"]);
    }
    let trip = |sub: &str| json!({ "kind": "other", "person": true, "subs": [sub] });
    add("220-01", t("trip1"), t("p1"), day(4, 14), 900_000, 0, trip("travel"), vec!["approval"]);
    add("220-01", t("trip2"), t("p2"), day(5, 20), 850_000, 0, json!({ "kind": "other", "person": true, "subs": ["travel"], "amount": 895_000 }), vec!["approval"]);
    add("220-01", t("trip3"), t("p3"), day(9, 9), 950_000, 0, trip("etc"), vec!["approval"]);
    add("220-01", t("trip4"), t("p4"), day(10, 16), 800_000, 0, trip("travel"), vec![]);
    let use_docs = || vec!["approval", "quote"];
    add("210-01", t("design"), t("design_to"), day(4, 20), 500_000, 50_000, json!({}), use_docs());
    for k in ["print1", "print2"] {
        add("210-01", t(k), t("print_to"), day(5, 12), 300_000, 30_000, json!({ "number": format!("{y}05120000000000000026") }), use_docs());
    }
    add("210-01", t("stationery"), t("stationery_to"), day(6, 5), 1_200_000, 120_000, json!({ "holder": t("stationery_holder") }), use_docs());
    add("210-01", t("book"), t("book_to"), day(7, 3), 9_100_000, 910_000, json!({}), use_docs());
    add("210-01", t("snack"), t("snack_to"), day(8, 21), 818_182, 81_818, json!({ "kind": "card", "number": "30214471", "exec": 900_000 }), use_docs());
    add("210-01", t("party"), t("party_to"), day(9, 15), 100_000, 0, json!({ "kind": "card", "number": "30219902", "sector": t("party_sector") }), use_docs());
    add("210-01", t("late"), t("design_to"), next(1, 2), 900_000, 90_000, json!({}), use_docs());
    out
}

/// Opens the sample, and makes it first when it is not there.
pub fn load(c: &Connection, data: &Path, today: &str, say: Say) -> Out<Value> {
    if let Some(id) = project::sample_id(c)? {
        project::open(c, id)?;
        return Ok(json!({ "id": id, "added": false }));
    }
    let y = year_of(today);
    let t = |k: &str| say.t(&format!("sample.{k}"));
    let made = project::save(
        c,
        &json!({ "name": t("project"), "purpose": t("about"), "year": y, "start": format!("{y}-03-01"), "end": format!("{y}-12-31"), "taxed": true,
            "funds": [{ "kind": "national", "total": 30_000_000 }, { "kind": "metro", "total": 10_000_000 }, { "kind": "own", "total": 10_000_000 }] }),
        true,
        say,
    )?;
    let id = made["id"].as_i64().ok_or_else(|| user("error.failed"))?;
    let reload = || Budget::load(c, project::get(c, id)?.ok_or_else(|| user("error.failed"))?);
    let b = reload()?;
    project::save_settle(c, &b.project, &json!({ "interest": 50_000 }))?;
    checks::confirm(c, id, &RULES.map(|(rule, _)| rule))?;

    let std = budget::standard(say);
    let line = |code: &str, base: i64| {
        let s = std.iter().find(|s| code.starts_with(&s.code));
        let name = s.and_then(|s| s.items.iter().find(|(c, _)| c == code)).map_or(code, |(_, n)| n);
        json!({ "code": code, "category": s.map_or(code, |s| &s.name), "item": name, "base": shares(base) })
    };
    let codes = ["110-01", "210-01", "210-07", "220-01"];
    let saved = budget::save_lines(c, &b, &json!({ "lines": [line(codes[0], 20_000_000), line(codes[1], 11_000_000), line(codes[2], 15_000_000), line(codes[3], 4_000_000)] }), say)?;
    let item: HashMap<&str, i64> = codes.into_iter().zip(crate::rpc::ids(&saved["ids"])).collect();
    let less = json!({ "national": -600_000, "metro": -200_000, "own": -200_000 });
    let rows = json!([{ "line_id": item[codes[2]], "delta": less }, { "line_id": item[codes[1]], "delta": shares(1_000_000) }]);
    budget::save_change(c, &reload()?, &json!({ "reason": t("change"), "state": "approved", "date": format!("{y}-07-10"), "rows": rows }), 30)?;

    let b = reload()?;
    let of = all(say, y, &item);
    let values: Vec<Value> = of.iter().map(|x| x.value.clone()).collect();
    let ids = expense::add(c, &b, &values, "me", "", say)?;
    let failed = |e: std::io::Error| {
        eprintln!("sample: {e}");
        user("error.storage")
    };
    std::fs::create_dir_all(data.join("files")).map_err(failed)?;
    let mut n = 0;
    for (x, e) in of.iter().zip(&ids) {
        let word = |k: &str| x.value[k].as_str().unwrap_or_default().to_string();
        let date = x.value["evidence"]["date"].as_str().unwrap_or_default();
        for label in &x.docs {
            n += 1;
            let name = say.t(&format!("label.{label}"));
            let vars = [("label", name.clone()), ("purpose", word("purpose")), ("vendor", word("vendor")), ("date", date.to_string()), ("amount", comma(x.value["evidence"]["amount"].as_i64().unwrap_or(0))), ("n", n.to_string())];
            let body = say.with("sample.file_body", &vars);
            let path = format!("files/{}", util::batch());
            std::fs::write(data.join(&path), &body).map_err(failed)?;
            let title = format!("{}.txt", say.with("sample.file", &[("purpose", word("purpose")), ("label", name)]));
            let file = files::add(c, id, &title, body.len() as i64, &util::sha(body.as_bytes()), &path, label)?;
            c.execute("INSERT INTO expense_files (expense_id, file_id) VALUES (?1, ?2)", params![e, file["id"].as_i64()])?;
        }
        let state = if date <= format!("{y}-08-31").as_str() { "submitted" } else if date <= format!("{y}-10-31").as_str() { "ready" } else { "draft" };
        c.execute("UPDATE expenses SET state = ?2, submitted_on = ?3 WHERE id = ?1", params![e, state, if state == "submitted" { date } else { "" }])?;
    }
    let on = format!("{y}-05-02");
    expense::save_refund(c, &b, &json!({ "expense_id": ids[24], "supply": 200_000, "vat": 20_000, "reason": t("design_back"), "date": on, "received": on }), "me")?;
    review::save(c, id, &json!({ "expense_id": ids[21], "state": "requested", "disallowed": 45_000, "content": t("review"), "date": format!("{y}-11-20") }), "me")?;
    Ok(json!({ "id": id, "added": true }))
}

pub fn clear(c: &Connection, data: &Path) -> Out<Value> {
    while let Some(id) = project::sample_id(c)? {
        project::delete(c, id, data)?;
    }
    Ok(json!({}))
}
