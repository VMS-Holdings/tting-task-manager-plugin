//! The tools that read, and the one that makes files.
use super::words::{Kind, find, find_all, find_or_none, usual};
use super::{DOCS, REPORTS};
use crate::store::typed;
use crate::{dates, docs, files, mail, paper, pays, people, recurring, report, sheet, store};
use chrono::NaiveDate;
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{done, tell};
use plugin_kit::{App, Env, db};

struct Read<'a> {
    app: &'a App,
    c: Connection,
    env: Env,
    a: &'a Value,
    code: String,
    digits: u32,
}

pub fn run(app: &App, name: &str, a: &Value) -> Rpc {
    let c = app.db()?;
    let (code, digits) = store::currency(&c)?;
    let r = Read { app, c, env: app.env(), a, code, digits };
    if let Some((kind, ..)) = DOCS.iter().find(|(_, reads, _)| *reads == name) {
        return r.docs(kind);
    }
    match name.strip_prefix("quote_management_").unwrap_or_default() {
        "overview" => r.overview(),
        "recurring" => r.recurring(),
        "payments" => r.payments(),
        "customers" => r.customers(),
        "items" => r.items(),
        "price_lists" => r.price_lists(),
        "comments" => r.comments(),
        "views" => r.views(),
        "settings" => r.settings(),
        "reports" => r.report(),
        "export" => r.export(),
        "mails" => r.mails(),
        "unpaid" => r.unpaid(),
        "month" => r.month(),
        _ => Err(not_found(name)),
    }
}

/// The owner of comments as they are stored, and its id.
pub fn owner(c: &Connection, on: &Value, id: &Value) -> Out<(&'static str, i64)> {
    Ok(match on.as_str() {
        Some("document") => ("doc", find(c, Kind::AnyDoc, id, "id")?),
        Some("customer") => ("customer", find(c, Kind::Customer, id, "id")?),
        Some("payment") => ("payment", find(c, Kind::Payment, id, "id")?),
        _ => return Err(tell("`on` is document, customer or payment")),
    })
}

fn day(a: &Value, key: &str) -> Out<Option<NaiveDate>> {
    let text = s(a, key);
    if text.is_empty() {
        return Ok(None);
    }
    dates::parse(&text).map(Some).map_err(|_| tell(format!("`{key}` has to be a day that exists, as YYYY-MM-DD")))
}

