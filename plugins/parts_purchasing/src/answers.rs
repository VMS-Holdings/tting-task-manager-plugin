//! What the reading tools answer: the documents of `books`, a page at a time, and the two calls other plugins may make.
use crate::tools::*;
use crate::words::Dec;
use crate::{acts, books, export, files, letters, outside, reading};
use chrono::NaiveDate;
use plugin_kit::rpc::{Fault, Out, Rpc, USER_ERROR, not_found, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{done, tell};
use plugin_kit::{App, Env, db};

/// Errors of the screen are keys. An assistant reads them as the words the user would see.
pub fn said<T>(env: &Env, r: Out<T>) -> Out<T> {
    r.map_err(|e| {
        if e.0 == USER_ERROR && (e.1.starts_with("error.") || e.1.starts_with("bad.")) {
            Fault(e.0, outside::text(env, &e.1))
        } else {
            e
        }
    })
}

pub fn list<'v>(v: &'v Value, key: &str) -> &'v [Value] {
    v[key].as_array().map_or(&[], Vec::as_slice)
}

pub fn word<'v>(v: &'v Value, key: &str) -> &'v str {
    v[key].as_str().unwrap_or_default()
}

/// Rows `from` on of a list, and whether there are more.
fn part(rows: &[Value], from: &Value) -> (Vec<Value>, bool) {
    let from = usize::try_from(from.as_i64().unwrap_or(0))
        .unwrap_or(0)
        .min(rows.len());
    (
        rows[from..].iter().take(PAGE).cloned().collect(),
        rows.len() - from > PAGE,
    )
}

/// A document without what other tools give, and with 50 of its lines.
fn page_of(mut doc: Value, args: &Value) -> Value {
    if doc["case"].is_object() {
        doc["case_id"] = doc["case"]["id"].clone();
        doc["case_closed_on"] = doc["case"]["closed_on"].clone();
        doc.as_object_mut().map(|o| o.remove("case"));
    }
    if let Some(can) = doc["can"].as_object() {
        doc["can"] = can
            .iter()
            .filter(|(_, v)| **v == true)
            .map(|(k, _)| json!(k))
            .collect();
    }
    if doc["lines"].is_array() {
        let (rows, more) = part(list(&doc, "lines"), &args["lines_from"]);
        doc["line_count"] = json!(list(&doc, "lines").len());
        doc["lines"] = json!(rows);
        doc["more_lines"] = json!(more);
    }
    doc
}

fn title(doc: &Value) -> String {
    [
        word(doc, "number"),
        word(doc, "title"),
        word(doc, "name"),
        word(doc, "state"),
    ]
    .iter()
    .filter(|t| !t.is_empty())
    .copied()
    .collect::<Vec<_>>()
    .join(" · ")
}

struct Ask<'a> {
    env: Env,
    c: &'a Connection,
    args: &'a Value,
}

