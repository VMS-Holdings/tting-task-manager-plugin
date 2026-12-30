//! The tables as spreadsheets, made below `out/` for the app to save.
use crate::budget::Budget;
use crate::calc::FUNDS;
use crate::checks::{self, Book};
use crate::expense::{KINDS as EVIDENCE, PAYS, VENDOR_TYPES};
use crate::rpc::{Out, bad};
use crate::text::Say;
use crate::xlsx::{self, Cell, Sheet};
use crate::{files, import, report, util};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;

fn words(v: &Value) -> Cell {
    v.as_str().filter(|s| !s.is_empty()).map_or(Cell::Empty, |s| Cell::Text(s.into()))
}

fn won(v: &Value) -> Cell {
    v.as_i64().map_or(Cell::Empty, Cell::Won)
}

fn percent(v: &Value) -> Cell {
    v.as_f64().map_or(Cell::Empty, |n| Cell::Rate(n / 100.0))
}

fn said(s: impl Into<String>) -> Cell {
    Cell::Text(s.into())
}

fn heads(say: Say, cols: &[&str]) -> Vec<String> {
    cols.iter().map(|c| say.t(&format!("col.{c}"))).collect()
}

fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// The item of a row, or that none was chosen.
fn item(v: &Value, say: Say) -> String {
    v["item"].as_str().filter(|s| !s.is_empty()).map_or_else(|| say.t("report.no_line"), String::from)
}

fn table(c: &Connection, book: &Book, kind: &str, only: bool, say: Say) -> Out<Sheet> {
    let r = report::make(c, book, kind, only, say)?;
    let total = || say.t("col.total");
    let mut s = Sheet { name: say.t(&format!("report.{kind}")), notes: vec![say.t("foot")], ..Default::default() };
    match kind {
        "summary" => {
            let of: Vec<&str> = (0..FUNDS.len()).filter(|i| rows(&r["rows"]).any(|x| rows(&x["funds"]).any(|f| f["fund"] == FUNDS[*i]))).map(|i| FUNDS[i]).collect();
            s.head = heads(say, &["category", "item"]);
            s.head.extend(of.iter().map(|k| say.t(&format!("fund.{k}"))));
            s.head.extend(heads(say, &["budget", "exec", "left", "rate"]));
            let mut sums = vec![0; of.len()];
            for x in rows(&r["rows"]) {
                let mut row = vec![words(&x["category"]), said(item(x, say))];
                for (n, k) in of.iter().enumerate() {
                    let budget = rows(&x["funds"]).find(|f| f["fund"] == *k).and_then(|f| f["budget"].as_i64()).unwrap_or(0);
                    sums[n] += budget;
                    row.push(Cell::Won(budget));
                }
                row.extend([won(&x["budget"]), won(&x["exec"]), won(&x["left"]), percent(&x["rate"])]);
                s.rows.push(row);
            }
            let t = &r["total"];
            let mut last = vec![said(total()), Cell::Empty];
            last.extend(sums.into_iter().map(Cell::Won));
            last.extend([won(&t["budget"]), won(&t["exec"]), won(&t["left"]), percent(&t["rate"])]);
            (s.bold, s.merge) = (vec![s.rows.len()], vec![0]);
            s.rows.push(last);
        }
        "daily" => {
            s.head = heads(say, &["category", "item", "date", "vendor", "exec", "refund", "purpose"]);
            s.merge = vec![0, 1];
            for g in rows(&r["groups"]) {
                let name = item(g, say);
                for x in rows(&g["rows"]) {
                    let refund = x["refund"].as_i64().filter(|n| *n > 0).map_or(Cell::Empty, Cell::Won);
                    s.rows.push(vec![words(&g["category"]), said(&name), words(&x["date"]), words(&x["vendor"]), won(&x["exec"]), refund, words(&x["purpose"])]);
                }
                s.bold.push(s.rows.len());
                s.rows.push(vec![words(&g["category"]), said(format!("{name} {}", say.t("col.subtotal"))), Cell::Empty, Cell::Empty, won(&g["subtotal"]), Cell::Empty, Cell::Empty]);
            }
            s.bold.push(s.rows.len());
            s.rows.push(vec![said(total()), Cell::Empty, Cell::Empty, Cell::Empty, won(&r["total"]), Cell::Empty, Cell::Empty]);
        }
        "index" => {
            s.head = heads(say, &["no", "date", "category", "item", "vendor", "purpose", "exec", "kind", "number", "files", "missing"]);
            for x in rows(&r["rows"]) {
                let names = rows(&x["files"]).filter_map(|f| f["name"].as_str()).collect::<Vec<_>>().join("\n");
                let missing = rows(&x["missing"]).filter_map(Value::as_str).map(|l| say.t(&format!("label.{l}"))).collect::<Vec<_>>().join(", ");
                s.rows.push(vec![
                    words(&x["no"]), words(&x["date"]), words(&x["category"]), said(item(x, say)), words(&x["vendor"]), words(&x["purpose"]), won(&x["exec"]),
                    said(say.name("evidence", x["kind"].as_str().unwrap_or_default())), words(&x["number"]), said(names), said(missing),
                ]);
            }
        }
        "funds" => {
            s.head = heads(say, &["fund", "plan", "plan_rate", "exec", "left", "delta", "fixed", "fixed_left"]);
            for x in rows(&r["rows"]) {
                let name = say.t(&format!("fund.{}", x["fund"].as_str().unwrap_or_default()));
                s.rows.push(vec![said(name), won(&x["plan"]), percent(&x["plan_rate"]), won(&x["exec"]), won(&x["left"]), won(&x["delta"]), won(&x["fixed"]), won(&x["fixed_left"])]);
            }
            let t = &r["total"];
            s.bold = vec![s.rows.len()];
            s.rows.push(vec![said(total()), won(&t["plan"]), Cell::Empty, won(&t["exec"]), won(&t["left"]), Cell::Empty, Cell::Empty, Cell::Empty]);
            s.notes.insert(0, format!("{}: {}", say.t("report.estimate"), say.t("report.estimate_help")));
        }
        _ => {
            s.head = vec![s.name.clone(), say.t("won")];
            let mut put = |label: String, v: &Value, strong: bool| {
                if strong {
                    s.bold.push(s.rows.len());
                }
                s.rows.push(vec![said(label), won(v)]);
            };
            let x = &r["settle"];
            for (k, v) in [("planned", &r["planned"]), ("exec", &r["exec"]), ("carry_in", &x["carry_in"]), ("carry_in_used", &x["carry_in_used"])] {
                put(say.t(&format!("settle.{k}")), v, false);
            }
            put(say.t("settle.left"), &r["left"], true);
            for k in ["interest", "income", "carry_out"] {
                put(say.t(&format!("settle.{k}")), &x[k], false);
            }
            put(say.t("settle.target"), &r["target"], true);
            for k in ["grant", "local", "own"] {
                put(say.with("report.of", &[("name", say.t(&format!("report.part_{k}")))]), &r["parts"][k], false);
            }
            put(say.t("settle.disallowed"), &r["disallowed"], false);
            let mut notes = vec![say.t("settle.estimate")];
            notes.extend(["negative", "audit"].iter().filter(|k| r[**k] == true).map(|k| say.t(&format!("settle.{k}"))));
            s.notes.splice(0..0, notes);
        }
    }
    Ok(s)
}