impl Read<'_> {
    /// Amounts are given in the usual unit, with the currency beside them.
    fn give(&self, said: impl Into<String>, mut v: Value) -> Rpc {
        usual(&mut v, self.digits);
        if v.is_object() {
            v["currency"] = json!(self.code);
        }
        done(said, v)
    }

    fn named(&self, kind: Kind, key: &str) -> Out<Option<i64>> {
        find_or_none(&self.c, kind, &self.a[key], key)
    }

    /// The arguments every list takes.
    fn page(&self) -> Value {
        json!({ "q": s(self.a, "q"), "sort": s(self.a, "sort"), "desc": self.a["desc"], "offset": self.a["offset"].as_i64().unwrap_or(0), "limit": self.a["limit"].as_i64().unwrap_or(30).clamp(1, 100) })
    }

    fn found(&self, v: Value) -> Rpc {
        let (n, total) = (v["rows"].as_array().map_or(0, Vec::len), v["total"].as_i64().unwrap_or(0));
        self.give(if v["more"] == true { format!("{n} of {total}. Go on with `offset`.") } else { format!("{total} found.") }, v)
    }

    fn overview(&self) -> Rpc {
        if !s(self.a, "q").is_empty() {
            return self.give("Found by the word.", store::lookup_in(&self.c, &self.env, self.a)?);
        }
        let mut home = report::home(self.app, &json!({}))?;
        home["todo"] = report::todos(self.app, &json!({}))?["todo"].take();
        let state = store::state(self.app, &json!({}))?;
        home["counts"] = state["counts"].clone();
        home["today"] = state["today"].clone();
        home["sample"] = state["sample"].clone();
        self.give("How the company stands. Rows with `sample` true are made up.", home)
    }

    fn docs(&self, kind: &str) -> Rpc {
        let a = self.a;
        if !a["id"].is_null() {
            let id = find(&self.c, Kind::doc(kind), &a["id"], "id")?;
            let mut doc = docs::get_in(&self.c, &self.env, &json!({ "id": id }))?;
            doc["history"] = store::comment_list_in(&self.c, &self.env, &json!({ "owner": "doc", "id": id }))?["rows"].take();
            if let Some(o) = doc.as_object_mut() {
                for key in ["can", "why", "next", "raw"] {
                    o.remove(key);
                }
            }
            return self.give(format!("{} of {}.", s(&doc, "number"), s(&doc, "customer_name")), doc);
        }
        if let Some(customer) = self.named(Kind::Customer, "not_invoiced_of")? {
            let rows = docs::deliveries_in(&self.c, &self.env, &json!({ "customer": customer }))?["rows"].take();
            return self.give(format!("{} delivery notes without an invoice.", rows.as_array().map_or(0, Vec::len)), json!({ "rows": rows }));
        }
        let mut ask = self.page();
        ask["kind"] = json!(kind);
        ask["view"] = a["view"].clone();
        let mut states: Vec<&str> = match &a["status"] {
            Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
            Value::String(one) => vec![one],
            _ => vec![],
        };
        if states.contains(&"unpaid") {
            if !s(a, "view").is_empty() {
                return Err(tell("Send `status` unpaid or a `view`, not both"));
            }
            ask["view"] = json!("unpaid");
            states.clear();
        }
        let known: &[&str] = match kind {
            "quote" => &["draft", "sent", "accepted", "declined", "expired", "invoiced"],
            "delivery" => &["draft", "issued", "invoiced", "void"],
            _ => &["draft", "sent", "partial", "paid", "overdue", "written_off", "void"],
        };
        if let Some(other) = states.iter().find(|x| !known.contains(x)) {
            return Err(tell(format!("`status`: there is no {other}. It can hold: {}{}", known.join(", "), if kind == "invoice" { ", unpaid" } else { "" })));
        }
        for key in ["from", "to", "due_from", "due_to"] {
            day(a, key)?;
        }
        let mut filter = json!({ "status": states, "customer": self.named(Kind::Customer, "customer")?, "staff": self.named(Kind::Staff, "staff")? });
        for key in ["from", "to", "due_from", "due_to", "ref", "order_no", "item", "min", "max"] {
            filter[key] = json!(typed(&a[key]));
        }
        ask["filter"] = filter;
        self.found(docs::list_in(&self.c, &self.env, &ask)?)
    }

    fn recurring(&self) -> Rpc {
        if let Some(id) = store::id_of(&self.a["id"]) {
            return self.give("One recurring invoice.", recurring::get_in(&self.c, &self.env, &json!({ "id": id }))?);
        }
        self.found(recurring::list_in(&self.c, &self.env, &self.page())?)
    }

    fn payments(&self) -> Rpc {
        if !self.a["id"].is_null() {
            let id = find(&self.c, Kind::Payment, &self.a["id"], "id")?;
            let one = pays::get_in(&self.c, &self.env, &json!({ "id": id }))?;
            return self.give(format!("{} of {}. `left` is still credit.", s(&one, "number"), s(&one, "customer_name")), one);
        }
        day(self.a, "from")?;
        day(self.a, "to")?;
        let mut ask = self.page();
        ask["filter"] = json!({ "from": s(self.a, "from"), "to": s(self.a, "to"), "customer": self.named(Kind::Customer, "customer")?, "method": self.named(Kind::Method, "method")?, "kind": self.a["kind"] });
        self.found(pays::list_in(&self.c, &self.env, &ask)?)
    }

    fn customers(&self) -> Rpc {
        if !self.a["id"].is_null() {
            let id = find(&self.c, Kind::Customer, &self.a["id"], "id")?;
            let one = people::customer_get_in(&self.c, &self.env, &json!({ "id": id }))?;
            return self.give(format!("{}. `receivable` is what they owe, `credit` what they paid ahead.", s(&one, "display")), one);
        }
        let mut ask = self.page();
        ask["hidden"] = self.a["hidden"].clone();
        self.found(people::customer_list_in(&self.c, &self.env, &ask)?)
    }

    fn items(&self) -> Rpc {
        if let Some(customer) = self.named(Kind::Customer, "prices_for")? {
            let item = find(&self.c, Kind::Item, &self.a["id"], "id")?;
            let last = |kind: &str| docs::last_in(&self.c, &self.env, &json!({ "customer": customer, "item": item, "kind": kind }));
            return self.give("What this customer was asked for it before.", json!({ "quotes": last("quote")?["rows"], "invoices": last("invoice")?["rows"] }));
        }
        if !self.a["id"].is_null() {
            let id = find(&self.c, Kind::Item, &self.a["id"], "id")?;
            return self.give("One item.", people::item_get_in(&self.c, &self.env, &json!({ "id": id }))?);
        }
        let mut ask = self.page();
        ask["hidden"] = self.a["hidden"].clone();
        ask["price_list"] = json!(self.named(Kind::PriceList, "price_list")?);
        self.found(people::item_list_in(&self.c, &self.env, &ask)?)
    }

    fn price_lists(&self) -> Rpc {
        if !self.a["id"].is_null() {
            let id = find(&self.c, Kind::PriceList, &self.a["id"], "id")?;
            return self.give("One price list.", people::price_get_in(&self.c, &self.env, &json!({ "id": id }))?);
        }
        let rows = store::state(self.app, &json!({}))?["price_lists"].take();
        self.give(format!("{} price lists.", rows.as_array().map_or(0, Vec::len)), json!({ "rows": rows }))
    }

    fn comments(&self) -> Rpc {
        let (owner, id) = owner(&self.c, &self.a["on"], &self.a["id"])?;
        self.give("`comment` was written by the user, `event` by the plugin.", store::comment_list_in(&self.c, &self.env, &json!({ "owner": owner, "id": id }))?)
    }

    fn views(&self) -> Rpc {
        let state = store::state(self.app, &json!({}))?;
        let mut columns = json!({});
        for (kind, ..) in DOCS {
            let all = docs::columns(self.app, &json!({ "kind": kind }))?;
            columns[kind] = all["columns"].as_array().into_iter().flatten().map(|c| c["key"].clone()).collect();
        }
        self.give("Views of the document lists.", json!({ "views": state["views"], "starred": state["stars"], "columns": columns }))
    }

    fn settings(&self) -> Rpc {
        let mut state = store::state(self.app, &json!({}))?;
        let mut settings = state["settings"].take();
        if let Some(o) = settings.as_object_mut() {
            o.remove("ui");
        }
        done("The settings.", json!({ "settings": settings, "taxes": state["taxes"], "staff": state["staff"], "methods": state["methods"], "currencies": state["currencies"] }))
    }

    /// The arguments of a report without the empty ones.
    fn report_params(&self) -> Rpc {
        let mut out = json!({});
        for key in ["from", "to", "at"] {
            if let Some(d) = day(self.a, key)? {
                out[key] = json!(dates::text(d));
            }
        }
        for key in ["by", "buckets", "width", "show", "status", "open"] {
            if !self.a[key].is_null() {
                out[key] = self.a[key].clone();
            }
        }
        if let Some(id) = self.named(Kind::Customer, "customer")? {
            out["customer"] = json!(id);
        }
        Ok(out)
    }

    fn statement_params(&self) -> Rpc {
        let mut p = self.report_params()?;
        if p["customer"].is_null() {
            return Err(tell("`customer` is needed for a statement, as an id or name"));
        }
        let today = dates::today();
        for (key, usual) in [("from", format!("{}-01", today.format("%Y-%m"))), ("to", dates::text(dates::month_end(today)))] {
            if p[key].is_null() {
                p[key] = json!(usual);
            }
        }
        Ok(p)
    }

    fn report(&self) -> Rpc {
        let name = s(self.a, "name");
        if name == "statement" {
            return self.give("What was invoiced and paid, with the balance. `opening` is from before the first day.", report::statement(self.app, &self.statement_params()?)?);
        }
        if !REPORTS.contains(&name.as_str()) {
            return Err(tell(format!("`name` is one of: {}", REPORTS.join(", "))));
        }
        let mut out = report::run(self.app, &json!({ "name": name, "params": self.report_params()?, "sort": self.a["sort"], "desc": self.a["desc"] }))?;
        // Which cells are amounts is told by the columns.
        let money: Vec<String> = out["columns"].as_array().into_iter().flatten().filter(|c| c["kind"] == "money").map(|c| s(c, "key")).collect();
        let write = |cells: &mut Value| {
            for key in &money {
                if let Some(n) = cells[key].as_i64() {
                    cells[key] = json!(crate::money::text(n, self.digits));
                }
            }
        };
        write(&mut out["totals"]);
        for row in out["rows"].as_array_mut().into_iter().flatten() {
            write(&mut row["cells"]);
            if let Some(o) = row.as_object_mut() {
                o.remove("targets");
            }
        }
        out["currency"] = json!(self.code);
        done("The report. `totals` is its last row.", out)
    }

    fn export(&self) -> Rpc {
        let (a, what) = (self.a, s(self.a, "what"));
        let format = s(a, "format");
        let table = matches!(format.as_str(), "csv" | "xlsx");
        if !matches!(format.as_str(), "" | "pdf") && !table {
            return Err(tell("`format` is pdf, csv or xlsx"));
        }
        let only_pdf = || if table { Err(tell(format!("{what} can only be a PDF. For a table use quotes, deliveries, invoices or payments"))) } else { Ok(()) };
        let made = match what.as_str() {
            "documents" => {
                only_pdf()?;
                let ids = find_all(&self.c, Kind::AnyDoc, &a["ids"])?;
                paper::pdf(self.app, &json!({ "what": "docs", "ids": ids, "as": a["as"].as_str().unwrap_or("own"), "merged": a["one_file"] == true }))?
            }
            "receipt" => {
                only_pdf()?;
                paper::pdf(self.app, &json!({ "what": "receipt", "ids": find_all(&self.c, Kind::Payment, &a["ids"])? }))?
            }
            "attachment" => {
                let mut all = vec![];
                for id in store::ids_of(&a["ids"]) {
                    all.extend(files::save(self.app, &json!({ "id": id }))?["files"].as_array().cloned().unwrap_or_default());
                }
                json!({ "files": all })
            }
            "statement" => {
                let p = self.statement_params()?;
                if table {
                    sheet::export(self.app, &json!({ "what": "statement", "scope": "all", "params": p, "format": format }))?
                } else {
                    paper::pdf(self.app, &json!({ "what": "statement", "id": p["customer"], "params": p }))?
                }
            }
            "report" => {
                let name = s(a, "report");
                if !REPORTS[..8].contains(&name.as_str()) {
                    return Err(tell(format!("`report` is one of: {}", REPORTS[..8].join(", "))));
                }
                let params = json!({ "name": name, "params": self.report_params()?, "sort": a["sort"], "desc": a["desc"] });
                if table { sheet::export(self.app, &json!({ "what": "report", "scope": "all", "params": params, "format": format }))? } else { paper::pdf(self.app, &json!({ "what": "report", "params": params }))? }
            }
            "quotes" | "deliveries" | "invoices" | "customers" | "items" | "payments" | "recurring" => {
                if format == "pdf" {
                    return Err(tell(format!("{what} are a table: `format` is csv or xlsx")));
                }
                let one = match what.as_str() {
                    "deliveries" => "delivery",
                    "recurring" => "recurring",
                    many => many.trim_end_matches('s'),
                };
                let (from, to) = (day(a, "from")?, day(a, "to")?);
                let scope = if from.is_some() || to.is_some() { "range" } else { "all" };
                sheet::export(self.app, &json!({ "what": one, "scope": scope, "from": from.map(dates::text), "to": to.map(dates::text), "format": if table { format.as_str() } else { "xlsx" } }))?
            }
            _ => return Err(tell("`what` is one of: documents, receipt, attachment, statement, report, quotes, deliveries, invoices, customers, items, payments, recurring")),
        };
        let n = made["files"].as_array().map_or(0, Vec::len);
        if n == 0 {
            return Err(tell("No file was made: `ids` names nothing"));
        }
        let mut out = done(format!("Put {n} in the downloads folder."), made.clone())?;
        out["files"] = made["files"].clone();
        Ok(out)
    }

    fn mails(&self) -> Rpc {
        let a = self.a;
        if !a["draft_for"].is_null() {
            let (what, id) = if a["what"] == "statement" { ("statement", find(&self.c, Kind::Customer, &a["draft_for"], "draft_for")?) } else { ("doc", find(&self.c, Kind::AnyDoc, &a["draft_for"], "draft_for")?) };
            let draft = mail::draft(self.app, &json!({ "what": what, "id": id }))?;
            let said = if draft["connected"] == true { "The usual mail. Nothing was sent." } else { "The usual mail. Nothing was sent, and no mail account is connected: the user connects one in the plugin's settings." };
            return done(said, draft);
        }
        let mut rows = mail::list(self.app, &json!({ "doc": self.named(Kind::AnyDoc, "document")?, "customer": self.named(Kind::Customer, "customer")?, "offset": a["offset"].as_i64().unwrap_or(0) }))?;
        for row in rows["rows"].as_array_mut().into_iter().flatten() {
            for key in ["at", "send_at"] {
                if let Some(at) = row[key].as_i64() {
                    row[key] = json!(super::changes::clock(at));
                }
            }
        }
        done(format!("{} mails, the latest first.", rows["rows"].as_array().map_or(0, Vec::len)), rows)
    }

    fn unpaid(&self) -> Rpc {
        const MOST: usize = 500;
        let edge = |key: &str| day(self.a, key).map(|d| d.map(dates::text));
        let sql = format!(
            "SELECT d.id, d.number, d.who_name, d.due, d.total - d.paid, d.currency FROM docs d WHERE {} AND d.sample = 0 AND (?1 IS NULL OR d.due >= ?1) AND (?2 IS NULL OR d.due <= ?2) ORDER BY d.due IS NULL, d.due, d.id LIMIT 501",
            docs::OPEN
        );
        let mut rows = db::all(&self.c, &sql, (edge("from")?, edge("to")?), |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "date": r.get::<_, Option<String>>(3)?, "amount": r.get::<_, i64>(4)?, "currency": r.get::<_, String>(5)? }))
        })?;
        let more = rows.len() > MOST;
        rows.truncate(MOST);
        done(format!("{} invoices with money to come.", rows.len()), json!({ "rows": rows, "more": more }))
    }

    fn month(&self) -> Rpc {
        month_on(&self.c, dates::today(), self.a)
    }
}