impl Ask<'_> {
    fn books(&self, method: &str, args: &Value) -> Rpc {
        books::run(&self.env, self.c, method, args)
    }

    fn has(&self, key: &str) -> bool {
        self.args[key].is_i64()
    }

    /// One document, or the list.
    fn documents(&self, kind: &str) -> Rpc {
        if self.has("id") {
            let doc = self.books(&format!("{kind}.get"), &json!({ "id": self.args["id"] }))?;
            return done(title(&doc), page_of(doc, self.args));
        }
        let found = self.books(&format!("{kind}.list"), self.args)?;
        done(format!("{} found.", found["total"]), found)
    }

    /// A list `books` gives whole.
    fn cut(&self, mut found: Value) -> Rpc {
        let n = list(&found, "rows").len();
        let (rows, more) = part(list(&found, "rows"), &self.args["offset"]);
        found["rows"] = json!(rows);
        found["more"] = json!(more || found["more"] == true);
        found["total"] = json!(n);
        done(format!("{n} found."), found)
    }

    fn cases(&self) -> Rpc {
        if let Some(id) = self.args["id"].as_i64() {
            for (table, method) in [
                ("requests", "requests.get"),
                ("quote_requests", "quotes.get"),
                ("orders", "orders.get"),
            ] {
                if let Some(doc) = db::one(
                    self.c,
                    &format!("SELECT id FROM {table} WHERE case_id = ?1 ORDER BY id LIMIT 1"),
                    [id],
                    |r| r.get::<_, i64>(0),
                )? {
                    let doc = self.books(method, &json!({ "id": doc }))?;
                    let mut case = doc["case"].clone();
                    case["ship"] = doc["ship"].clone();
                    return done(title(&doc), case);
                }
            }
            return Err(tell(format!(
                "No case {id}. {CASES} gives the ids there are."
            )));
        }
        let text = format!(
            "%{}%",
            s(self.args, "text")
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let first = |what: &str| {
            let one = |t: &str| {
                format!("(SELECT {what} FROM {t} d WHERE d.case_id = k.id ORDER BY d.id LIMIT 1)")
            };
            format!(
                "coalesce({}, {}, {}, '')",
                one("requests"),
                one("quote_requests"),
                one("orders")
            )
        };
        let holds = ["requests", "quote_requests", "orders"]
            .map(|t| format!("EXISTS (SELECT 1 FROM {t} d WHERE d.case_id = k.id AND (d.number LIKE ?3 ESCAPE '\\' OR d.title LIKE ?3 ESCAPE '\\'))"))
            .join(" OR ");
        let sql = format!(
            "SELECT k.id, h.id, h.name, {}, {}, k.closed_on, k.sample, (SELECT count(*) FROM orders d WHERE d.case_id = k.id) FROM cases k JOIN ships h ON h.id = k.ship_id
            WHERE (?1 IS NULL OR k.ship_id = ?1) AND (?2 OR k.closed_on IS NULL) AND ({holds}) ORDER BY k.id DESC LIMIT {} OFFSET ?4",
            first("d.number"),
            first("d.title"),
            PAGE + 1
        );
        let vars = (
            self.args["ship"].as_i64(),
            self.args["closed"] == true,
            text,
            self.args["offset"].as_i64().unwrap_or(0).max(0),
        );
        let mut rows = db::all(self.c, &sql, vars, |r| {
            Ok(
                json!({ "id": r.get::<_, i64>(0)?, "ship": { "id": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)? }, "number": r.get::<_, String>(3)?,
                "title": r.get::<_, String>(4)?, "closed_on": r.get::<_, Option<String>>(5)?, "sample": r.get::<_, i64>(6)? == 1, "orders": r.get::<_, i64>(7)? }),
            )
        })?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        done(
            format!("{} cases.", rows.len()),
            json!({ "rows": rows, "more": more }),
        )
    }

    fn parts(&self) -> Rpc {
        if self.has("id") {
            let mut out = self.books(
                "part.get",
                &json!({ "id": self.args["id"], "ship": self.args["ship"] }),
            )?;
            out["prices"] =
                self.books("prices", &json!({ "part_id": self.args["id"] }))?["rows"].clone();
            return done(title(&out), out);
        }
        if !s(self.args, "number").is_empty() {
            let out = self.books(
                "prices",
                &json!({ "number": s(self.args, "number"), "maker": s(self.args, "maker") }),
            )?;
            return done(format!("{} prices.", list(&out, "rows").len()), out);
        }
        let mut found = self.books("stock.list", &json!({ "ship": self.args["ship"], "text": self.args["text"], "offset": self.args["offset"] }))?;
        found.as_object_mut().map(|o| o.remove("gears"));
        done(format!("{} parts.", found["total"]), found)
    }

    fn stock(&self) -> Rpc {
        let ship = &self.args["ship"];
        match self.args["view"].as_str().unwrap_or("list") {
            "needs" if !self.has("ship") => Err(tell("`ship` is needed to see what is low on it.")),
            "needs" => self.cut(self.books("stock.needs", &json!({ "ship": ship }))?),
            "history" if !self.has("part_id") => Err(tell("`part_id` is needed for its history.")),
            "history" => {
                let out = self.books("stock.history", &json!({ "part_id": self.args["part_id"], "ship_id": ship, "offset": self.args["offset"] }))?;
                done(format!("{} moves.", list(&out, "rows").len()), out)
            }
            _ => {
                let out = self.books("stock.list", self.args)?;
                done(
                    format!("{} parts, {} of them low.", out["total"], out["low"]),
                    out,
                )
            }
        }
    }

    fn quotes(&self) -> Rpc {
        if self.has("asked_id") {
            let mut doc = self.books("quote.get", &json!({ "id": self.args["asked_id"], "old": self.args["old"].as_i64().unwrap_or(0) }))?;
            // The mail it was read from can hold the address and phone of the contact, which only SUPPLIERS gives.
            doc.as_object_mut().map(|o| o.remove("source"));
            return done(
                format!("Quote of {}.", word(&doc["supplier"], "name")),
                page_of(doc, self.args),
            );
        }
        if !self.has("quote_request_id") {
            return Err(tell(
                "Give `asked_id` for one quote or `quote_request_id` for the comparison.",
            ));
        }
        let picks = acts::picks(&self.env, self.c, self.args)?;
        let ask = json!({ "id": self.args["quote_request_id"], "charges": self.args["charges"] != false, "picks": picks });
        let mut out = self.books("compare", &ask)?;
        if !picks.is_empty() {
            out["orders"] = self.books("orders.plan", &ask)?;
        }
        done(
            format!(
                "{} quotes for {}.",
                list(&out, "suppliers").len(),
                title(&out)
            ),
            page_of(out, self.args),
        )
    }

    fn orders(&self) -> Rpc {
        let mut out = self.documents("orders")?;
        if self.has("id") {
            out["result"].as_object_mut().map(|o| o.remove("progress"));
            if list(&out["result"], "can").iter().any(|c| c == "send") {
                out["result"]["check"] =
                    self.books("orders.send_check", &json!({ "id": self.args["id"] }))?;
            }
        }
        Ok(out)
    }

    fn progress(&self) -> Rpc {
        let doc = self.books("orders.get", &json!({ "id": self.args["order_id"] }))?;
        let rows = json!({ "rows": doc["progress"], "order": { "id": doc["id"], "number": doc["number"], "state": doc["state"], "due": doc["due"], "late_days": doc["late_days"] } });
        self.cut(rows)
    }

    fn deliveries(&self) -> Rpc {
        if self.has("order_id") && !self.has("id") {
            let doc = self.books(
                "deliveries.get",
                &json!({ "order_id": self.args["order_id"] }),
            )?;
            return done(
                format!("What is left of {}.", word(&doc["order"], "number")),
                page_of(doc, self.args),
            );
        }
        self.documents("deliveries")
    }

    fn suppliers(&self) -> Rpc {
        if self.has("id") {
            let doc = self.books("suppliers.get", &json!({ "id": self.args["id"] }))?;
            return done(title(&doc), doc);
        }
        self.cut(self.books("suppliers.list", self.args)?)
    }
}

