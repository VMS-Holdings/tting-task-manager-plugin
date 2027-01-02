//! The tools that change something. They call what the screen calls, as `assistant`.
use crate::model;

use crate::reader;
use crate::say::Say;
use crate::tool_reads::{said, supplier};
use crate::tools::{DECIDE, EDIT_COST, EDIT_INVOICE, EDIT_ORDER, EDIT_SUPPLIER, MOST, SAMPLE, SETTINGS, plainly};
use crate::words;
use crate::world;
use crate::{costs, files, invoices, limits, orders, sample, suppliers};
use plugin_kit::db::{count, one};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Asked, Plan, done, tell};

const WHO: &str = "assistant";

type Rows = Vec<(String, String)>;

/// What every action needs: the ids it was given and a way to speak.
struct Job<'a, 'b> {
    a: &'a Asked<'b>,
    say: Say,
}

impl Job<'_, '_> {
    fn id(&self, k: &str) -> Out<i64> {
        self.a.args[k].as_i64().ok_or_else(|| tell(format!("`{k}` must be an id. Nothing was changed.")))
    }

    fn text(&self, k: &str) -> String {
        self.a.args[k].as_str().unwrap_or_default().trim().to_string()
    }

    fn row(&self, key: &str, value: impl Into<String>) -> (String, String) {
        (self.say.t(key, &[]), value.into())
    }

    fn sayer(&self) -> Out<Say> {
        Say::new(self.a.db, &self.a.app.env().texts, self.a.lang)
    }