pub fn month_on(c: &Connection, today: NaiveDate, a: &Value) -> Rpc {
    let month = s(a, "month");
    let first = Some(&month).filter(|m| m.len() == 7).and_then(|m| dates::parse(&format!("{m}-01")).ok()).ok_or_else(|| tell("`month` is needed, as YYYY-MM"))?;
    let until = dates::month_end(first).min(today);
    let days = (dates::text(first), dates::text(until));
    let sql = "SELECT count(*), coalesce(sum(total - tax_total), 0), coalesce(sum(tax_total), 0) FROM docs WHERE kind = 'invoice' AND status = 'sent' AND sample = 0 AND date BETWEEN ?1 AND ?2";
    let (count, supply, tax): (i64, i64, i64) = db::one(c, sql, (&days.0, &days.1), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.ok_or_else(|| user("error.storage"))?;
    let received = db::count(c, "SELECT coalesce(sum(amount), 0) FROM payments WHERE sample = 0 AND date BETWEEN ?1 AND ?2", (&days.0, &days.1))?;
    // Of a month to come no day is counted.
    let counted = (until >= first).then_some(&days.1);
    done(format!("{count} invoices in {month}."), json!({ "month": month, "currency": store::currency(c)?.0, "until": counted, "count": count, "supply": supply, "tax": tax, "received": received }))
}