fn read(app: &App, name: &str, args: &Value) -> Rpc {
    let env = app.env();
    let ask = Ask {
        env,
        c: &app.db()?,
        args,
    };
    match name {
        OVERVIEW => done(
            "Where purchasing stands.",
            ask.books("home", &json!({ "ship": args["ship"] }))?,
        ),
        CASES => ask.cases(),
        SHIPS => {
            let f = ask.books("frame", &json!({ "ship": null }))?;
            done(
                format!("{} ships.", list(&f, "ships").len()),
                json!({ "ships": f["ships"], "today": f["today"] }),
            )
        }
        PARTS => ask.parts(),
        STOCK => ask.stock(),
        REQUESTS => ask.documents("requests"),
        QUOTE_REQUESTS => ask.documents("quotes"),
        QUOTES => ask.quotes(),
        ORDERS => ask.orders(),
        PROGRESS => ask.progress(),
        DELIVERIES => ask.deliveries(),
        SUPPLIERS => ask.suppliers(),
        FILES => {
            let out = files::list(
                ask.c,
                &s(args, "owner"),
                args["owner_id"].as_i64().unwrap_or_default(),
            )?;
            done(format!("{} files.", list(&out, "files").len()), out)
        }
        SETTINGS => {
            let f = ask.books("frame", &json!({ "ship": null }))?;
            done("The settings.", f["prefs"].clone())
        }
        SENT_ORDERS => sent_orders(&ask),
        DUE_DATES => due_dates(&ask),
        _ => Err(not_found(name)),
    }
}

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    let env = app.env();
    // The model answers slowly: these three take the database only when they need it.
    let out = match name {
        READ_TEXT => reading::read(app, args).and_then(|mut out| {
            out.as_object_mut().map(|o| o.remove("text"));
            done("Nothing is saved yet. Show the user what was found.", out)
        }),
        WRITE_LETTER => letters::write(app, args)
            .and_then(|out| done("Nothing was sent. The user copies it into their mail.", out)),
        EXPORT => export::run(app, args).and_then(|out| {
            let mut answer = done(
                format!("{} is in the downloads folder.", word(&out, "name")),
                out.clone(),
            )?;
            answer["files"] = json!([out["file"]]);
            Ok(answer)
        }),
        _ => read(app, name, args),
    };
    said(&env, out)
}