/// What looks used twice or left out, with what was done about it.
fn suspects(book: &Book, only: bool, say: Say) -> Sheet {
    let shown: std::collections::HashSet<i64> = report::chosen(book, only).iter().map(|e| e.id).collect();
    let mut s = Sheet { name: say.t("report.found"), head: heads(say, &["rule", "why", "vendor", "date", "purpose", "exec", "state"]), notes: vec![say.t("foot")], ..Default::default() };
    s.head.push(say.t("card.note"));
    for f in checks::run(book, say).iter().filter(|f| f.group == "dup" || f.group == "missing") {
        for e in f.expenses.iter().filter(|id| shown.contains(id)).filter_map(|id| book.get(*id)) {
            let state = say.t(if f.acted { "check.acted" } else { "check.need" });
            let note = f.json(book)["note"].as_str().unwrap_or_default().to_string();
            s.rows.push(vec![said(say.t(&format!("rule.{}.name", f.rule))), said(&f.text), said(&e.vendor), said(&e.evidence.date), said(&e.purpose), Cell::Won(e.exec()), said(state), said(note)]);
        }
    }
    s
}

fn checklist(c: &Connection, book: &Book, month: &str, say: Say) -> Out<Sheet> {
    let r = checks::checklist(c, book, month, say)?;
    let word = |k: &str| say.t(&format!("checklist.{k}"));
    let mut s = Sheet { name: say.t("report.checklist"), head: vec![word("item"), word("auto"), word("result"), word("action")], ..Default::default() };
    for x in rows(&r["rows"]) {
        let result = x["result"].as_str().filter(|k| !k.is_empty()).map_or(Cell::Empty, |k| said(say.t(&format!("result.{k}"))));
        s.rows.push(vec![said(word(x["item"].as_str().unwrap_or_default())), won(&x["auto"]), result, words(&x["action"])]);
    }
    let text = |k: &str| r[k].as_str().unwrap_or_default().to_string();
    s.notes = vec![format!("{}: {}", word("month"), text("month")), format!("{}: {}", word("date"), text("date")), say.t("foot")];
    Ok(s)
}

