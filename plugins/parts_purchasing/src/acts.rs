//! What the changing tools do: every action is one method of `books`, or the same as a button around it, with what its card says.
use crate::answers::{list, said, word};
use crate::importing::Batch;
use crate::tools::*;
use crate::words::{Dec, with_commas};
use crate::{books, files, outside};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, OptionalExtension};
use plugin_kit::serde_json::{Map, Value, from_str, json};
use plugin_kit::tools::{Asked, Plan, done, tell};
use plugin_kit::{Env, db};

/// Things named one by one on a card.
const NAMED: usize = 10;

pub fn thousandths(n: i64) -> Value {
    from_str(&Dec(i128::from(n) * 10).text()).unwrap_or_default()
}

/// The price of one unit after the discount of its line.
pub fn net(line: &Value) -> Value {
    let of = |key: &str| line[key].as_str().and_then(Dec::of).unwrap_or_default().0;
    const WHOLE: i128 = 100 * 10_000;
    json!(
        Dec(((of("price") - of("discount")) * (WHOLE - of("discount_pct")) + WHOLE / 2) / WHOLE)
            .text()
    )
}

/// What an action cannot do without. The rest of what a schema names is optional.
fn needed(tool: &str, action: &str) -> &'static [&'static str] {
    match (tool, action) {
        (EDIT_CASE, _)
        | (EDIT_SHIP, "delete" | "delete_place")
        | (EDIT_PART | EDIT_SUPPLIER | EDIT_FILE | EDIT_DELIVERY, "delete") => &["id"],
        (EDIT_SHIP, "add") => &["name"],
        (EDIT_SHIP, "add_place") => &["ship_id", "name"],
        (EDIT_SHIP, "rename_place") => &["id", "name"],
        (
            EDIT_SHIP | EDIT_PART | EDIT_REQUEST | EDIT_QUOTE_REQUEST | EDIT_ORDER | EDIT_DELIVERY
            | EDIT_SUPPLIER,
            "change",
        ) => &["id", "ver"],
        (EDIT_PART, "add") => &["name", "unit"],
        (EDIT_PART, _) => &["rows"],
        (EDIT_STOCK, "count") => &["part_id", "ship_id", "qty", "seen"],
        (EDIT_STOCK, "use") => &["part_id", "ship_id", "qty"],
        (EDIT_STOCK, _) => &["part_id", "ship_id"],
        (EDIT_REQUEST, "create") => &["ship_id", "lines"],
        (EDIT_REQUEST, "create_from_low") => &["ship_id", "rows"],
        (EDIT_REQUEST, "copy") => &["from", "id"],
        (EDIT_REQUEST, "approve") | (EDIT_ORDER, "approve") => &["ids"],
        (EDIT_REQUEST, "return") => &["id", "reason"],
        (EDIT_QUOTE_REQUEST, "add_suppliers" | "remove_suppliers") => &["id", "ver", "suppliers"],
        (EDIT_QUOTE, "save") => &["asked_id", "lines"],
        (EDIT_QUOTE, "set_rate") => &["quote_request_id", "currency", "rate"],
        (EDIT_QUOTE, "mark") => &["asked_id", "state"],
        (EDIT_QUOTE, _) => &["asked_id", "hidden"],
        (EDIT_ORDER, "create_from_quotes") => &["quote_request_id", "stamp"],
        (EDIT_ORDER, "answer") => &["id", "kind"],
        (EDIT_PROGRESS, "add") => &["order_id", "kind"],
        (EDIT_PROGRESS, _) => &["id", "note"],
        (EDIT_DELIVERY, "record" | "finish") => &["order_id"],
        (EDIT_SUPPLIER, "add") => &["name"],
        (EDIT_SUPPLIER, "rate") => &["id", "stars"],
        (EDIT_SUPPLIER, _) => &["rating_id"],
        (EDIT_FILE, "attach") => &["owner", "owner_id", "path", "kind"],
        (EDIT_FILE, _) => &["id", "kind"],
        (EDIT_QUOTE_REQUEST | EDIT_ORDER, "create" | "record") | (EDIT_SETTINGS | SAMPLE, _) => &[],
        _ => &["id"],
    }
}

pub fn plan(a: &Asked) -> Out<Plan> {
    let missing: Vec<&str> = needed(a.tool, a.action)
        .iter()
        .copied()
        .filter(|k| a.args[*k].is_null())
        .collect();
    if !missing.is_empty() {
        return Err(tell(format!(
            "`{}` needs `{}`. Nothing was changed.",
            a.action,
            missing.join("`, `")
        )));
    }
    let too_many = a
        .args
        .as_object()
        .into_iter()
        .flatten()
        .find(|(_, v)| v.as_array().is_some_and(|v| v.len() > PAGE));
    if let Some((key, _)) = too_many {
        return Err(tell(format!(
            "At most {PAGE} `{key}` in one call. Nothing was changed."
        )));
    }
    let env = a.app.env();
    said(
        &env,
        Do {
            env: env.clone(),
            a,
            args: a.args,
        }
        .plan(),
    )
}

/// Tries an action and takes it back, so that what is refused is refused before the user is asked.
fn rehearse(env: &Env, c: &Connection, method: &str, args: &Value) -> Rpc {
    c.execute_batch("SAVEPOINT rehearsal")?;
    let out = books::run(env, c, method, args);
    c.execute_batch("ROLLBACK TO rehearsal; RELEASE rehearsal")?;
    out
}

