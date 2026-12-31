//! Workbooks, CSV and PDF for other programs, and the mark on what went out.
use crate::app::{Act, App, Log};
use crate::files::{self, Book, Cell};
use crate::journal::{self, Entry};
use crate::limits;
use crate::model::{self, Expense, Report};
use crate::receipts;
use crate::rpc::{Out, Rpc, user};
use crate::state::View;
use crate::tools::{done as done_with, tell};
use crate::{db, money, setup};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::collections::HashMap;

const PAGES_MAX: usize = 200;

struct Sheets<'a> {
    a: &'a Act<'a>,
    v: &'a View,
    digits: u32,
}

impl Sheets<'_> {
    fn t(&self, key: &str) -> String {
        self.a.env.t(key, &[])
    }

    fn money(&self, n: i64) -> Cell {
        Cell::Money(n, self.digits)
    }

    fn text(&self, t: &str) -> Cell {
        Cell::Text(t.into())
    }

    /// Numbers of slips: the day, and the place among all slips of that day.
    fn slips(&self) -> HashMap<i64, String> {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        journal::approved(&self.v.d)
            .into_iter()
            .filter(|e| e.frozen["pay"].as_i64().unwrap_or(0) > 0)
            .map(|e| {
                let n = seen.entry(&e.date).or_default();
                *n += 1;
                (e.id, format!("{}-{n}", e.date.replace('-', "")))
            })
            .collect()
    }

    fn journal(&self, entries: &[Entry<'_>]) -> Book {
        let heads = ["sheet.slip", "col.date", "sheet.side", "col.code", "sheet.account", "sheet.partner", "col.biz_no", "sheet.text", "sheet.debit", "sheet.credit", "col.report", "col.submitter"];
        let slips = self.slips();
        let mut rows = vec![];
        for x in entries {
            let e = x.e;
            let r = e.report.and_then(|r| self.v.d.report(r));
            let what = [e.shop.as_str(), e.memo.as_str()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" ");
            let mut row = |side: &str, code: &str, name: &str, debit: Option<i64>, credit: Option<i64>| {
                let amount = |n: Option<i64>| n.map_or(Cell::Text(String::new()), |n| self.money(n));
                rows.push(vec![
                    self.text(slips.get(&e.id).map_or("", |s| s)),
                    self.text(&e.date),
                    self.text(&self.t(side)),
                    self.text(code),
                    self.text(name),
                    self.text(&e.shop),
                    self.text(&e.biz_no),
                    self.text(&what),
                    amount(debit),
                    amount(credit),
                    self.text(r.map_or("", |r| &r.title)),
                    self.text(r.map_or("", |r| &r.submitter)),
                ]);
            };
            for (code, name, amount, _) in &x.debit {
                row("sheet.debit", code, name, Some(*amount), None);
            }
            if let Some((code, name, amount)) = &x.credit {
                row("sheet.credit", code, name, None, Some(*amount));
            }
        }
        Book { sheet: self.t("sheet.journal"), heads: heads.map(|h| self.t(h)).to_vec(), rows }
    }

    /// Whether the tax is taken back, and why not.
    fn tax(&self, e: &Expense, vat: i64) -> (String, String) {
        if vat > 0 {
            return (self.t("sheet.taxed"), String::new());
        }
        let no_deduct = e.category.and_then(|c| self.v.d.category(c)).map_or(e.held["no_deduct"] == true, |c| c.no_deduct);
        if no_deduct && e.vat > 0 { (self.t("sheet.not_deducted"), self.v.d.category_name(e)) } else { (self.t("sheet.no_tax"), String::new()) }
    }

    fn purchase(&self, entries: &[Entry<'_>]) -> Book {
        let heads =
            ["sheet.year", "sheet.month", "sheet.day", "col.tax_kind", "sheet.no_deduct_why", "col.issuer", "col.last4", "sheet.partner", "col.biz_no", "col.supply", "col.vat", "sheet.item"];
        let d = &self.v.d;
        let part = |t: &str, from: usize, to: usize| Cell::Int(t.get(from..to).and_then(|n| n.parse().ok()).unwrap_or(0));
        let rows = entries
            .iter()
            .map(|x| {
                let e = x.e;
                let (kind, why) = self.tax(e, x.vat);
                let issuer = e.card_line.and_then(|l| d.line(l)).map(|l| l.issuer.as_str()).filter(|i| !i.is_empty()).or(d.card(&e.last4).map(|c| c.name.as_str())).unwrap_or_default();
                vec![
                    part(&e.date, 0, 4),
                    part(&e.date, 5, 7),
                    part(&e.date, 8, 10),
                    self.text(&kind),
                    self.text(&why),
                    self.text(issuer),
                    self.text(&e.last4),
                    self.text(&e.shop),
                    self.text(&e.biz_no),
                    self.money(x.pay - x.vat),
                    self.money(x.vat),
                    self.text(if e.memo.is_empty() { x.debit.first().map(|d| d.1.as_str()).unwrap_or_default() } else { &e.memo }),
                ]
            })
            .collect();
        Book { sheet: self.t("sheet.purchase"), heads: heads.map(|h| self.t(h)).to_vec(), rows }
    }

    fn of_expense(&self, e: &Expense, column: &str) -> Cell {
        let d = &self.v.d;
        let calc = self.v.calc(e.id);
        let r = e.report.and_then(|r| d.report(r));
        let day = |v: Option<&String>| self.text(v.map_or("", |t| t));
        match column {
            "date" => self.text(&e.date),
            "shop" => self.text(&e.shop),
            "category" => self.text(&d.category_name(e)),
            "code" => self.text(&e.category.map_or_else(|| e.held["code"].as_str().unwrap_or_default().to_string(), |c| d.code(c))),
            "memo" => self.text(&e.memo),
            "amount" => self.money(e.base),
            "supply" => self.money(e.base - if e.currency == d.base { e.vat } else { 0 }),
            "vat" => self.money(if e.currency == d.base { e.vat } else { 0 }),
            "tax_kind" => self.text(&self.tax(e, limits::booked(d, e, &calc).map_or(0, |b| b.1)).0),
            "refund_amount" => self.money(calc.refund),
            "method" => self.text(&self.t(&format!("method.{}", e.method))),
            "card_name" => self.text(d.card(&e.last4).map_or("", |c| &c.name)),
            "last4" => self.text(&e.last4),
            "approval_no" => self.text(&e.approval_no),
            "attendees" => self.text(&e.attendees.iter().filter_map(|a| d.person(a.0)).map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")),
            "report" => self.text(r.map_or("", |r| &r.title)),
            "submitter" => self.text(r.map_or("", |r| &r.submitter)),
            "submitted_on" => day(r.and_then(|r| r.resubmitted_on.as_ref().or(r.submitted_on.as_ref()))),
            "state" => self.text(&self.t(&format!("state.{}", d.state(e)))),
            "approved_on" => day(r.and_then(|r| r.approved_on.as_ref())),
            "biz_no" => self.text(&e.biz_no),
            "currency" => self.text(&e.currency),
            "original_amount" => Cell::Money(e.amount, money::digits(&e.currency).unwrap_or(2)),
            _ => self.text(""),
        }
    }

    fn of_report(&self, r: &Report, column: &str) -> Cell {
        let inside = self.v.d.of_report(r.id);
        let s = limits::sums(&inside, &self.v.calcs);
        let day = |v: Option<&String>| self.text(v.map_or("", |t| t));
        match column {
            "title" => self.text(&r.title),
            "state" => self.text(&self.t(&format!("state.{}", r.state))),
            "submitter" => self.text(&r.submitter),
            "approver" => self.text(&r.approver),
            "submitted_on" => day(r.resubmitted_on.as_ref().or(r.submitted_on.as_ref())),
            "approved_on" => day(r.approved_on.as_ref()),
            "count" => Cell::Int(inside.len() as i64),
            "total" => self.money(s.total),
            "refund" => self.money(s.refund),
            "over" => self.money(s.over),
            "from" => day(inside.iter().map(|e| &e.date).min()),
            "to" => day(inside.iter().map(|e| &e.date).max()),
            "exported_on" => day(r.exported_on.as_ref()),
            _ => self.text(""),
        }
    }
}

/// `분개_2026-12`, or both ends when there are more months than one.
fn named(name: &str, days: &[&str], today: &str, end: &str) -> String {
    let month = |d: &str| d.get(..7).unwrap_or_default().to_string();
    let from = days.iter().min().map_or_else(|| month(today), |d| month(d));
    let to = days.iter().max().map_or_else(|| month(today), |d| month(d));
    if from == to { format!("{name}_{from}.{end}") } else { format!("{name}_{from}_{to}.{end}") }
}

pub fn make(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let d = &v.d;
    let x = Sheets { a, v: &v, digits: money::digits(&d.base).unwrap_or(2) };
    let xlsx = args["format"] != "csv";
    let what = args["what"].as_array().filter(|w| !w.is_empty()).ok_or_else(|| user("error.form_empty"))?;
    let (picked, reports) = (model::ids(args, "expenses"), model::ids(args, "reports"));
    let anything = picked.is_empty() && reports.is_empty();
    let asked = |e: &Expense| picked.contains(&e.id) || (picked.is_empty() && e.report.is_some_and(|r| reports.contains(&r)));
    let slips = what.iter().any(|w| w == "journal" || w == "purchase");

    let mut entries: Vec<Entry<'_>> = vec![];
    let mut missing = vec![];
    if slips {
        for e in journal::approved(d).into_iter().filter(|e| if anything { e.exported_on.is_none() } else { asked(e) }) {
            let entry = journal::entry(d, e);
            if entry.pay <= 0 {
                continue;
            }
            if !entry.missing.is_empty() {
                missing.push(e.id);
                if args["leave_missing"] == true {
                    continue;
                }
            }
            entries.push(entry);
        }
    }
    let again = entries.iter().filter(|x| x.e.exported_on.is_some()).count();
    if !missing.is_empty() && args["leave_missing"] != true && args["keep_missing"] != true {
        return Ok(json!({ "files": [], "missing": missing, "again": again, "token": "" }));
    }
    let forms = setup::forms(a.c)?;
    let mut made: Vec<(Book, String)> = vec![];
    let mut out_reports: Vec<i64> = vec![];
    for w in what {
        let end = if xlsx { "xlsx" } else { "csv" };
        if w == "journal" || w == "purchase" {
            if entries.is_empty() {
                continue;
            }
            let days: Vec<&str> = entries.iter().map(|x| x.e.date.as_str()).collect();
            let book = if w == "journal" { x.journal(&entries) } else { x.purchase(&entries) };
            let name = named(&book.sheet, &days, &d.today, end);
            made.push((book, name));
            continue;
        }
        let form = forms.iter().find(|f| f["id"] == *w).ok_or_else(|| user("error.gone"))?;
        let (name, columns) = (form["name"].as_str().unwrap_or_default(), form["columns"].as_array().cloned().unwrap_or_default());
        let columns: Vec<&str> = columns.iter().filter_map(Value::as_str).collect();
        let heads = columns.iter().map(|c| x.t(&format!("col.{c}"))).collect();
        let (rows, days): (Vec<Vec<Cell>>, Vec<&str>) = if form["unit"] == "report" {
            let of_picked = |r: &Report| d.expenses.iter().any(|e| e.report == Some(r.id) && picked.contains(&e.id));
            let mut all: Vec<&Report> = d.reports.iter().filter(|r| anything || reports.contains(&r.id) || (reports.is_empty() && of_picked(r))).collect();
            all.sort_by_key(|r| r.id);
            out_reports.extend(all.iter().map(|r| r.id));
            let days = all.iter().filter_map(|r| r.submitted_on.as_deref()).collect();
            (all.iter().map(|r| columns.iter().map(|c| x.of_report(r, c)).collect()).collect(), days)
        } else {
            let mut all: Vec<&Expense> = d.expenses.iter().filter(|e| e.trashed_at.is_none() && (anything || asked(e))).collect();
            all.sort_by_key(|e| (&e.date, &e.time, e.id));
            (all.iter().map(|e| columns.iter().map(|c| x.of_expense(e, c)).collect()).collect(), all.iter().map(|e| e.date.as_str()).collect())
        };
        if !rows.is_empty() {
            made.push((Book { sheet: name.into(), heads, rows }, named(name, &days, &d.today, end)));
        }
    }
    if made.is_empty() {
        return Err(user("error.nothing"));
    }
    let mut out = vec![];
    for (book, name) in &made {
        out.push(receipts::give_out(a.env, name, &if xlsx { files::xlsx(book)? } else { files::csv(book) })?);
    }
    let sent: Vec<Value> = entries.iter().map(|x| json!([x.e.id, x.e.rev, journal::sent(x)])).collect();
    let token = out[0]["file"].as_str().and_then(|f| f.split('/').nth(1)).unwrap_or_default().to_string();
    db::put_setting(a.c, &format!("export.{token}"), &json!({ "entries": sent, "reports": out_reports }))?;
    Ok(json!({ "files": out, "missing": missing, "again": again, "token": token }))
}

/// The files are where the person wanted them: from here on the entries are booked as they went out.
pub fn done(a: &Act<'_>, args: &Value) -> Rpc {
    let key = format!("export.{}", args["token"].as_str().unwrap_or_default());
    let kept = db::setting(a.c, &key)?;
    if kept.is_null() {
        return Err(user("error.gone"));
    }
    let d = a.data()?;
    let mut reports: Vec<i64> = model::ids(&kept, "reports");
    for one in kept["entries"].as_array().into_iter().flatten() {
        // Reopened since: what went out is no longer what is approved.
        let Some(old) = one[0].as_i64().and_then(|id| d.expense(id)).filter(|e| d.state(e) == "approved" && one[1].as_i64() == Some(e.rev)) else { continue };
        let mut e = old.clone();
        e.exported_on = Some(a.today.clone());
        e.frozen["sent"] = one[2].clone();
        reports.extend(e.report);
        e.put(a.c, a.now, &["exported_on"])?;
    }
    reports.sort_unstable();
    reports.dedup();
    for r in reports.iter().filter_map(|id| d.report(*id)) {
        a.c.execute("UPDATE reports SET exported_on = ?2 WHERE id = ?1", (r.id, &a.today))?;
        a.log(Log { report: Some(r.id), what: "exported", ..Log::default() })?;
    }
    a.c.execute("DELETE FROM settings WHERE key = ?1", [key])?;
    Ok(Value::Null)
}

pub fn pdf(app: &App, args: &Value) -> Rpc {
    let title = app.read(|a| Ok(a.data()?.need_report(&args["report"])?.title.clone()))?;
    let given = args["pages"].as_array().filter(|p| !p.is_empty()).ok_or_else(|| user("error.nothing"))?;
    if given.len() > PAGES_MAX {
        return Err(user("error.file_many"));
    }
    let pages = given
        .iter()
        .map(|p| STANDARD.decode(p.as_str().unwrap_or_default()).ok().filter(|b| b.starts_with(&[0xff, 0xd8, 0xff])).ok_or_else(|| user("error.file_type")))
        .collect::<Out<Vec<_>>>()?;
    let side = |k: &str| u32::try_from(args[k].as_i64().unwrap_or(0)).ok().filter(|n| (1..=20_000).contains(n)).ok_or_else(|| user("error.file_type"));
    let env = app.env();
    let bytes = files::pdf(&pages, side("width")?, side("height")?);
    receipts::give_out(&env, &format!("{}_{title}.pdf", env.t("sheet.report", &[])), &bytes)
}

/// What the `export` tool does: the files the screen makes, all at once, marked as gone out.
pub fn by_tool(app: &App, args: &Value, outside: bool) -> Rpc {
    if args["format"] == "pdf" {
        return Err(tell("A PDF is drawn by the screen. Ask the user to open the report and press its PDF button."));
    }
    let what: Vec<Value> = args["what"].as_array().cloned().unwrap_or_default();
    if let Some(w) = what.iter().filter_map(Value::as_str).find(|w| !["journal", "purchase", "categories"].contains(w)) {
        return Err(tell(format!("`what` has no \"{w}\". It takes \"journal\", \"purchase\", \"categories\" and ids of forms as numbers.")));
    }
    let given: Vec<&Value> = args["files"].as_array().into_iter().flatten().collect();
    if what.is_empty() && given.is_empty() {
        return Err(tell("Give `what` or `files`"));
    }
    let mut made: Vec<Value> = app.read(|a| given.iter().map(|id| receipts::save_out(a, &json!({ "id": id }))).collect())?;
    let books: Vec<&Value> = what.iter().filter(|w| *w != "categories").collect();
    let mut out = json!({ "missing": [], "again": 0 });
    if !books.is_empty() {
        let mut asked = args.clone();
        asked["what"] = json!(books);
        out = app.act("ai", |a| make(a, &asked))?;
        let files = out["files"].as_array().cloned().unwrap_or_default();
        if files.is_empty() {
            let missing = out["missing"].as_array().map_or(0, Vec::len);
            return done_with(format!("Nothing was saved: {missing} entries have no category or code. Ask the user, then use leave_missing or keep_missing."), json!({ "missing": out["missing"] }));
        }
        app.act("ai", |a| done(a, &out))?;
        made.extend(files);
    }
    if books.len() < what.len() {
        made.push(setup::category_csv(app)?);
    }
    let of = |key: &str| made.iter().filter_map(|f| f[key].as_str()).collect::<Vec<_>>();
    let mut result = json!({ "names": of("name"), "missing": out["missing"], "exported_before": out["again"] });
    if outside {
        let data = app.env().data;
        result["paths"] = of("file").iter().map(|f| data.join(f).to_string_lossy().into_owned()).collect();
    }
    let mut answer = done_with(format!("Saved: {}.", of("name").join(", ")), result)?;
    answer["files"] = json!(of("file"));
    Ok(answer)
}