    /// Errors of the work are told in words too.
    fn work(&self, work: impl FnOnce(&Connection) -> Rpc + 'static) -> impl FnOnce(&Connection) -> Rpc + 'static {
        let (texts, lang) = (self.a.app.env().texts, self.a.lang.to_string());
        move |c| work(c).map_err(|e| plainly(&texts, &lang, e))
    }

    fn quiet(&self, work: impl FnOnce(&Connection) -> Rpc + 'static) -> Out<Plan> {
        Ok(Plan::quiet(self.work(work)))
    }

    /// The card is what the person approves, so whatever stands on it is watched. `more`: what else would make it another action.
    fn card(&self, title: &str, rows: Rows, more: Vec<i64>, work: impl FnOnce(&Connection) -> Rpc + 'static) -> Out<Plan> {
        let rows: Rows = rows.into_iter().filter(|(_, v)| !v.is_empty()).collect();
        let watched = (rows.clone(), more);
        Ok(Plan::card(self.a.t(title, &[]), rows, &watched, self.work(work)))
    }
}

pub fn plan(a: &Asked) -> Out<Plan> {
    let job = Job { a, say: Say::new(a.db, &a.app.env().texts, a.lang)? };
    match a.tool {
        EDIT_INVOICE => edit_invoice(&job),
        DECIDE => decide(&job),
        EDIT_ORDER => edit_order(&job),
        EDIT_COST => edit_cost(&job),
        EDIT_SUPPLIER => edit_supplier(&job),
        SETTINGS => {
            let set = a.args["set"].clone();
            job.quiet(move |c| {
                limits::save(c, &set)?;
                done("Saved.", limits::get(c)?)
            })
        }
        SAMPLE => edit_sample(&job),
        _ => Err(tell(format!("unknown tool: {}", a.tool))),
    }
}

// ---------- invoices ----------

/// What a save answered besides the thing itself.
fn refused(r: &Value) -> Out<()> {
    if r["gone"] == true {
        return Err(user("error.not_there"));
    }
    if r["locked"].is_string() {
        return Err(user("error.locked"));
    }
    if let Some(id) = r["exists"]["id"].as_i64() {
        return Err(tell(format!("There is one like this already: id {id}. Change that one. Nothing was saved.")));
    }
    Ok(())
}

fn told_invoice(c: &Connection, say: &Say, id: i64) -> Rpc {
    let v = model::get(c, id)?;
    done(said(c, say, id)?, json!({ "id": id, "number": v.number, "state": v.state, "result": v.result, "order_id": v.order_id, "due": v.due, "reading": v.reading }))
}

/// Lines as they are with the changes of the assistant put over them. `now`: the lines there are, as the screen would send them.
fn merged(now: Vec<Value>, changes: &[Value]) -> Out<Vec<Value>> {
    let mut lines = now;
    for ch in changes {
        let set: Map<String, Value> = ch.as_object().into_iter().flatten().filter(|(k, _)| *k != "remove").map(|(k, v)| (k.clone(), v.clone())).collect();
        let at = match ch["id"].as_i64() {
            Some(id) => Some(lines.iter().position(|l| l["id"].as_i64() == Some(id)).ok_or_else(|| tell(format!("There is no line {id} here. Nothing was changed.")))?),
            None => None,
        };
        if ch["remove"] == true {
            lines.remove(at.ok_or_else(|| tell("`remove` needs the `id` of the line. Nothing was changed."))?);
            continue;
        }
        let paired = set.contains_key("order_line");
        // The amount follows a new price or quantity, unless it was given.
        let reckoned = at.is_some() && !set.contains_key("amount") && ["qty", "price", "discount"].iter().any(|k| set.contains_key(*k));
        let line = match at {
            Some(i) => &mut lines[i],
            None => {
                lines.push(json!({}));
                let last = lines.len() - 1;
                &mut lines[last]
            }
        };
        if let Some(l) = line.as_object_mut() {
            l.extend(set);
            if paired {
                l.insert("hand".into(), json!(true));
            }
            if reckoned {
                l.insert("amount".into(), Value::Null);
            }
        }
    }
    Ok(lines)
}

fn lines_of(args: &Value) -> Vec<Value> {
    args["lines"].as_array().cloned().unwrap_or_default()
}

fn save_invoice(job: &Job, id: Option<i64>, lines: Option<Vec<Value>>) -> Out<Plan> {
    let mut set = job.a.args["set"].as_object().cloned().unwrap_or_default();
    let mut send = json!({});
    if let Some(order) = set.remove("order") {
        send["order_id"] = order;
    }
    send["set"] = Value::Object(set);
    if let Some(id) = id {
        send["id"] = json!(id);
    }
    if let Some(lines) = lines {
        send["lines"] = json!(lines);
    }
    let say = job.sayer()?;
    job.quiet(move |c| {
        let r = invoices::save(c, &send, WHO)?;
        refused(&r)?;
        told_invoice(c, &say, r["invoice"]["id"].as_i64().unwrap_or_default())
    })
}

/// Reads it in the background, or at once by rules when there is no background.
fn begun(c: &Connection, id: i64, rooms: bool, data: &std::path::Path) -> Rpc {
    if !rooms {
        reader::now(c, id, data)?;
    }
    let v = model::get(c, id)?;
    done(if v.is_reading() { "It is being read. Look with invoice_matching_invoices in a little while." } else { "It was read with simple rules. Check the values." }, json!({ "id": id, "reading": v.reading }))
}

fn edit_invoice(job: &Job) -> Out<Plan> {
    let (a, data) = (job.a, job.a.app.env().data);
    let rooms = reader::has_rooms(a.app);
    match a.action {
        "add" => {
            let mut lines = merged(vec![], &lines_of(a.args))?;
            lines.iter_mut().for_each(|l| l["id"] = Value::Null);
            save_invoice(job, None, Some(lines))
        }
        "change" => save_invoice(job, Some(job.id("id")?), None),
        "lines" => {
            let v = model::get(a.db, job.id("id")?)?;
            let now = v.lines.iter().map(|l| invoices::line_json(l, &v.currency)).collect();
            save_invoice(job, Some(v.id), Some(merged(now, &lines_of(a.args))?))
        }
        "add_text" => {
            let text = job.text("text");
            job.quiet(move |c| {
                let id = files::paste(c, &text, world::limits(c)?.ai == Some(true), false, WHO)?;
                begun(c, id, rooms, &data)
            })
        }
        "read_again" => {
            let (id, how) = (job.id("id")?, if a.args["replace_lines"] == true { "replace" } else { "keep" });
            job.quiet(move |c| {
                reader::again(c, id, how)?;
                begun(c, id, rooms, &data)
            })
        }
        "stop" => {
            let (id, say) = (job.id("id")?, job.sayer()?);
            job.quiet(move |c| {
                reader::stop(c, id)?;
                told_invoice(c, &say, id)
            })
        }
        "suggestion" => {
            let (id, x, say) = (job.id("id")?, &a.args["suggestion"], job.sayer()?);
            let send = json!({ "id": id, "line": x["line"], "what": if x["what"] == "kind" { "kind" } else { "pair" }, "yes": x["take"] != false });
            job.quiet(move |c| {
                invoices::maybe(c, &send, WHO)?;
                told_invoice(c, &say, id)
            })
        }
        "delete_file" => {
            let f = files::deletable(a.db, job.id("file")?)?;
            let of = f.invoice.map(|v| model::get(a.db, v)).transpose()?;
            let rows = vec![job.row("card.file", f.name), job.row("field.number", of.map(|v| v.number).unwrap_or_default())];
            let id = f.id;
            job.card("card.delete_file", rows, vec![id], move |c| {
                files::delete(c, id, &data, WHO)?;
                done("The file is gone.", json!({ "file": id }))
            })
        }
        _ => delete_invoices(job),
    }
}

fn delete_invoices(job: &Job) -> Out<Plan> {
    let mut ids: Vec<i64> = job.a.args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() || ids.len() > MOST {
        return Err(tell(format!("`ids` must hold 1 to {MOST} ids of invoices. Nothing was removed.")));
    }
    let found = ids.iter().map(|id| invoices::deletable(job.a.db, *id)).collect::<Out<Vec<_>>>()?;
    let line = |v: &model::Invoice| [v.number.clone(), v.supplier.clone(), job.say.money(v.total, &v.currency)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
    let rows = vec![job.row("field.number", found.iter().map(line).collect::<Vec<_>>().join("\n"))];
    let watched = found.iter().flat_map(|v| [v.id, v.rev]).collect();
    let data = job.a.app.env().data;
    job.card("card.delete_invoice", rows, watched, move |c| {
        for id in &ids {
            invoices::delete(c, *id, &data)?;
        }
        done(format!("{} invoices removed.", ids.len()), json!({ "removed": ids }))
    })
}

fn decide(job: &Job) -> Out<Plan> {
    let (a, id, say) = (job.a, job.id("id")?, job.sayer()?);
    let v = model::get(a.db, id)?;
    let head = |job: &Job| vec![job.row("field.supplier", v.supplier.clone()), job.row("field.number", v.number.clone()), job.row("field.total", job.say.money(v.total, &v.currency))];
    let state = match a.action {
        "reopen" => {
            return job.quiet(move |c| {
                invoices::reopen(c, id, WHO)?;
                told_invoice(c, &say, id)
            });
        }
        "account" => {
            let how = job.text("how");
            if v.decided() {
                return Err(user("error.locked"));
            }
            if how.is_empty() {
                return Err(user("error.how"));
            }
            if v.account.is_empty() {
                return Err(user("error.not_there"));
            }
            let mut rows = head(job);
            rows.extend([job.row("field.account", job.say.t("card.account_ends", &[("tail", words::tail(&v.account))])), job.row("card.how", how.clone())]);
            return job.card("card.account", rows, vec![id, v.rev], move |c| {
                invoices::account(c, id, &how, WHO)?;
                told_invoice(c, &say, id)
            });
        }
        "approve" => "approved",
        "reject" => "rejected",
        _ => "hold",
    };
    if v.decided() {
        return Err(user("error.locked"));
    }
    let opinion = job.text("opinion");
    let (_, f) = invoices::found(a.db, &v)?;
    if let Some(why) = invoices::why_not(&v, &f, state, &opinion) {
        return Err(user(why));
    }
    let send = json!({ "id": id, "state": state, "opinion": opinion });
    let work = move |c: &Connection| {
        invoices::decide(c, &send, WHO)?;
        told_invoice(c, &say, id)
    };
    if state != "approved" {
        return job.quiet(work);
    }
    let why: Vec<String> = f.reasons.iter().map(|r| job.say.reason(r)).collect();
    let mut rows = head(job);
    rows.extend([job.row("card.result", job.say.word("result", f.result)), job.row("card.why", why.join("\n")), job.row("field.opinion", job.text("opinion"))]);
    job.card("card.approve", rows, vec![id, v.rev], work)
}

// ---------- orders ----------

fn edit_order(job: &Job) -> Out<Plan> {
    let a = job.a;
    let save = |send: Value| {
        job.quiet(move |c| {
            let r = orders::save(c, &send)?;
            refused(&r)?;
            let o = &r["order"];
            done(format!("Order {} saved. {} invoices were attached to it.", o["number"].as_str().unwrap_or_default(), r["linked"]), json!({ "id": o["id"], "linked": r["linked"], "invoices": o["invoices"] }))
        })
    };
    match a.action {
        "add" => save(json!({ "set": a.args["set"], "lines": merged(vec![], &lines_of(a.args))? })),
        "change" => save(json!({ "id": job.id("id")?, "set": a.args["set"] })),
        "lines" => {
            let o = orders::get(a.db, job.id("id")?)?;
            let now = o.lines.iter().map(|l| invoices::order_line_json(l, &o.currency)).collect();
            save(json!({ "id": o.id, "lines": merged(now, &lines_of(a.args))? }))
        }
        "received" => {
            let (id, rows) = (job.id("id")?, a.args["rows"].as_array().cloned().unwrap_or_default());
            job.quiet(move |c| {
                let r = orders::received(c, id, &rows)?;
                done(format!("{} lines written down.", rows.len()), json!({ "id": id, "lines": r["order"]["lines"] }))
            })
        }
        _ => {
            let o = orders::deletable(a.db, job.id("id")?)?;
            let on = plugin_kit::db::all(a.db, "SELECT number FROM invoices WHERE order_id = ?1 ORDER BY id", [o.id], |r| r.get::<_, String>(0))?;
            let attached = if on.is_empty() { job.say.t("card.none", &[]) } else { on.join(", ") };
            let rows = vec![job.row("field.order_no", o.number.clone()), job.row("field.supplier", o.supplier.clone()), job.row("card.attached", attached)];
            let (id, data) = (o.id, a.app.env().data);
            job.card("card.delete_order", rows, vec![id, o.rev], move |c| {
                orders::delete(c, id, &data)?;
                done("The copy of the order is gone.", json!({ "id": id }))
            })
        }
    }
}

// ---------- costs ----------

fn edit_cost(job: &Job) -> Out<Plan> {
    let a = job.a;
    match a.action {
        "add" => {
            let rows = a.args["rows"].as_array().cloned().unwrap_or_default();
            job.quiet(move |c| {
                let n = costs::add_many(c, &rows)?["n"].as_u64().unwrap_or(0);
                done(format!("{n} added, {} were there already.", rows.len() as u64 - n), json!({ "n": n }))
            })
        }
        "change" => {
            let send = json!({ "id": job.id("id")?, "set": a.args["set"] });
            job.quiet(move |c| {
                let r = costs::save(c, &send)?;
                refused(&r)?;
                done("Saved.", r)
            })
        }
        "add_kind" => {
            let name = job.text("name");
            job.quiet(move |c| done("Use the key as `kind`.", costs::add_kind(c, &name)?))
        }
        _ => {
            let x = costs::deletable(a.db, job.id("id")?)?;
            let base = world::limits(a.db)?.base;
            let rows = vec![job.row("field.ship", x.ship.clone()), job.row("field.voyage", x.voyage.clone()), job.row("field.kind", job.say.kind(&x.kind)), job.row("field.amount", job.say.money(Some(x.now()), &base))];
            let id = x.id;
            job.card("card.delete_cost", rows, vec![id, x.rev], move |c| {
                costs::delete(c, id)?;
                done("The expected cost is gone.", json!({ "id": id }))
            })
        }
    }
}

// ---------- suppliers ----------

fn edit_supplier(job: &Job) -> Out<Plan> {
    let a = job.a;
    match a.action {
        "change" => {
            let send = json!({ "id": job.id("id")?, "set": a.args["set"] });
            job.quiet(move |c| {
                let r = suppliers::save(c, &send)?;
                refused(&r)?;
                done("Saved.", supplier(c, send["id"].as_i64().unwrap_or_default())?)
            })
        }
        "forget" => {
            let id = job.id("memory")?;
            job.quiet(move |c| {
                suppliers::forget(c, id)?;
                done("Forgotten.", json!({ "memory": id }))
            })
        }
        "merge" => {
            let (from, into) = (suppliers::get(a.db, job.id("from")?)?, suppliers::get(a.db, job.id("into")?)?);
            if from.id == into.id || from.sample != into.sample {
                return Err(user("error.same"));
            }
            let n = |sql: &str| count(a.db, sql, [from.id]);
            let (v, o) = (n("SELECT count(*) FROM invoices WHERE supplier_id = ?1")?, n("SELECT count(*) FROM orders WHERE supplier_id = ?1")?);
            let moves = job.say.t("card.both_n", &[("invoices", v.to_string()), ("orders", o.to_string())]);
            let rows = vec![job.row("field.supplier", from.name.clone()), job.row("card.into", into.name.clone()), job.row("card.moves", moves)];
            job.card("card.merge", rows, vec![from.id, into.id], move |c| {
                suppliers::merge(c, from.id, into.id, WHO)?;
                done(format!("{} is part of {} now.", from.name, into.name), json!({ "id": into.id }))
            })
        }
        "drop_account" => {
            let id = job.id("account")?;
            let sql = "SELECT a.account, s.name, a.how FROM accounts a JOIN suppliers s ON s.id = a.supplier_id WHERE a.id = ?1";
            let (account, name, how) = one(a.db, sql, [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?.ok_or_else(|| user("error.not_there"))?;
            let rows = vec![job.row("field.supplier", name), job.row("field.account", job.say.t("card.account_ends", &[("tail", words::tail(&account))])), job.row("card.how", how)];
            job.card("card.drop_account", rows, vec![id], move |c| {
                suppliers::drop_account(c, id)?;
                done("The account does not count as checked any more.", json!({ "account": id }))
            })
        }
        _ => {
            let x = suppliers::deletable(a.db, job.id("id")?)?;
            job.card("card.delete_supplier", vec![job.row("field.supplier", x.name.clone())], vec![x.id, x.rev], move |c| {
                suppliers::delete(c, x.id)?;
                done("The supplier is gone.", json!({ "id": x.id }))
            })
        }
    }
}

fn edit_sample(job: &Job) -> Out<Plan> {
    let env = job.a.app.env();
    let rooms = reader::has_rooms(job.a.app);
    match job.a.action {
        "load" => job.quiet(move |c| {
            let r = sample::load(c, &env)?;
            done(if r["added"] == 0 { "The sample is there already." } else { "Sample added. It is made up." }, r)
        }),
        "read" => job.quiet(move |c| {
            let id = files::paste(c, &sample::text(), world::limits(c)?.ai == Some(true), true, WHO)?;
            begun(c, id, rooms, &env.data)
        }),
        _ => job.quiet(move |c| {
            sample::clear(c, &env.data)?;
            done("Everything made-up is gone.", json!({}))
        }),
    }
}