/// The answers of a method that mean that nothing was saved.
fn refused(env: &Env, out: Value) -> Rpc {
    let t = |key: &str| env.texts.t(&env.lang, key, &[]);
    let why = if out["conflict"].is_object() {
        let rows: Vec<String> = list(&out["conflict"], "rows")
            .iter()
            .map(|r| {
                format!(
                    "{}: now {}, yours {}",
                    t(word(r, "label")),
                    r["now"],
                    r["mine"]
                )
            })
            .collect();
        format!(
            "It was changed since you read it and is now version {}. {}. Read it again first.",
            out["conflict"]["ver"],
            rows.join("; ")
        )
    } else if out["gone"] == true {
        t("error.gone")
    } else if out["locked"].is_object() {
        format!(
            "It is `{}` now and cannot be changed.",
            word(&out["locked"], "state")
        )
    } else if out["same"].is_object() {
        format!(
            "There is a part with the same name, number and maker: {} (id {}). Use that one, or give `same_ok`.",
            word(&out["same"], "name"),
            out["same"]["id"]
        )
    } else if out["moved"].is_object() {
        format!(
            "The quantity is {} by now. Count again, or give that as `seen`.",
            out["moved"]["qty"]
        )
    } else if out["left"].is_object() {
        format!(
            "{} lines are still to come and {} drafts or uncounted deliveries are open. Finish them, or use close_with_rest.",
            out["left"]["lines"], out["left"]["drafts"]
        )
    } else if out["changed"].is_array() {
        format!(
            "The quotes were changed since the comparison (lines {}). Read {QUOTES} again.",
            out["changed"]
        )
    } else if list(&out, "done").is_empty() && !list(&out, "failed").is_empty() {
        list(&out, "failed")
            .iter()
            .map(|f| {
                format!(
                    "{}: {}",
                    word(f, "number"),
                    outside::text(env, word(f, "why"))
                )
            })
            .collect::<Vec<_>>()
            .join("; ")
    } else {
        return Ok(out);
    };
    Err(tell(format!("Nothing was changed. {why}")))
}

/// What the assistant needs to go on. The reading tools give the rest.
fn brief(doc: &Value) -> Value {
    let mut out = Map::new();
    for key in [
        "id",
        "ver",
        "number",
        "state",
        "name",
        "title",
        "ship",
        "date",
        "due",
        "reply_by",
        "needs_approval",
        "done",
        "failed",
        "orders",
        "quote_request_id",
        "closed_on",
        "added",
        "changed",
        "rates",
        "files",
    ] {
        if !doc[key].is_null() {
            out.insert(key.into(), doc[key].clone());
        }
    }
    if doc["case"].is_object() {
        out.insert("case_id".into(), doc["case"]["id"].clone());
    }
    if doc["sum"].is_object() {
        out.insert("total".into(), doc["sum"]["total"].clone());
        out.insert("currency".into(), doc["sum"]["currency"].clone());
    }
    if let Some(can) = doc["can"].as_object() {
        out.insert(
            "can".into(),
            can.iter()
                .filter(|(_, v)| **v == true)
                .map(|(k, _)| json!(k))
                .collect(),
        );
    }
    let asked = |x: &Value| json!({ "asked_id": x["id"], "supplier": { "id": x["supplier"]["id"], "name": x["supplier"]["name"] }, "state": x["state"], "ver": x["ver"] });
    if doc["asked"].is_array() {
        out.insert(
            "asked".into(),
            list(doc, "asked").iter().map(asked).collect(),
        );
    }
    let line = |x: &Value| {
        if x["order_line_id"].is_null() {
            json!({ "id": x["id"], "name": x["name"], "qty": x["qty"] })
        } else {
            json!({ "order_line_id": x["order_line_id"], "name": x["name"], "received": x["received"] })
        }
    };
    if doc["lines"].is_array() {
        out.insert(
            "lines".into(),
            list(doc, "lines").iter().take(PAGE).map(line).collect(),
        );
        out.insert("line_count".into(), json!(list(doc, "lines").len()));
    }
    Value::Object(out)
}

/// Which supplier gets which line: as given, the cheapest of each, or all from one.
pub fn picks(env: &Env, c: &Connection, args: &Value) -> Out<Vec<Value>> {
    let given = list(args, "picks");
    if !given.is_empty() {
        return Ok(given.to_vec());
    }
    let ask = json!({ "id": args["quote_request_id"], "charges": args["charges"] != false, "picks": [], "cheapest": args["cheapest"] == true });
    if args["cheapest"] == true {
        return Ok(list(&books::run(env, c, "compare", &ask)?, "picks").to_vec());
    }
    let Some(all_to) = args["all_to"].as_i64() else {
        return Ok(vec![]);
    };
    let found = books::run(env, c, "compare", &ask)?;
    let has = |l: &&Value| {
        list(l, "cells")
            .iter()
            .any(|x| x["asked_id"] == all_to && x["state"] == "price")
    };
    Ok(list(&found, "lines")
        .iter()
        .filter(has)
        .map(|l| json!({ "line_id": l["id"], "asked_id": all_to }))
        .collect())
}

/// Two ways to write one discount: the one given takes the place of the other.
fn one_discount(fields: &mut Map<String, Value>) {
    for (a, b) in [("discount", "discount_pct"), ("discount_pct", "discount")] {
        if fields.get(a).is_some_and(|v| !v.is_null()) && !fields.contains_key(b) {
            fields.insert(b.into(), Value::Null);
        }
    }
}

struct Do<'a> {
    env: Env,
    a: &'a Asked<'a>,
    args: &'a Value,
}

type Rows = Vec<(String, String)>;