// ---------- for other plugins ----------
fn span(args: &Value) -> Out<(String, String)> {
    let day = |key: &str| {
        let text = s(args, key);
        NaiveDate::parse_from_str(&text, "%Y-%m-%d")
            .ok()
            .filter(|d| d.to_string() == text)
            .ok_or_else(|| tell(format!("`{key}` must be a day like 2026-01-31.")))
    };
    let (from, to) = (day("from")?, day("to")?);
    let days = (to - from).num_days() + 1;
    if days < 1 {
        return Err(tell("`from` must not be after `to`."));
    }
    if days > SPAN {
        return Err(tell(format!(
            "At most {SPAN} days at once. These are {days}."
        )));
    }
    Ok((from.to_string(), to.to_string()))
}

/// The smallest unit of the currency, as a whole number.
fn minor(v: &Value, digits: u32) -> i64 {
    v.as_str().and_then(Dec::of).map_or(0, |d| d.minor(digits))
}

fn digits(env: &Env, c: &Connection, currency: &str) -> Out<u32> {
    let frame = books::run(env, c, "frame", &json!({ "ship": null }))?;
    Ok(list(&frame, "currencies")
        .iter()
        .find(|x| x["code"] == currency)
        .and_then(|x| x["digits"].as_u64())
        .map_or(2, |n| n as u32))
}