/// A sheet that tells what goes where, and the table to fill in with one made-up row.
fn template(b: &Budget, say: Say) -> Vec<Sheet> {
    let names = |group: &str, all: &[&str]| all.iter().map(|k| say.t(&format!("{group}.{k}"))).collect::<Vec<_>>().join(", ");
    let cols = import::cols(&b.project, say);
    let mut guide = Sheet { name: say.t("bulk.guide"), head: vec![say.t("bulk.guide_col"), say.t("bulk.guide_must"), say.t("bulk.guide_how")], notes: vec![say.t("bulk.guide_note")], ..Default::default() };
    for (col, title) in &cols {
        let how = match col.as_str() {
            "group" => say.t("bulk.guide_group"),
            "kind" => names("evidence", &EVIDENCE),
            "vendor_type" => names("vendor_type", &VENDOR_TYPES),
            "pay_method" => names("pay", &PAYS),
            "date" | "issued" | "paid" => say.t("bulk.guide_date"),
            "item" => b.lines.iter().map(|l| l.item.as_str()).collect::<Vec<_>>().join(", "),
            "category" => b.lines.iter().map(|l| l.category.as_str()).fold(vec![], |mut all: Vec<&str>, c| { if !all.contains(&c) { all.push(c) } all }).join(", "),
            k if k.starts_with("fund_") => say.t("bulk.guide_fund"),
            k if import::MONEY.contains(&k) => say.t("bulk.guide_money"),
            _ => String::new(),
        };
        let must = if import::MUST.contains(&col.as_str()) { said("*") } else { Cell::Empty };
        guide.rows.push(vec![said(title), must, said(how)]);
    }
    let year = &b.project.start[..4];
    let line = b.lines.first();
    let row = cols
        .iter()
        .map(|(col, _)| match col.as_str() {
            "group" => said(say.t("sample.tag")),
            "purpose" | "goods" => said(say.t("sample.stationery")),
            "kind" => said(say.t("evidence.etax")),
            "number" => said(format!("{year}0605{:016}", 0)),
            "date" | "paid" => said(format!("{year}-06-05")),
            "vendor" | "holder" => said(say.t("sample.stationery_to")),
            "vendor_type" => said(say.t("vendor_type.corp")),
            "pay_method" => said(say.t("pay.vendor")),
            "category" => line.map_or(Cell::Empty, |l| said(&l.category)),
            "item" => line.map_or(Cell::Empty, |l| said(&l.item)),
            "supply" => Cell::Won(100_000),
            "vat" => Cell::Won(10_000),
            "amount" => Cell::Won(110_000),
            _ => Cell::Empty,
        })
        .collect();
    let head = cols.iter().map(|(col, title)| format!("{title}{}", if import::MUST.contains(&col.as_str()) { "*" } else { "" })).collect();
    vec![guide, Sheet { name: say.t("bulk.title"), head, rows: vec![row], ..Default::default() }]
}

/// Answers `{file, name}`, the file below the plugin's data folder.
pub fn make(c: &Connection, data: &Path, book: &Book, v: &Value, say: Say) -> Out<Value> {
    let kind = v["kind"].as_str().unwrap_or_default();
    let only = v["only_submitted"] == true;
    let (title, sheets) = match kind {
        "all" => {
            let mut all = report::KINDS.iter().map(|k| table(c, book, k, only, say)).collect::<Out<Vec<_>>>()?;
            all.push(suspects(book, only, say));
            (say.t("report.file_all"), all)
        }
        "findings" => (say.t("report.found"), vec![suspects(book, only, say)]),
        "checklist" => (say.t("report.checklist"), vec![checklist(c, book, v["month"].as_str().unwrap_or_default(), say)?]),
        "template" => (say.t("bulk.title"), template(&book.budget, say)),
        k if report::KINDS.contains(&k) => (say.t(&format!("report.{k}")), vec![table(c, book, k, only, say)?]),
        _ => return Err(bad("choice", "kind")),
    };
    let name = xlsx::safe_name(&format!("{}_{title}_{}.xlsx", book.budget.project.name, util::today().replace('-', "")));
    let (file, path) = files::out_path(data, &name)?;
    xlsx::write(&path, &sheets)?;
    Ok(json!({ "file": file, "name": name }))
}