impl Do<'_> {
    fn books(&self, method: &str, args: &Value) -> Rpc {
        books::run(&self.env, self.a.db, method, args)
    }

    fn get(&self, method: &str) -> Rpc {
        self.books(method, &json!({ "id": self.args["id"] }))
    }

    /// The arguments with these names that were given.
    fn given(&self, keys: &[&str]) -> Map<String, Value> {
        keys.iter()
            .filter_map(|k| Some((k.to_string(), self.args.get(*k)?.clone())))
            .collect()
    }

    /// Everything given but these.
    fn fields(&self, without: &[&str]) -> Map<String, Value> {
        let all = self.args.as_object().into_iter().flatten();
        let mut out: Map<String, Value> = all
            .filter(|(k, _)| {
                !["action", "id", "ver", "lines", "remove_lines"].contains(&k.as_str())
                    && !without.contains(&k.as_str())
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        one_discount(&mut out);
        out
    }

    // ---------- without a card ----------
    fn quiet(&self, method: &'static str, args: Value, what: &'static str) -> Out<Plan> {
        let env = self.env.clone();
        Ok(Plan::quiet(move |c| {
            let out =
                said(&env, books::run(&env, c, method, &args)).and_then(|v| refused(&env, v))?;
            done(what, brief(&out))
        }))
    }

    fn by_id(&self, method: &'static str, what: &'static str) -> Out<Plan> {
        self.quiet(method, json!({ "id": self.args["id"] }), what)
    }

    /// A save of a document: the lines given are put into the ones there are.
    fn save(
        &self,
        method: &'static str,
        get: &str,
        mut fields: Map<String, Value>,
        what: &'static str,
    ) -> Out<Plan> {
        let suppliers = fields.remove("suppliers");
        let mut args = json!({ "id": self.args["id"], "ver": self.args["ver"], "fields": fields });
        if let Some(lines) = self.lines(get)? {
            args["lines"] = json!(lines);
        }
        if let Some(all) = suppliers {
            args["suppliers"] = all;
        }
        self.quiet(method, args, what)
    }

    fn lines(&self, get: &str) -> Out<Option<Vec<Value>>> {
        let (given, gone) = (list(self.args, "lines"), list(self.args, "remove_lines"));
        if given.is_empty() && gone.is_empty() {
            return Ok(None);
        }
        let ready = |l: &Value| {
            let mut l = l.as_object().cloned().unwrap_or_default();
            one_discount(&mut l);
            Value::Object(l)
        };
        if self.args["id"].is_null() {
            return Ok(Some(
                given
                    .iter()
                    .map(|l| {
                        let mut l = ready(l);
                        l.as_object_mut().map(|o| o.remove("id"));
                        l
                    })
                    .collect(),
            ));
        }
        let doc = self.get(get)?;
        let there: Vec<&Value> = list(&doc, "lines").iter().map(|l| &l["id"]).collect();
        if let Some(l) = given
            .iter()
            .map(|l| &l["id"])
            .filter(|id| !id.is_null())
            .chain(gone)
            .find(|id| !there.contains(id))
        {
            return Err(tell(format!(
                "Line {l} is not in this document. Nothing was changed."
            )));
        }
        let kept = there.iter().filter(|id| !gone.contains(id)).map(|id| {
            given
                .iter()
                .find(|l| l["id"] == **id)
                .map_or_else(|| json!({ "id": id }), ready)
        });
        Ok(Some(
            kept.chain(given.iter().filter(|l| l["id"].is_null()).map(ready))
                .collect(),
        ))
    }

    /// The quote as it is with what was given put in. A line without `line_id` nobody asked for.
    fn quote(&self) -> Out<Plan> {
        let asked = &self.args["asked_id"];
        let now = self.books("quote.get", &json!({ "id": asked, "old": 0 }))?;
        let given = list(self.args, "lines");
        if let Some(l) = given.iter().find(|l| {
            !l["line_id"].is_null()
                && !list(&now, "lines")
                    .iter()
                    .any(|n| n["line_id"] == l["line_id"])
        }) {
            return Err(tell(format!(
                "Line {} was not asked for in this quote request. Nothing was changed.",
                l["line_id"]
            )));
        }
        let put = |onto: &Value, l: &Value| {
            let mut l = l.as_object().cloned().unwrap_or_default();
            one_discount(&mut l);
            if l.get("declined")
                .is_some_and(|d| d.as_str().is_some_and(|d| !d.is_empty()))
            {
                l.insert("price".into(), Value::Null);
            } else if l.get("price").is_some_and(|p| !p.is_null()) {
                l.insert("declined".into(), json!(""));
            }
            let mut out = onto.as_object().cloned().unwrap_or_default();
            out.extend(l);
            Value::Object(out)
        };
        let mut lines = vec![];
        for n in list(&now, "lines") {
            let new = given.iter().find(|l| l["line_id"] == n["line_id"]);
            if new.is_some() || !n["price"].is_null() || !word(n, "declined").is_empty() {
                lines.push(new.map_or_else(|| n.clone(), |l| put(n, l)));
            }
        }
        let same = |a: &Value, b: &Value| {
            word(a, "name").trim().to_lowercase() == word(b, "name").trim().to_lowercase()
        };
        let extra: Vec<&Value> = given.iter().filter(|l| l["line_id"].is_null()).collect();
        let old = list(&now, "extra_lines");
        let kept = old.iter().map(|o| {
            extra
                .iter()
                .find(|l| same(l, o))
                .map_or_else(|| o.clone(), |l| put(o, l))
        });
        let extra_lines: Vec<Value> = kept
            .chain(
                extra
                    .iter()
                    .filter(|l| !old.iter().any(|o| same(l, o)))
                    .map(|l| put(&json!({}), l)),
            )
            .collect();
        let args = json!({ "id": asked, "ver": self.args["ver"], "fields": self.fields(&["asked_id", "again"]), "lines": lines, "extra_lines": extra_lines, "again": self.args["again"] == true });
        self.quiet("quote.save", args, "The quote is saved.")
    }

    fn change_suppliers(&self, add: bool) -> Out<Plan> {
        let doc = self.get("quotes.get")?;
        let mut all: Vec<Value> = list(&doc, "asked")
            .iter()
            .map(|x| x["supplier"]["id"].clone())
            .collect();
        for s in list(self.args, "suppliers") {
            match (add, all.contains(s)) {
                (true, false) => all.push(s.clone()),
                (false, true) => all.retain(|x| x != s),
                (true, true) => {}
                (false, false) => {
                    return Err(tell(format!(
                        "Supplier {s} is not asked in this quote request. Nothing was changed."
                    )));
                }
            }
        }
        self.quiet("quotes.save", json!({ "id": self.args["id"], "ver": self.args["ver"], "fields": {}, "suppliers": all }), "The suppliers are changed.")
    }

    /// A delivery with the lines given. In a new one the lines not named did not come.
    fn delivery(&self) -> Out<Plan> {
        let (id, order) = (&self.args["id"], &self.args["order_id"]);
        let new = id.is_null();
        let mut args = json!({ "id": id, "order_id": order, "ver": self.args["ver"], "fields": self.given(&["date", "memo"]) });
        let given = list(self.args, "lines");
        if new && given.is_empty() && self.args["lines"].is_array() {
            return Err(tell(
                "`lines` is empty, so nothing would have come. Give the lines that came, or leave `lines` out when all of it came. Nothing was changed.",
            ));
        }
        if !given.is_empty() {
            let doc = self.books(
                "deliveries.get",
                &if new {
                    json!({ "order_id": order })
                } else {
                    json!({ "id": id })
                },
            )?;
            if let Some(l) = given.iter().find(|l| {
                !list(&doc, "lines")
                    .iter()
                    .any(|n| n["order_line_id"] == l["order_line_id"])
            }) {
                return Err(tell(format!(
                    "Line {} is not in this order. Nothing was changed.",
                    l["order_line_id"]
                )));
            }
            let one = |n: &Value| {
                let mut out = n.clone();
                let set = given
                    .iter()
                    .find(|l| l["order_line_id"] == n["order_line_id"]);
                if let (Some(out), Some(set)) =
                    (out.as_object_mut(), set.and_then(Value::as_object))
                {
                    out.extend(set.clone());
                    // What was received follows from what was sent back when only that is told.
                    if set.contains_key("returned") && !set.contains_key("received") {
                        out.remove("received");
                    }
                    if n["part_unit"].is_string()
                        && n["part_unit"] != n["unit"]
                        && !set.contains_key("stock_qty")
                        && set.contains_key("received")
                    {
                        out.remove("stock_qty");
                    }
                } else if new {
                    for key in ["received", "returned", "damaged"] {
                        out[key] = json!(0);
                    }
                }
                out
            };
            args["lines"] = list(&doc, "lines").iter().map(one).collect();
        }
        self.quiet(
            "deliveries.save",
            args,
            "The delivery is saved. It is in the stock after the count is confirmed.",
        )
    }

    /// An order that was placed elsewhere: saved, and at once past the draft.
    fn record(&self) -> Out<Plan> {
        let mut fields = self.fields(&[]);
        fields.insert("record_only".into(), json!(true));
        let mut args = json!({ "id": null, "ver": null, "fields": fields });
        if let Some(lines) = self.lines("orders.get")? {
            args["lines"] = json!(lines);
        }
        let env = self.env.clone();
        Ok(Plan::quiet(move |c| {
            let run = |method: &str, args: &Value| {
                said(&env, books::run(&env, c, method, args)).and_then(|v| refused(&env, v))
            };
            let made = run("orders.save", &args)?;
            let out = run(
                "orders.send",
                &json!({ "id": made["id"], "on": made["date"], "decline_others": false }),
            )?;
            done("The order is written down.", brief(&out))
        }))
    }

    fn order_picks(&self) -> Out<Plan> {
        let picks = picks(&self.env, self.a.db, self.args)?;
        if picks.is_empty() {
            return Err(user("error.no_picks"));
        }
        let args = json!({ "id": self.args["quote_request_id"], "charges": self.args["charges"] != false, "picks": picks, "stamp": self.args["stamp"] });
        let env = self.env.clone();
        Ok(Plan::quiet(move |c| {
            let run = |method: &str, args: &Value| {
                said(&env, books::run(&env, c, method, args)).and_then(|v| refused(&env, v))
            };
            let made = run("orders.from_quotes", &args)?;
            let orders = list(&made, "orders")
                .iter()
                .map(|id| Ok(brief(&run("orders.get", &json!({ "id": id }))?)))
                .collect::<Out<Vec<Value>>>()?;
            done(
                format!("{} draft orders.", orders.len()),
                json!({ "orders": orders }),
            )
        }))
    }

    fn add_many(&self) -> Out<Plan> {
        let (env, rows, ship) = (
            self.env.clone(),
            list(self.args, "rows").to_vec(),
            self.args["ship"].as_i64(),
        );
        Ok(Plan::quiet(move |c| {
            let batch = Batch::of(&rows, ship);
            let seen = said(&env, crate::importing::check(&env, c, &batch))?;
            if seen["bad"] != 0 {
                let why = |r: &Value| {
                    format!("row {}: {}", r["row"], outside::text(&env, word(r, "why")))
                };
                let bad: Vec<String> = list(&seen, "rows")
                    .iter()
                    .filter(|r| r["status"] == "bad")
                    .map(why)
                    .collect();
                return Err(tell(format!("Nothing was added. {}", bad.join("; "))));
            }
            let out = said(&env, crate::importing::take(&env, c, &batch))?;
            done(
                format!("{} added, {} changed.", out["added"], out["changed"]),
                out,
            )
        }))
    }

    fn stock(&self, method: &'static str, keys: &[&str]) -> Out<Plan> {
        let (env, args, ship) = (
            self.env.clone(),
            Value::Object(self.given(keys)),
            self.args["ship_id"].clone(),
        );
        Ok(Plan::quiet(move |c| {
            let out =
                said(&env, books::run(&env, c, method, &args)).and_then(|v| refused(&env, v))?;
            let on = list(&out, "stock")
                .iter()
                .find(|x| x["ship"]["id"] == ship)
                .cloned()
                .unwrap_or_default();
            done(
                format!("{} is saved.", word(&out, "name")),
                json!({ "id": out["id"], "name": out["name"], "unit": out["unit"], "stock": on }),
            )
        }))
    }

    fn file(&self, method: &'static str) -> Out<Plan> {
        let (env, args) = (self.env.clone(), self.args.clone());
        Ok(Plan::quiet(move |c| {
            let out = said(
                &env,
                if method == "files.add" {
                    files::attach_own(&env, c, &args)
                } else {
                    files::run(&env, c, method, &args)
                },
            )?;
            done("The file is saved.", out)
        }))
    }

    // ---------- with a card ----------
    fn label(&self, key: &str) -> String {
        self.a.t(&format!("card.{key}"), &[])
    }

    fn row(&self, key: &str, value: impl Into<String>) -> (String, String) {
        (self.label(key), value.into())
    }

    /// The first of many, and how many more there are.
    fn named(&self, all: &[String]) -> String {
        let mut out: Vec<String> = all.iter().take(NAMED).cloned().collect();
        if all.len() > NAMED {
            out.push(
                self.a
                    .t("card.more", &[("n", (all.len() - NAMED).to_string())]),
            );
        }
        out.join("\n")
    }

    fn says(&self, all: &[Value]) -> Vec<String> {
        let one = |x: &Value| {
            let vars: Vec<(&str, String)> = x["vars"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, v)| {
                    (
                        k.as_str(),
                        v.as_str().map_or_else(|| v.to_string(), String::from),
                    )
                })
                .collect();
            self.a.t(word(x, "key"), &vars)
        };
        all.iter().map(one).collect()
    }

    fn total(&self, doc: &Value) -> String {
        format!(
            "{} {}",
            with_commas(word(&doc["sum"], "total")),
            word(&doc["sum"], "currency")
        )
    }

    /// Number, ship, title, supplier, lines and total, as far as a document has them.
    fn head(&self, doc: &Value) -> Rows {
        let mut out = vec![];
        for (key, text) in [
            ("number", word(doc, "number")),
            ("ship", word(&doc["ship"], "name")),
            ("subject", word(doc, "title")),
            ("supplier", word(&doc["supplier"], "name")),
        ] {
            if !text.is_empty() {
                out.push(self.row(key, text));
            }
        }
        if doc["lines"].is_array() {
            out.push(self.row("lines", list(doc, "lines").len().to_string()));
        }
        if doc["sum"].is_object() {
            out.push(self.row("total", self.total(doc)));
        }
        out
    }

    /// A card for a method. `seen` is what it would change: other than that when the user has answered, nothing is done.
    fn card(
        &self,
        title: &str,
        rows: Rows,
        seen: &Value,
        method: &'static str,
        args: Value,
        what: &'static str,
    ) -> Out<Plan> {
        refused(&self.env, rehearse(&self.env, self.a.db, method, &args)?)?;
        let env = self.env.clone();
        let touches = json!([seen, args]).to_string();
        Ok(Plan::card(self.label(title), rows, &touches, move |c| {
            let out =
                said(&env, books::run(&env, c, method, &args)).and_then(|v| refused(&env, v))?;
            done(what, brief(&out))
        }))
    }

    /// One document and one method that takes its id.
    fn about(
        &self,
        get: &str,
        title: &str,
        more: impl FnOnce(&Value, &mut Rows),
        method: &'static str,
        what: &'static str,
    ) -> Out<Plan> {
        let doc = self.get(get)?;
        let mut rows = self.head(&doc);
        more(&doc, &mut rows);
        self.card(
            title,
            rows,
            &doc,
            method,
            json!({ "id": self.args["id"] }),
            what,
        )
    }

    fn approve(&self, orders: bool) -> Out<Plan> {
        let get = if orders { "orders.get" } else { "requests.get" };
        let docs = list(self.args, "ids")
            .iter()
            .map(|id| self.books(get, &json!({ "id": id })))
            .collect::<Out<Vec<Value>>>()?;
        let frame = self.books("frame", &json!({ "ship": null }))?;
        let by = self.args["by"]
            .as_str()
            .map(str::trim)
            .filter(|b| !b.is_empty())
            .unwrap_or(word(&frame["prefs"], "approver"))
            .to_string();
        let one = |d: &Value| {
            let n = self
                .a
                .t("card.n_lines", &[("n", list(d, "lines").len().to_string())]);
            let mut parts = vec![
                word(d, "number").to_string(),
                word(&d["ship"], "name").into(),
                word(d, "title").into(),
                word(&d["supplier"], "name").into(),
                n,
            ];
            if orders {
                parts.push(self.total(d));
            }
            parts.retain(|p| !p.is_empty());
            parts.join(" · ")
        };
        let mut rows = vec![
            self.row("count", docs.len().to_string()),
            self.row("which", docs.iter().map(one).collect::<Vec<_>>().join("\n")),
        ];
        let odd: Vec<String> = docs
            .iter()
            .flat_map(|d| self.says(list(d, "odd")))
            .collect();
        if !odd.is_empty() {
            rows.push(self.row("unusual", self.named(&odd)));
        }
        rows.push(self.row("by", by.clone()));
        let (title, method, what) = if orders {
            ("approve_orders", "orders.approve", "Approved.")
        } else {
            ("approve_requests", "requests.approve", "Approved.")
        };
        self.card(
            title,
            rows,
            &json!(docs),
            method,
            json!({ "ids": self.args["ids"], "by": by }),
            what,
        )
    }

    fn send_order(&self) -> Out<Plan> {
        let doc = self.get("orders.get")?;
        let check = self.get("orders.send_check")?;
        let mut rows = self.head(&doc);
        let others: Vec<String> = list(&check, "others")
            .iter()
            .map(|x| word(x, "name").to_string())
            .collect();
        if !others.is_empty() && self.args["decline_others"] != false {
            rows.push(self.row("declined_too", self.named(&others)));
        }
        let mut odd = self.says(list(&check, "odd"));
        odd.extend(self.says(list(&check["papers"], "says")));
        if !odd.is_empty() {
            rows.push(self.row("unusual", self.named(&odd)));
        }
        let args = Value::Object(self.given(&["id", "on", "decline_others"]));
        self.card(
            "send_order",
            rows,
            &json!([doc, check]),
            "orders.send",
            args,
            "Marked as sent. The user sends the order to the supplier.",
        )
    }

    /// What the supplier changed, old and new.
    fn changes(&self, doc: &Value) -> Vec<String> {
        let mut out = vec![];
        for l in list(doc, "lines") {
            for w in list(l, "was")
                .iter()
                .filter(|w| w["on"] == doc["answered_on"])
            {
                let field = word(w, "field");
                let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from);
                out.push(format!(
                    "{} · {}: {} → {}",
                    word(l, "name"),
                    self.a.t(&format!("field.{field}"), &[]),
                    text(&w["from"]),
                    text(&l[field])
                ));
            }
        }
        if let Some(due) = doc["answer"]["due"].as_str() {
            out.push(format!("{}: {due}", self.a.t("field.due", &[])));
        }
        out
    }

    fn left(&self, doc: &Value) -> Vec<String> {
        list(doc, "lines")
            .iter()
            .filter(|l| l["left"].as_f64().unwrap_or(0.0) > 0.0)
            .map(|l| format!("{} {} {}", word(l, "name"), l["left"], word(l, "unit")))
            .collect()
    }

    fn received(&self, doc: &Value) -> Rows {
        let mut rows = vec![
            self.row("number", word(&doc["order"], "number")),
            self.row("ship", word(&doc["ship"], "name")),
            self.row("supplier", word(&doc["supplier"], "name")),
            self.row("date", word(doc, "date")),
        ];
        let all = list(doc, "lines");
        let one = |key: &'static str| move |l: &&Value| l[key].as_f64().unwrap_or(0.0) > 0.0;
        let text =
            |l: &Value, key: &str| format!("{} {} {}", word(l, "name"), l[key], word(l, "unit"));
        for (label, key) in [
            ("came", "received"),
            ("returned", "returned"),
            ("damaged", "damaged"),
            ("missing", "missing"),
        ] {
            let lines: Vec<String> = all.iter().filter(one(key)).map(|l| text(l, key)).collect();
            if !lines.is_empty() {
                rows.push(self.row(label, self.named(&lines)));
            }
        }
        let stock =
            |l: &&Value| l["to_stock"] == true && l["stock_qty"].as_f64().unwrap_or(0.0) > 0.0;
        let lines: Vec<String> = all
            .iter()
            .filter(stock)
            .map(|l| {
                format!(
                    "{} {} {}",
                    word(l, "name"),
                    l["stock_qty"],
                    l["part_unit"].as_str().unwrap_or(word(l, "unit"))
                )
            })
            .collect();
        if !lines.is_empty() {
            rows.push(self.row("stock", self.named(&lines)));
        }
        rows
    }

    fn close(&self) -> Out<Plan> {
        let id = &self.args["id"];
        let left = rehearse(
            &self.env,
            self.a.db,
            "cases.close",
            &json!({ "id": id, "sure": false }),
        )?["left"]
            .clone();
        if self.a.action == "close" {
            return self.quiet(
                "cases.close",
                json!({ "id": id, "sure": false }),
                "The case is closed.",
            );
        }
        let sql = "SELECT h.name, coalesce((SELECT number FROM requests WHERE case_id = k.id ORDER BY id LIMIT 1), (SELECT number FROM quote_requests WHERE case_id = k.id ORDER BY id LIMIT 1),
            (SELECT number FROM orders WHERE case_id = k.id ORDER BY id LIMIT 1), '') FROM cases k JOIN ships h ON h.id = k.ship_id WHERE k.id = ?1";
        let (ship, number) = self
            .a
            .db
            .query_row(sql, [id.as_i64()], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .optional()?
            .ok_or_else(|| user("error.gone"))?;
        let mut rows = vec![self.row("number", number), self.row("ship", ship)];
        for key in ["lines", "drafts"] {
            if let Some(n) = left[key].as_i64() {
                rows.push(self.row(&format!("left_{key}"), n.to_string()));
            }
        }
        self.card(
            "close_case",
            rows,
            &left,
            "cases.close",
            json!({ "id": id, "sure": true }),
            "The case is closed.",
        )
    }

    fn ships(&self) -> Out<Plan> {
        let id = &self.args["id"];
        match self.a.action {
            "add" => self.quiet(
                "ships.save",
                json!({ "id": null, "ver": null, "fields": self.fields(&[]) }),
                "The ship is added.",
            ),
            "change" => self.quiet(
                "ships.save",
                json!({ "id": id, "ver": self.args["ver"], "fields": self.fields(&[]) }),
                "The ship is changed.",
            ),
            "add_place" => self.quiet(
                "places.save",
                json!({ "id": null, "ship_id": self.args["ship_id"], "name": self.args["name"] }),
                "The storage place is added.",
            ),
            action => {
                let frame = self.books("frame", &json!({ "ship": null }))?;
                let ships = list(&frame, "ships");
                let gone = || user("error.gone");
                if action == "delete" {
                    let ship = ships.iter().find(|s| s["id"] == *id).ok_or_else(gone)?;
                    return self.card(
                        "delete_ship",
                        vec![
                            self.row("ship", word(ship, "name")),
                            self.row("places", list(ship, "places").len().to_string()),
                        ],
                        ship,
                        "ships.delete",
                        json!({ "id": id }),
                        "The ship is removed.",
                    );
                }
                let (ship, place) = ships
                    .iter()
                    .find_map(|s| Some((s, list(s, "places").iter().find(|p| p["id"] == *id)?)))
                    .ok_or_else(gone)?;
                if action == "rename_place" {
                    return self.quiet(
                        "places.save",
                        json!({ "id": id, "ship_id": ship["id"], "name": self.args["name"] }),
                        "The storage place is renamed.",
                    );
                }
                let parts = db::count(
                    self.a.db,
                    "SELECT count(*) FROM stock WHERE place_id = ?1",
                    [id.as_i64()],
                )?;
                let rows = vec![
                    self.row("ship", word(ship, "name")),
                    self.row("place", word(place, "name")),
                    self.row("parts_there", parts.to_string()),
                ];
                self.card(
                    "delete_place",
                    rows,
                    &json!([place, parts]),
                    "places.delete",
                    json!({ "id": id, "sure": true }),
                    "The storage place is removed.",
                )
            }
        }
    }

    fn requests(&self) -> Out<Plan> {
        let id = &self.args["id"];
        match self.a.action {
            "create" => self.save(
                "requests.save",
                "requests.get",
                self.fields(&[]),
                "A draft request is made.",
            ),
            "change" => self.save(
                "requests.save",
                "requests.get",
                self.fields(&[]),
                "The request is changed.",
            ),
            "create_from_low" => self.quiet(
                "requests.fill",
                json!({ "ship_id": self.args["ship_id"], "rows": self.args["rows"] }),
                "A draft request is made.",
            ),
            "copy" => self.quiet(
                "requests.copy",
                json!({ "kind": self.args["from"], "id": id }),
                "A draft request is made.",
            ),
            "submit" => self.by_id("requests.submit", "It waits for approval."),
            "withdraw" => self.by_id("requests.withdraw", "It is a draft again."),
            "unapprove" => self.by_id("requests.unapprove", "The approval is taken back."),
            "return" => self.quiet(
                "requests.return",
                json!({ "id": id, "reason": self.args["reason"] }),
                "It is sent back.",
            ),
            "approve" => self.approve(false),
            _ => self.about(
                "requests.get",
                "delete_request",
                |_, _| (),
                "requests.delete",
                "The request is removed.",
            ),
        }
    }

    fn quote_requests(&self) -> Out<Plan> {
        match self.a.action {
            "create" => self.save(
                "quotes.save",
                "quotes.get",
                self.fields(&[]),
                "A draft quote request is made.",
            ),
            "change" => self.save(
                "quotes.save",
                "quotes.get",
                self.fields(&[]),
                "The quote request is changed.",
            ),
            "add_suppliers" => self.change_suppliers(true),
            "remove_suppliers" => self.change_suppliers(false),
            "finish" => self.by_id("quotes.finish", "The quote request is done."),
            "copy" => self.by_id("quotes.copy", "A draft quote request is made."),
            action => {
                let more = |doc: &Value, rows: &mut Rows| {
                    let names: Vec<String> = list(doc, "asked")
                        .iter()
                        .map(|x| word(&x["supplier"], "name").to_string())
                        .collect();
                    rows.push(self.row("suppliers", names.join("\n")));
                    let papers = self.says(list(&doc["papers"], "says"));
                    if action == "mark_sent" && !papers.is_empty() {
                        rows.push(self.row("unusual", self.named(&papers)));
                    }
                };
                if action == "mark_sent" {
                    self.about(
                        "quotes.get",
                        "send_quote_request",
                        more,
                        "quotes.send",
                        "Marked as sent. The user sends the letter to each supplier.",
                    )
                } else {
                    self.about(
                        "quotes.get",
                        "delete_quote_request",
                        more,
                        "quotes.delete",
                        "The quote request is removed.",
                    )
                }
            }
        }
    }

    fn quotes(&self) -> Out<Plan> {
        let asked = &self.args["asked_id"];
        match self.a.action {
            "save" => self.quote(),
            "set_rate" => self.quiet("rates.set", json!({ "id": self.args["quote_request_id"], "currency": self.args["currency"], "rate": self.args["rate"] }), "The rate is set."),
            "mark" => self.quiet("asked.mark", json!({ "id": asked, "state": self.args["state"], "reason": self.args["reason"], "note": self.args["note"] }), "It is noted."),
            _ => self.quiet("compare.hide", json!({ "asked_id": asked, "hidden": self.args["hidden"] }), "The comparison is changed."),
        }
    }

    fn orders(&self) -> Out<Plan> {
        match self.a.action {
            "create_from_quotes" => self.order_picks(),
            "create" => self.save(
                "orders.save",
                "orders.get",
                self.fields(&[]),
                "A draft order is made.",
            ),
            "record" => self.record(),
            "change" => self.save(
                "orders.save",
                "orders.get",
                self.fields(&[]),
                "The order is changed.",
            ),
            "approve" => self.approve(true),
            "mark_sent" => self.send_order(),
            "answer" => {
                let mut args =
                    self.given(&["id", "kind", "on", "reason", "note", "due", "freight"]);
                args.insert("lines".into(), json!(list(self.args, "changes")));
                self.quiet("orders.answer", Value::Object(args), "The answer is noted.")
            }
            "take" => self.about(
                "orders.get",
                "take_order",
                |d, rows| rows.push(self.row("changes", self.named(&self.changes(d)))),
                "orders.take",
                "The order has the new values.",
            ),
            "revise" => self.about(
                "orders.get",
                "revise_order",
                |d, rows| rows.push(self.row("left", self.named(&self.left(d)))),
                "orders.revise",
                "The old order is closed and a new draft is made.",
            ),
            "cancel" => {
                let doc = self.get("orders.get")?;
                let mut rows = self.head(&doc);
                if let Some(note) = self.args["note"].as_str().filter(|n| !n.is_empty()) {
                    rows.push(self.row("note", note));
                }
                self.card(
                    "cancel_order",
                    rows,
                    &doc,
                    "orders.cancel",
                    Value::Object(self.given(&["id", "note"])),
                    "The order is cancelled. The user tells the supplier.",
                )
            }
            "elsewhere" => self.by_id("orders.elsewhere", "The comparison is open again."),
            _ => self.about(
                "orders.get",
                "delete_order",
                |_, _| (),
                "orders.delete",
                "The order is removed.",
            ),
        }
    }

    fn deliveries(&self) -> Out<Plan> {
        let (title, method, what) = match self.a.action {
            "record" | "change" => return self.delivery(),
            "finish" => {
                let args = json!({ "id": self.args["order_id"] });
                let doc = self.books("orders.get", &args)?;
                let mut rows = self.head(&doc);
                rows.push(self.row("left", self.named(&self.left(&doc))));
                return self.card(
                    "finish_order",
                    rows,
                    &doc,
                    "orders.finish",
                    args,
                    "The rest will not come.",
                );
            }
            "confirm" => (
                "confirm_delivery",
                "deliveries.confirm",
                "The count is confirmed.",
            ),
            "unconfirm" => (
                "unconfirm_delivery",
                "deliveries.unconfirm",
                "The confirmation is taken back.",
            ),
            _ => (
                "delete_delivery",
                "deliveries.delete",
                "The delivery is removed.",
            ),
        };
        let doc = self.get("deliveries.get")?;
        self.card(
            title,
            self.received(&doc),
            &doc,
            method,
            json!({ "id": self.args["id"] }),
            what,
        )
    }

    fn suppliers(&self) -> Out<Plan> {
        let id = &self.args["id"];
        match self.a.action {
            "add" => self.quiet(
                "suppliers.save",
                json!({ "id": null, "ver": null, "fields": self.fields(&[]) }),
                "The supplier is added.",
            ),
            "change" => self.quiet(
                "suppliers.save",
                json!({ "id": id, "ver": self.args["ver"], "fields": self.fields(&[]) }),
                "The supplier is changed.",
            ),
            "rate" => self.quiet(
                "suppliers.rate",
                json!({ "id": id, "stars": self.args["stars"], "reason": self.args["reason"] }),
                "The stars are given.",
            ),
            "unrate" => self.quiet(
                "suppliers.unrate",
                json!({ "rating_id": self.args["rating_id"] }),
                "The stars are taken back.",
            ),
            _ => {
                let doc = self.get("suppliers.get")?;
                let rows = vec![
                    self.row("supplier", word(&doc, "name")),
                    self.row("ratings", list(&doc, "ratings").len().to_string()),
                ];
                self.card(
                    "delete_supplier",
                    rows,
                    &doc,
                    "suppliers.delete",
                    json!({ "id": id }),
                    "The supplier is removed.",
                )
            }
        }
    }

    fn plan(&self) -> Out<Plan> {
        let id = &self.args["id"];
        match (self.a.tool, self.a.action) {
            (EDIT_CASE, "reopen") => self.by_id("cases.open", "The case is open again."),
            (EDIT_CASE, _) => self.close(),
            (EDIT_SHIP, _) => self.ships(),
            (EDIT_PART, "add_many") => self.add_many(),
            (EDIT_PART, "delete") => {
                let doc = self.get("part.get")?;
                let rows = vec![self.row("part", word(&doc, "name")), self.row("part_number", word(&doc, "number"))];
                self.card("delete_part", rows, &doc, "part.delete", json!({ "id": id }), "The part is removed.")
            }
            (EDIT_PART, _) => self.quiet("part.save", json!({ "id": id, "ver": self.args["ver"], "fields": self.fields(&["same_ok"]), "same_ok": self.args["same_ok"] == true }), "The part is saved."),
            (EDIT_STOCK, "set_levels") => self.stock("stock.set", &["part_id", "ship_id", "ver", "min", "max", "place_id", "memo"]),
            (EDIT_STOCK, "use") => self.stock("stock.use", &["part_id", "ship_id", "qty", "date", "used_for", "reason"]),
            (EDIT_STOCK, _) => self.stock("stock.count", &["part_id", "ship_id", "qty", "seen", "date", "reason"]),
            (EDIT_REQUEST, _) => self.requests(),
            (EDIT_QUOTE_REQUEST, _) => self.quote_requests(),
            (EDIT_QUOTE, _) => self.quotes(),
            (EDIT_ORDER, _) => self.orders(),
            (EDIT_PROGRESS, "add") => self.quiet("progress.add", Value::Object(self.given(&["order_id", "kind", "date", "note", "shipped_on", "tracking", "tracking_url", "due"])), "The note is added."),
            (EDIT_PROGRESS, _) => self.quiet("progress.edit", json!({ "id": id, "note": self.args["note"] }), "The note is changed."),
            (EDIT_DELIVERY, _) => self.deliveries(),
            (EDIT_SUPPLIER, _) => self.suppliers(),
            (EDIT_FILE, "attach") => self.file("files.add"),
            (EDIT_FILE, "set_kind") => self.file("files.kind"),
            (EDIT_FILE, _) => {
                let f = files::get(self.a.db, id.as_i64().unwrap_or_default())?;
                let rows = vec![self.row("file", f.name.clone()), self.row("kind", self.a.t(&format!("enum.file_kind.{}", f.kind), &[]))];
                let (env, args) = (self.env.clone(), json!({ "id": id }));
                Ok(Plan::card(self.label("delete_file"), rows, &json!([id, f.name, f.kind, f.owner, f.owner_id]).to_string(), move |c| {
                    done("The file is removed.", said(&env, files::run(&env, c, "files.delete", &args))?)
                }))
            }
            (EDIT_SETTINGS, "change") => {
                let fields = self.fields(&[]);
                if fields.contains_key("limit") {
                    return Err(tell("`limit` changes with change_limit. Nothing was changed."));
                }
                let now = self.books("frame", &json!({ "ship": null }))?["prefs"].clone();
                let moved = fields.get("base").is_some_and(|b| *b != now["base"]);
                if moved && !word(&now, "limit").is_empty() {
                    return Err(tell(
                        "Another base currency changes what the limit is worth, so the user has to approve it: call change_limit with `base` and `limit`. Nothing was changed.",
                    ));
                }
                self.settings(fields)
            }
            (EDIT_SETTINGS, _) => self.limit(),
            (SAMPLE, "clear") => {
                let n = self.books("sample.count", &json!({}))?;
                if n["documents"] == 0 && n["moves"] == 0 && db::count(self.a.db, "SELECT count(*) FROM ships WHERE sample = 1", [])? == 0 {
                    return Err(tell("There is no sample to remove."));
                }
                let rows = vec![self.row("documents", n["documents"].to_string()), self.row("moves", n["moves"].to_string())];
                self.card("clear_sample", rows, &n, "sample.clear", json!({}), "The sample is removed.")
            }
            _ => self.quiet("sample.load", json!({}), "The sample is there. Everything in it is made up."),
        }
    }

    fn settings(&self, fields: Map<String, Value>) -> Out<Plan> {
        let env = self.env.clone();
        Ok(Plan::quiet(move |c| {
            done(
                "The settings are saved.",
                said(
                    &env,
                    books::run(&env, c, "prefs.save", &json!({ "fields": fields })),
                )?,
            )
        }))
    }

    fn limit(&self) -> Out<Plan> {
        if !self
            .args
            .as_object()
            .is_some_and(|a| a.contains_key("limit"))
        {
            return Err(tell(
                "`change_limit` needs `limit`: an amount, or null for none. Nothing was changed.",
            ));
        }
        let now = self.books("frame", &json!({ "ship": null }))?["prefs"].clone();
        let shown = |limit: &Value, base: &str| {
            limit.as_str().filter(|l| !l.is_empty()).map_or_else(
                || self.label("no_limit"),
                |l| format!("{} {base}", with_commas(l)),
            )
        };
        let base = self.args["base"]
            .as_str()
            .unwrap_or(word(&now, "base"))
            .to_string();
        let rows = vec![
            self.row("limit_now", shown(&now["limit"], word(&now, "base"))),
            self.row("limit_new", shown(&self.args["limit"], &base)),
        ];
        self.card(
            "change_limit",
            rows,
            &now,
            "prefs.save",
            json!({ "fields": self.given(&["limit", "base"]) }),
            "The limit is changed.",
        )
    }
}