fn sent_orders(a: &Ask) -> Rpc {
    let (from, to) = span(a.args)?;
    let words: Vec<String> = s(a.args, "text")
        .to_lowercase()
        .split_whitespace()
        .map(String::from)
        .collect();
    let sql = "SELECT id FROM orders WHERE sample = 0 AND state IN ('sent', 'confirmed', 'changed') AND date BETWEEN ?1 AND ?2 ORDER BY date, id";
    let ids = db::all(a.c, sql, (&from, &to), |r| r.get::<_, i64>(0))?;
    // Only what was counted: a delivery that just arrived may still turn out otherwise.
    let came = "SELECT dl.order_line_id, sum(dl.received), sum(dl.returned) FROM delivery_lines dl JOIN deliveries d ON d.id = dl.delivery_id
        WHERE d.order_id = ?1 AND d.state = 'confirmed' GROUP BY dl.order_line_id";
    let (mut orders, mut more, mut decimals) = (vec![], false, Map::new());
    for id in ids {
        let o = a.books("orders.get", &json!({ "id": id, "agreed": true }))?;
        let lines = list(&o, "lines");
        let all = [
            word(&o, "number"),
            word(&o, "title"),
            word(&o["ship"], "name"),
            word(&o["supplier"], "name"),
        ];
        let all = all
            .into_iter()
            .chain(
                lines
                    .iter()
                    .flat_map(|l| [word(l, "name"), word(l, "number")]),
            )
            .collect::<Vec<_>>()
            .join("\n")
            .to_lowercase();
        if !words.iter().all(|w| all.contains(w)) {
            continue;
        }
        if orders.len() == GIVEN {
            more = true;
            break;
        }
        let sum = &o["sum"];
        let currency = word(sum, "currency");
        if !decimals.contains_key(currency) {
            decimals.insert(currency.into(), json!(digits(&a.env, a.c, currency)?));
        }
        let digits = decimals[currency].as_u64().unwrap_or(2) as u32;
        let money = |v: &Value| minor(v, digits);
        let came = db::all(a.c, came, [id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        let line = |l: &Value| {
            let (received, returned) = came
                .iter()
                .find(|c| l["id"] == c.0)
                .map_or((0, 0), |c| (c.1, c.2));
            json!({ "no": l["no"], "part_number": l["number"], "name": l["name"], "unit": l["unit"], "ordered": l["qty"], "received": acts::thousandths(received),
                "returned": acts::thousandths(returned), "price": acts::net(l), "amount": money(&l["amount"]) })
        };
        let extras: Vec<Value> = list(sum, "extras")
            .iter()
            .map(|x| json!({ "name": x["name"], "amount": money(&x["amount"]) }))
            .collect();
        orders.push(json!({ "id": id, "number": o["number"], "date": o["date"], "ship": o["ship"]["name"], "supplier": word(&o["supplier"], "name"), "currency": currency,
            "freight": money(&sum["freight"]), "packing": money(&sum["packing"]), "discount": money(&sum["discount_amount"]), "extras": extras, "total": money(&sum["total"]),
            "lines": lines.iter().map(line).collect::<Vec<_>>() }));
    }
    done(
        format!("{} orders.", orders.len()),
        json!({ "orders": orders, "more": more }),
    )
}

fn due_dates(a: &Ask) -> Rpc {
    let (from, to) = span(a.args)?;
    let sql = format!(
        "SELECT 'quote-' || q.id, 'reply_due', q.number, h.name, q.reply_by AS day FROM quote_requests q JOIN cases k ON k.id = q.case_id JOIN ships h ON h.id = k.ship_id
            WHERE q.sample = 0 AND k.closed_on IS NULL AND q.state = 'sent' AND q.reply_by BETWEEN ?1 AND ?2
            AND EXISTS (SELECT 1 FROM asked a WHERE a.quote_request_id = q.id AND a.state IN ('none', 'seen'))
        UNION ALL SELECT 'order-' || o.id, 'delivery', o.number, h.name, o.due FROM orders o JOIN cases k ON k.id = o.case_id JOIN ships h ON h.id = k.ship_id
            WHERE o.sample = 0 AND k.closed_on IS NULL AND o.state IN ('sent', 'confirmed', 'changed') AND o.due BETWEEN ?1 AND ?2
            AND EXISTS (SELECT 1 FROM order_lines l WHERE l.order_id = o.id AND l.qty - l.given_up > (SELECT coalesce(sum(dl.received + dl.returned), 0)
                FROM delivery_lines dl JOIN deliveries d ON d.id = dl.delivery_id WHERE dl.order_line_id = l.id AND d.state = 'confirmed'))
        ORDER BY day, 1 LIMIT {}",
        GIVEN + 1
    );
    let mut dates = db::all(a.c, &sql, (&from, &to), |r| {
        let title = [r.get::<_, String>(2)?, r.get::<_, String>(3)?].join(" · ");
        Ok(
            json!({ "id": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?, "title": title, "date": r.get::<_, String>(4)? }),
        )
    })?;
    let more = dates.len() > GIVEN;
    dates.truncate(GIVEN);
    done(
        format!("{} dates.", dates.len()),
        json!({ "dates": dates, "more": more }),
    )
}
