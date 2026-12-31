//! The tools that change things, and the cards for what cannot be taken back or leaves the computer.
use super::DOCS;
use super::reads::owner;
use super::shape::{Shape, part};
use super::words::{Kind, explain, find, find_all, find_or_none, refused};
use crate::store::typed;
use crate::{dates, docs, files, mail, money, pays, people, recurring, sample, store};
use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use plugin_kit::rpc::{Out, Rpc, not_found, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Asked, Plan, done, tell};
use plugin_kit::{Env, db};

type Rows = Vec<(String, String)>;

fn quiet(asked: &Asked, work: impl FnOnce(&Connection, &Env, &Value) -> Rpc + 'static) -> Out<Plan> {
    let (env, args) = (asked.app.env(), asked.args.clone());
    Ok(Plan::quiet(move |c| work(c, &env, &args).map_err(|e| explain(&env, e))))
}

/// A card. When a row, or the count of changes of what it names, is no longer the same, the work does not run.
fn card(asked: &Asked, title: &str, rows: Rows, revs: Vec<i64>, work: impl FnOnce(&Connection, &Env) -> Rpc + 'static) -> Out<Plan> {
    let env = asked.app.env();
    let touches = (rows.clone(), revs);
    Ok(Plan::card(asked.t(title, &[]), rows, &touches, move |c| work(c, &env).map_err(|e| explain(&env, e))))
}

pub fn clock(at: i64) -> String {
    DateTime::from_timestamp_millis(at).map(|t| t.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
}

/// What a tool answers after a save: enough to tell the user, and to go on with.
fn saved_doc(c: &Connection, env: &Env, answer: &Value, did: &str) -> Rpc {
    if answer["ok"] != true {
        return Err(refused(env, answer, "document."));
    }
    let doc = docs::get_in(c, env, &json!({ "id": answer["id"] }))?;
    let (code, digits) = store::currency(c)?;
    let total = money::text(doc["totals"]["total"].as_i64().unwrap_or(0), digits);
    let mut out = json!({ "id": answer["id"], "number": answer["number"], "customer": doc["customer_name"], "status": doc["status"], "date": doc["date"], "due": doc["due"], "total": total, "currency": code });
    if doc["kind"] == "invoice" {
        out["left"] = json!(money::text(doc["left"].as_i64().unwrap_or(0), digits));
    }
    if answer["renumbered"] == true {
        out["note"] = json!("The number that was asked for was taken, so it got the next one.");
    }
    done(format!("{did} {} for {}: {total} {code}.", s(answer, "number"), s(&doc, "customer_name")), out)
}

fn changed(answer: &Value, did: &str) -> Rpc {
    let (n, skipped) = (answer["changed"].as_i64().unwrap_or(0), answer["skipped"].as_i64().unwrap_or(0));
    if n == 0 {
        return Err(tell("Nothing was changed: none of them can go to that state from the one it is in now. Read them to see their `status`"));
    }
    done(if skipped > 0 { format!("{did} {n}. {skipped} stayed as they were, since their state does not allow it.") } else { format!("{did} {n}.") }, json!({ "changed": n, "skipped": skipped }))
}

struct Card<'a> {
    asked: &'a Asked<'a>,
    code: String,
}

impl<'a> Card<'a> {
    fn new(asked: &'a Asked<'a>) -> Out<Self> {
        Ok(Card { asked, code: store::currency(asked.db)?.0 })
    }

    fn t(&self, key: &str) -> String {
        self.asked.t(key, &[])
    }

    fn money(&self, n: i64) -> String {
        money::money(n, &self.code, self.asked.lang)
    }

    /// `INV-0008` · customer, amount, state.
    fn doc(&self, id: i64) -> Out<((String, String), i64)> {
        let doc = docs::get_in(self.asked.db, &self.asked.app.env(), &json!({ "id": id }))?;
        let amount = self.money(doc["totals"]["total"].as_i64().unwrap_or(0));
        let state = self.t(&format!("st.{}", s(&doc, "status")));
        Ok(((format!("{} {}", self.t(&format!("kind.{}", s(&doc, "kind"))), s(&doc, "number")), format!("{} · {amount} · {state}", s(&doc, "customer_name"))), doc["rev"].as_i64().unwrap_or(0)))
    }

    fn payment(&self, id: i64) -> Out<((String, String), i64)> {
        let p = pays::get_in(self.asked.db, &self.asked.app.env(), &json!({ "id": id }))?;
        let amount = money::parse(&s(&p, "amount"), money::digits(&self.code))?;
        Ok(((format!("{} {}", self.t("kind.payment"), s(&p, "number")), format!("{} · {} · {}", s(&p, "customer_name"), self.money(amount), s(&p, "date"))), p["rev"].as_i64().unwrap_or(0)))
    }

    fn counted(&self, key: &str, n: usize) -> String {
        self.asked.t(key, &[("n", n.to_string())])
    }
}

pub fn plan(asked: &Asked) -> Out<Plan> {
    if let Some((kind, ..)) = DOCS.iter().find(|(.., edits)| *edits == asked.tool) {
        return doc(asked, kind);
    }
    match asked.tool.strip_prefix("quote_management_").unwrap_or_default() {
        "edit_recurring" => repeated(asked),
        "edit_payment" => payment(asked),
        "edit_customer" => customer(asked),
        "edit_item" => item(asked),
        "edit_price_list" => price_list(asked),
        "edit_comment" => comment(asked),
        "edit_view" => view(asked),
        "edit_settings" => settings(asked),
        "send" => send(asked),
        "sample" => made_up(asked),
        _ => Err(not_found(asked.tool)),
    }
}

/// One attached file and what it hangs on.
fn remove_file(asked: &Asked, owner: &str, row: (String, String), rev: i64, id: i64) -> Out<Plan> {
    let file = asked.args["file"].as_i64().ok_or_else(|| tell("`file` is needed: the id of the file, from `files`"))?;
    let name = db::one(asked.db, "SELECT name FROM files WHERE id = ?1 AND owner = ?2 AND owner_id = ?3", (file, owner, id), |r| r.get::<_, String>(0))?.ok_or_else(|| tell("`file`: it has no file with this id. Read `files` again"))?;
    let rows = vec![(asked.t("card.file", &[]), name.clone()), row];
    card(asked, "card.remove_file", rows, vec![rev, file], move |c, env| {
        files::remove_in(c, env, &json!({ "id": file }))?;
        done(format!("Removed {name}."), json!({ "id": id }))
    })
}

// ---------- documents ----------

fn doc(asked: &Asked, kind: &'static str) -> Out<Plan> {
    let (c, a) = (asked.db, asked.args);
    let which = Kind::doc(kind);
    match asked.action {
        "add" => quiet(asked, move |c, env, a| {
            part(a, "document", &super::shape::doc_keys(kind))?;
            let to = Shape { c, env };
            let blank = to.blank(kind, &a["document"])?;
            let doc = to.doc(kind, blank, a, "document")?;
            saved_doc(c, env, &docs::save_in(c, env, &json!({ "doc": doc, "rev": 0 }))?, "Saved as a draft:")
        }),
        "change" => quiet(asked, move |c, env, a| {
            let id = find(c, which, &a["id"], "id")?;
            if !a["document"]["from"].is_null() {
                return Err(tell("`from` only works with `add`"));
            }
            let now = docs::get_in(c, env, &json!({ "id": id }))?;
            let rev = now["rev"].clone();
            let doc = Shape { c, env }.doc(kind, now, a, "document")?;
            saved_doc(c, env, &docs::save_in(c, env, &json!({ "doc": doc, "rev": rev }))?, "Changed")
        }),
        "copy" => quiet(asked, move |c, env, a| {
            let id = find(c, which, &a["id"], "id")?;
            let mut doc = docs::blank_in(c, env, &json!({ "kind": kind, "copy": id }))?;
            if a["document"].is_object() {
                doc = Shape { c, env }.doc(kind, doc, a, "document")?;
            }
            saved_doc(c, env, &docs::save_in(c, env, &json!({ "doc": doc, "rev": 0 }))?, "Copied as a draft:")
        }),
        "mark" => quiet(asked, move |c, env, a| {
            let known: &[&str] = match kind {
                "quote" => &["sent", "accepted", "declined", "draft"],
                "delivery" => &["issued", "draft"],
                _ => &["sent", "draft"],
            };
            let to = s(a, "status");
            if !known.contains(&to.as_str()) {
                return Err(tell(format!("`status` is one of: {}", known.join(", "))));
            }
            changed(&docs::status_in(c, env, &json!({ "ids": find_all(c, which, &a["ids"])?, "to": to }))?, &format!("Marked as {to}:"))
        }),
        "void" => quiet(asked, move |c, env, a| changed(&docs::status_in(c, env, &json!({ "ids": find_all(c, which, &a["ids"])?, "to": "void", "reason": s(a, "reason") }))?, "Made void:")),
        "set_field" => quiet(asked, move |c, env, a| {
            let field = s(a, "field");
            let value = if field == "staff" { json!(find_or_none(c, Kind::Staff, &a["value"], "value")?) } else { json!(typed(&a["value"])) };
            if field == "order_no" && kind != "invoice" {
                return Err(tell("Only invoices have `order_no`"));
            }
            changed(&docs::bulk_in(c, env, &json!({ "ids": find_all(c, which, &a["ids"])?, "field": field, "value": value }))?, "Changed")
        }),
        "expect" => quiet(asked, move |c, env, a| {
            let (id, date) = (find(c, which, &a["id"], "id")?, typed(&a["date"]));
            docs::promise_in(c, env, &json!({ "id": id, "date": date, "note": s(a, "note") }))?;
            done(if date.is_empty() { "Removed the promised day.".to_string() } else { format!("Kept {date} as the promised day.") }, json!({ "id": id, "date": date }))
        }),
        "write_off" => quiet(asked, move |c, env, a| {
            let id = find(c, which, &a["id"], "id")?;
            docs::lose_in(c, env, &json!({ "id": id, "date": typed(&a["date"]), "reason": s(a, "reason") }))?;
            done("Written off. `undo_write_off` takes it back.", json!({ "id": id, "status": "written_off" }))
        }),
        "undo_write_off" => quiet(asked, move |c, env, a| {
            let id = find(c, which, &a["id"], "id")?;
            docs::unlose_in(c, env, &json!({ "id": id })).map_err(|_| tell("That invoice is not written off"))?;
            done("It counts as money to come again.", json!({ "id": id }))
        }),
        "remove_file" => {
            let id = find(c, which, &a["id"], "id")?;
            let (row, rev) = Card::new(asked)?.doc(id)?;
            remove_file(asked, "doc", row, rev, id)
        }
        _ => {
            let ids = find_all(c, which, &a["ids"])?;
            let show = Card::new(asked)?;
            let (mut rows, mut revs) = (vec![], vec![]);
            for id in &ids {
                let paid = db::all(c, "SELECT DISTINCT p.number FROM allocations x JOIN payments p ON p.id = x.payment_id WHERE x.invoice_id = ?1 ORDER BY p.number", [id], |r| r.get::<_, String>(0))?;
                let (row, rev) = show.doc(*id)?;
                if !paid.is_empty() {
                    return Err(tell(format!("{} has payments on it ({}). Delete or change them first with quote_management_edit_payment, or leave it out", row.0, paid.join(", "))));
                }
                rows.push(row);
                revs.push(rev);
            }
            card(asked, &format!("card.delete_{kind}"), rows, revs, move |c, env| {
                let out = docs::delete_in(c, env, &json!({ "ids": ids }))?;
                done(format!("Deleted {}.", out["deleted"]), json!({ "deleted": out["deleted"] }))
            })
        }
    }
}

// ---------- recurring invoices ----------

fn repeated(asked: &Asked) -> Out<Plan> {
    let one = |c: &Connection, a: &Value| -> Out<i64> {
        let id = store::id_of(&a["id"]).ok_or_else(|| tell("`id` is needed, from quote_management_recurring"))?;
        if db::count(c, "SELECT count(*) FROM recurring WHERE id = ?1", [id])? == 0 { Err(tell("There is no recurring invoice with this id. quote_management_recurring lists them")) } else { Ok(id) }
    };
    match asked.action {
        "add" | "change" => {
            let add = asked.action == "add";
            quiet(asked, move |c, env, a| {
                let id = if add { None } else { Some(one(c, a)?) };
                let (mut form, past) = Shape { c, env }.recurring(id, a)?;
                let mailed = form["then_do"] == "mail";
                if mailed {
                    form["then_do"] = json!("draft");
                }
                let out = recurring::save_in(c, env, &json!({ "recurring": form, "rev": form["rev"], "past": past }))?;
                if out["ok"] != true {
                    return Err(refused(env, &out, "recurring."));
                }
                let now = recurring::get_in(c, env, &json!({ "id": out["id"] }))?;
                let next = s(&now, "next");
                let said = format!("Saved {}. The next invoice is made on {next}.{}", s(&now, "name"), if mailed { " It no longer mails them; `mail_each` turns that on again." } else { "" });
                done(said, json!({ "id": out["id"], "next": next, "status": now["status"], "then": now["then_do"] }))
            })
        }
        "pause" | "resume" => {
            let to = if asked.action == "pause" { "paused" } else { "active" };
            quiet(asked, move |c, env, a| {
                let id = one(c, a)?;
                recurring::status_in(c, env, &json!({ "id": id, "to": to }))?;
                done(if to == "paused" { "Paused." } else { "Started again." }, json!({ "id": id, "status": to }))
            })
        }
        "make_now" => quiet(asked, move |c, env, a| {
            let id = one(c, a)?;
            if db::one(c, "SELECT then_do FROM recurring WHERE id = ?1", [id], |r| r.get::<_, String>(0))?.as_deref() == Some("mail") {
                return Err(tell("This one mails what it makes. Write the invoice with quote_management_edit_invoice instead, and mail it with quote_management_send"));
            }
            let out = recurring::run_in(c, env, &json!({ "id": id }))?;
            saved_doc(c, env, &json!({ "ok": true, "id": out["id"], "number": out["number"] }), "Made")
        }),
        "mail_each" => {
            let id = one(asked.db, asked.args)?;
            let now = recurring::get_in(asked.db, &asked.app.env(), &json!({ "id": id }))?;
            if now["then_do"] == "mail" {
                return Err(tell("It already mails each invoice"));
            }
            if store::settings(asked.db)?["mail"]["connected"] != true {
                return Err(tell("No mail account is connected. The user connects one in the plugin's settings first"));
            }
            let show = Card::new(asked)?;
            let to = db::one(asked.db, "SELECT email FROM customers WHERE id = ?1", [now["customer"].as_i64()], |r| r.get::<_, String>(0))?.unwrap_or_default();
            let rows = vec![
                (show.t("card.recurring"), s(&now, "name")),
                (show.t("card.customer"), format!("{} {to}", s(&now, "customer_name")).trim().to_string()),
                (show.t("card.amount"), show.money(now["doc"]["totals"]["total"].as_i64().unwrap_or(0))),
                (show.t("card.next"), s(&now, "next")),
                (show.t("card.each"), show.t("card.each_mailed")),
            ];
            card(asked, "card.mail_each", rows, vec![now["rev"].as_i64().unwrap_or(0)], move |c, env| {
                let mut form = recurring::get_in(c, env, &json!({ "id": id }))?;
                form["then_do"] = json!("mail");
                let out = recurring::save_in(c, env, &json!({ "recurring": form, "rev": form["rev"], "past": false }))?;
                if out["ok"] == true { done("Each new invoice is mailed from now on.", json!({ "id": id })) } else { Err(refused(env, &out, "recurring.")) }
            })
        }
        _ => {
            let ids = store::ids_of(&asked.args["ids"]);
            if ids.is_empty() {
                return Err(tell("`ids` is needed, from quote_management_recurring"));
            }
            let show = Card::new(asked)?;
            let (mut rows, mut revs) = (vec![], vec![]);
            for id in &ids {
                let now = recurring::get_in(asked.db, &asked.app.env(), &json!({ "id": id }))?;
                rows.push((s(&now, "name"), format!("{} · {} · {}", s(&now, "customer_name"), show.money(now["doc"]["totals"]["total"].as_i64().unwrap_or(0)), show.t(&format!("st.{}", s(&now, "status"))))));
                revs.push(now["rev"].as_i64().unwrap_or(0));
            }
            rows.push((show.t("card.stays"), show.t("card.made_stay")));
            card(asked, "card.delete_recurring", rows, revs, move |c, env| {
                let out = recurring::delete_in(c, env, &json!({ "ids": ids }))?;
                done(format!("Deleted {}.", out["deleted"]), json!({ "deleted": out["deleted"] }))
            })
        }
    }
}

// ---------- payments ----------

fn payment(asked: &Asked) -> Out<Plan> {
    let (c, a) = (asked.db, asked.args);
    let told = |c: &Connection, env: &Env, id: &Value| -> Rpc {
        let mut p = pays::get_in(c, env, &json!({ "id": id }))?;
        let (code, digits) = store::currency(c)?;
        for x in p["allocs"].as_array_mut().into_iter().flatten() {
            let row = docs::get_in(c, env, &json!({ "id": x["invoice"] }))?;
            x["status"] = row["status"].clone();
            x["left"] = row["left"].clone();
        }
        super::words::usual(&mut p, digits);
        let invoices: Vec<Value> = p["allocs"].as_array().into_iter().flatten().map(|x| json!({ "number": x["number"], "amount": x["amount"], "status": x["status"], "left": x["left"] })).collect();
        Ok(json!({ "id": id, "number": p["number"], "customer": p["customer_name"], "amount": p["amount"], "date": p["date"], "invoices": invoices, "credit": p["left"], "currency": code }))
    };
    match asked.action {
        "record" => quiet(asked, move |c, env, a| {
            let all = a["payments"].as_array().filter(|p| !p.is_empty() && p.len() <= 100).ok_or_else(|| tell("`payments` needs 1 to 100 entries, each with `invoice`, or `customer` and `amount`"))?;
            let mut out = vec![];
            for (n, one) in all.iter().enumerate() {
                let at = format!("payments[{n}]");
                let (form, draft) = Shape { c, env }.payment(None, one, &at)?;
                let answer = pays::save_in(c, env, &json!({ "payment": form, "send_draft": draft }))?;
                if answer["ok"] != true {
                    return Err(refused(env, &answer, &format!("{at}.")));
                }
                out.push(told(c, env, &answer["id"])?);
            }
            done(format!("Recorded {}.", out.len()), json!({ "payments": out }))
        }),
        "change" => quiet(asked, move |c, env, a| {
            let id = find(c, Kind::Payment, &a["id"], "id")?;
            let (form, draft) = Shape { c, env }.payment(Some(id), &a["payment"], "payment")?;
            let answer = pays::save_in(c, env, &json!({ "payment": form, "rev": form["rev"], "send_draft": draft }))?;
            if answer["ok"] != true {
                return Err(refused(env, &answer, "payment."));
            }
            done("Changed the payment.", told(c, env, &json!(id))?)
        }),
        "use_credit" => quiet(asked, move |c, env, a| {
            let id = find(c, Kind::Invoice, &a["invoice"], "invoice")?;
            let digits = store::currency(c)?.1;
            let now = docs::get_in(c, env, &json!({ "id": id }))?;
            let (left, credit) = (now["left"].as_i64().unwrap_or(0), now["credit"].as_i64().unwrap_or(0));
            if credit <= 0 {
                return Err(tell("This customer has no credit"));
            }
            let amount = if typed(&a["amount"]).is_empty() { money::text(left.min(credit), digits) } else { typed(&a["amount"]) };
            pays::credit_use_in(c, env, &json!({ "invoice": id, "amount": amount })).map_err(|e| {
                if e.1 == "bad.credit_over" { tell(format!("`amount` is more than fits: the invoice has {} left and the customer {} of credit", money::text(left, digits), money::text(credit, digits))) } else { e }
            })?;
            let now = docs::get_in(c, env, &json!({ "id": id }))?;
            done(format!("Used {amount} of the credit."), json!({ "invoice": now["number"], "status": now["status"], "left": money::text(now["left"].as_i64().unwrap_or(0), digits) }))
        }),
        "take_back_credit" => quiet(asked, move |c, env, a| {
            pays::credit_back_in(c, env, &json!({ "alloc": a["allocation"] })).map_err(|_| tell("`allocation`: there is no use of credit with this id. Read the invoice: in its `payments`, `alloc` of the entry with `credit` true"))?;
            done("It is credit again.", json!({}))
        }),
        "remove_file" => {
            let id = find(c, Kind::Payment, &a["id"], "id")?;
            let (row, rev) = Card::new(asked)?.payment(id)?;
            remove_file(asked, "payment", row, rev, id)
        }
        _ => {
            let ids = find_all(c, Kind::Payment, &a["ids"])?;
            let show = Card::new(asked)?;
            let (mut rows, mut revs) = (vec![], vec![]);
            for id in &ids {
                let (row, rev) = show.payment(*id)?;
                rows.push(row);
                revs.push(rev);
            }
            for x in pays::effect_in(c, &asked.app.env(), &json!({ "ids": ids }))?["rows"].as_array().into_iter().flatten() {
                rows.push((asked.t("card.open_again", &[("number", s(x, "number"))]), show.money(x["amount"].as_i64().unwrap_or(0))));
            }
            card(asked, "card.delete_payment", rows, revs, move |c, env| {
                let out = pays::delete_in(c, env, &json!({ "ids": ids }))?;
                done(format!("Deleted {}.", out["deleted"]), json!({ "deleted": out["deleted"] }))
            })
        }
    }
}

// ---------- customers, items, price lists ----------

fn hidden(a: &Value) -> Out<bool> {
    a["hidden"].as_bool().ok_or_else(|| tell("`hidden` is true to hide them or false to show them again"))
}

fn customer(asked: &Asked) -> Out<Plan> {
    match asked.action {
        "add" | "change" => {
            let add = asked.action == "add";
            quiet(asked, move |c, env, a| {
                let id = if add { None } else { Some(find(c, Kind::Customer, &a["id"], "id")?) };
                let form = Shape { c, env }.customer(id, a)?;
                let out = people::customer_in(c, env, &json!({ "customer": form, "rev": form["rev"] }))?;
                if out["ok"] != true {
                    return Err(refused(env, &out, "customer."));
                }
                let now = people::customer_form(c, out["id"].as_i64().unwrap_or(0))?;
                let twin = if out["twin"] == true { " Another customer has the same name." } else { "" };
                done(format!("Saved {}.{twin}", s(&now, "display")), json!({ "id": out["id"], "display": now["display"] }))
            })
        }
        "hide" => quiet(asked, move |c, env, a| {
            let on = hidden(a)?;
            let out = people::customer_hide_in(c, env, &json!({ "ids": find_all(c, Kind::Customer, &a["ids"])?, "on": on }))?;
            done(format!("{} {}.", if on { "Hid" } else { "Showed" }, out["changed"]), json!({ "changed": out["changed"] }))
        }),
        _ => {
            let c = asked.db;
            let ids = find_all(c, Kind::Customer, &asked.args["ids"])?;
            let show = Card::new(asked)?;
            let (mut rows, mut revs) = (vec![], vec![]);
            for id in &ids {
                let k = people::customer_form(c, *id)?;
                if people::customer_used(c, *id)? {
                    return Err(tell(format!("{} has documents or payments and cannot be deleted. `hide` it instead, or leave it out", s(&k, "display"))));
                }
                let more = [s(&k, "company"), s(&k, "name"), s(&k, "email"), s(&k, "phone")].into_iter().filter(|x| !x.is_empty() && *x != s(&k, "display")).collect::<Vec<_>>();
                rows.push((show.t("card.customer"), std::iter::once(s(&k, "display")).chain(more).collect::<Vec<_>>().join(" · ")));
                revs.push(k["rev"].as_i64().unwrap_or(0));
            }
            card(asked, "card.delete_customer", rows, revs, move |c, env| {
                let out = people::customer_delete_in(c, env, &json!({ "ids": ids }))?;
                done(format!("Deleted {}.", out["deleted"]), json!({ "deleted": out["deleted"] }))
            })
        }
    }
}

fn item(asked: &Asked) -> Out<Plan> {
    match asked.action {
        "add" | "change" => {
            let add = asked.action == "add";
            quiet(asked, move |c, env, a| {
                let id = if add { None } else { Some(find(c, Kind::Item, &a["id"], "id")?) };
                let form = Shape { c, env }.item(id, a)?;
                let out = people::item_in(c, env, &json!({ "item": form, "rev": form["rev"] }))?;
                if out["ok"] != true {
                    return Err(refused(env, &out, "item."));
                }
                let now = people::item_get_in(c, env, &json!({ "id": out["id"] }))?;
                done(format!("Saved {} at {}.", s(&now, "name"), s(&now, "price")), json!({ "id": out["id"], "name": now["name"], "price": now["price"], "unit": now["unit"] }))
            })
        }
        "hide" => quiet(asked, move |c, env, a| {
            let on = hidden(a)?;
            let out = people::item_hide_in(c, env, &json!({ "ids": find_all(c, Kind::Item, &a["ids"])?, "on": on }))?;
            done(format!("{} {}.", if on { "Hid" } else { "Showed" }, out["changed"]), json!({ "changed": out["changed"] }))
        }),
        _ => {
            let (c, env) = (asked.db, asked.app.env());
            let ids = find_all(c, Kind::Item, &asked.args["ids"])?;
            let show = Card::new(asked)?;
            let (mut rows, mut revs) = (vec![], vec![]);
            for id in &ids {
                let i = people::item_get_in(c, &env, &json!({ "id": id }))?;
                if people::item_used(c, *id)? {
                    return Err(tell(format!("{} is in a document and cannot be deleted. `hide` it instead, or leave it out", s(&i, "name"))));
                }
                let price = money::ratio(money::parse(&s(&i, "price"), 4)?.into(), 10i128.pow(4 - money::digits(&show.code).min(4)), money::Rounding::Half);
                rows.push((show.t("card.item"), [s(&i, "name"), s(&i, "sku"), show.money(price)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")));
                revs.push(i["rev"].as_i64().unwrap_or(0));
            }
            card(asked, "card.delete_item", rows, revs, move |c, env| {
                let out = people::item_delete_in(c, env, &json!({ "ids": ids }))?;
                done(format!("Deleted {}.", out["deleted"]), json!({ "deleted": out["deleted"] }))
            })
        }
    }
}

fn price_list(asked: &Asked) -> Out<Plan> {
    if asked.action != "delete" {
        let add = asked.action == "add";
        return quiet(asked, move |c, env, a| {
            let id = if add { None } else { Some(find(c, Kind::PriceList, &a["id"], "id")?) };
            let form = Shape { c, env }.price_list(id, a)?;
            let out = people::price_in(c, env, &json!({ "list": form, "rev": form["rev"] }))?;
            if out["ok"] != true {
                return Err(refused(env, &out, "price_list."));
            }
            done(format!("Saved {}.", s(&form, "name")), json!({ "id": out["id"], "name": form["name"] }))
        });
    }
    let id = find(asked.db, Kind::PriceList, &asked.args["id"], "id")?;
    let list = people::price_get_in(asked.db, &asked.app.env(), &json!({ "id": id }))?;
    let show = Card::new(asked)?;
    let prices = if list["mode"] == "percent" { format!("{}%", s(&list, "percent")) } else { show.counted("card.prices", list["items"].as_array().map_or(0, Vec::len)) };
    let rows = vec![(show.t("card.price_list"), format!("{} · {prices}", s(&list, "name"))), (show.t("card.customers"), show.counted("card.lose_list", list["customers"].as_u64().unwrap_or(0) as usize))];
    card(asked, "card.delete_price_list", rows, vec![list["rev"].as_i64().unwrap_or(0)], move |c, env| {
        people::price_delete_in(c, env, &json!({ "id": id }))?;
        done("Deleted the price list.", json!({ "id": id }))
    })
}

// ---------- comments and views ----------

fn comment(asked: &Asked) -> Out<Plan> {
    if asked.action == "add" {
        return quiet(asked, move |c, env, a| {
            let (owner, id) = owner(c, &a["on"], &a["id"])?;
            if s(a, "text").is_empty() {
                return Err(tell("`text` is needed"));
            }
            let out = store::comment_save_in(c, env, &json!({ "owner": owner, "id": id, "text": s(a, "text") }))?;
            done("Added the comment.", json!({ "comment": out["comment"] }))
        });
    }
    let id = asked.args["comment"].as_i64().unwrap_or(0);
    let found = db::one(asked.db, "SELECT owner, owner_id, text, at FROM comments WHERE id = ?1 AND kind = 'comment'", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?)))?;
    let (owner, of, text, at) = found.ok_or_else(|| tell("`comment`: there is no comment with this id. quote_management_comments lists them; the history cannot be changed"))?;
    if asked.action == "change" {
        return quiet(asked, move |c, env, a| {
            if s(a, "text").is_empty() {
                return Err(tell("`text` is needed"));
            }
            store::comment_save_in(c, env, &json!({ "owner": owner, "id": of, "comment": id, "text": s(a, "text") }))?;
            done("Changed the comment.", json!({ "comment": id }))
        });
    }
    let show = Card::new(asked)?;
    let about = match owner.as_str() {
        "doc" => show.doc(of)?.0.0,
        "payment" => show.payment(of)?.0.0,
        _ => s(&people::customer_form(asked.db, of)?, "display"),
    };
    card(asked, "card.delete_comment", vec![(about, text), (show.t("card.when"), clock(at))], vec![id], move |c, env| {
        store::comment_delete_in(c, env, &json!({ "comment": id }))?;
        done("Deleted the comment.", json!({ "comment": id }))
    })
}

fn view(asked: &Asked) -> Out<Plan> {
    match asked.action {
        "add" | "change" => {
            let add = asked.action == "add";
            quiet(asked, move |c, env, a| {
                let given = part(a, "saved_view", &["kind", "name", "columns", "rules"])?;
                let mut form = json!({ "rules": [], "columns": [] });
                if !add {
                    let id = store::id_of(&a["id"]).ok_or_else(|| tell("`id` is needed, from quote_management_views"))?;
                    let kept = db::one(c, "SELECT kind, name, rules, columns FROM views WHERE id = ?1", [id], |r| Ok([r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?]))?.ok_or_else(|| tell("There is no view with this id. quote_management_views lists them"))?;
                    form = json!({ "id": id, "kind": kept[0], "name": kept[1], "rules": store::json_of(&kept[2]), "columns": store::json_of(&kept[3]) });
                    if given.get("kind").is_some_and(|k| *k != form["kind"]) {
                        return Err(tell("`saved_view.kind` cannot change. Add another view for the other list"));
                    }
                }
                for (key, v) in given {
                    form[key] = v.clone();
                }
                for (n, rule) in form["rules"].as_array_mut().into_iter().flatten().enumerate() {
                    let named = match rule["field"].as_str() {
                        Some("customer") => Some(Kind::Customer),
                        Some("staff") => Some(Kind::Staff),
                        _ => None,
                    };
                    if let Some(kind) = named.filter(|_| matches!(rule["op"].as_str(), Some("is" | "not"))) {
                        rule["value"] = json!(find(c, kind, &rule["value"], &format!("saved_view.rules[{n}].value"))?);
                    }
                }
                let out = store::view_save_in(c, env, &json!({ "view": form }))?;
                if out["ok"] != true {
                    return Err(refused(env, &out, "saved_view."));
                }
                done(format!("Saved the view {}.", s(&form, "name")), json!({ "id": out["id"], "view": format!("v{}", out["id"]) }))
            })
        }
        "star" => quiet(asked, move |c, env, a| {
            let on = a["starred"].as_bool().ok_or_else(|| tell("`starred` is true or false"))?;
            store::view_star_in(c, env, &json!({ "kind": a["kind"], "view": a["view"], "on": on })).map_err(|_| tell("`kind` is quote, delivery or invoice, and `view` is needed, such as `v3` or `overdue`"))?;
            done(if on { "It stands at the top now." } else { "It no longer stands at the top." }, json!({}))
        }),
        _ => quiet(asked, move |c, env, a| {
            store::view_delete_in(c, env, &json!({ "id": a["id"] })).map_err(|_| tell("There is no view with this id. quote_management_views lists them"))?;
            done("Removed the view.", json!({}))
        }),
    }
}

// ---------- settings ----------

const SETTINGS: &[&str] = &["company", "numbers", "currency", "tax", "discount", "round", "columns_delivery", "columns_packing", "fields", "defaults", "mail_texts"];

fn settings(asked: &Asked) -> Out<Plan> {
    let list = |a: &Value| match a["list"].as_str() {
        Some("tax") => Ok(("tax", Kind::Tax)),
        Some("staff") => Ok(("staff", Kind::Staff)),
        Some("method") => Ok(("method", Kind::Method)),
        _ => Err(tell("`list` is tax, staff or method")),
    };
    match asked.action {
        "change" => quiet(asked, move |c, env, a| {
            let patch: Map<String, Value> = part(a, "settings", SETTINGS)?.clone();
            let out = store::settings_in(c, env, &json!({ "patch": patch }))?;
            if out["ok"] != true {
                return Err(refused(env, &out, "settings."));
            }
            let now: Map<String, Value> = patch.keys().map(|k| (k.clone(), out["settings"][k].clone())).collect();
            done("Changed the settings.", Value::Object(now))
        }),
        "remove_from_list" => quiet(asked, move |c, env, a| {
            let (what, kind) = list(a)?;
            let id = find(c, kind, &a["id"], "id")?;
            let out = store::list_delete_in(c, env, &json!({ "what": what, "id": id }))?;
            if out["ok"] == true { done("Removed it.", json!({ "id": id })) } else { Err(tell("It is in use and cannot be removed. Hide it with `change_in_list` and `hidden`: true")) }
        }),
        _ => {
            let add = asked.action == "add_to_list";
            quiet(asked, move |c, env, a| {
                let (what, kind) = list(a)?;
                let mut ask = json!({ "what": what });
                if !add {
                    ask["id"] = json!(find(c, kind, &a["id"], "id")?);
                }
                for key in ["name", "rate", "hidden"] {
                    if !a[key].is_null() && a[key] != "" {
                        ask[key] = a[key].clone();
                    }
                }
                let out = store::list_save_in(c, env, &ask)?;
                if out["ok"] == true { done("Saved it.", json!({ "id": out["id"] })) } else { Err(refused(env, &out, "")) }
            })
        }
    }
}

// ---------- mail ----------

fn moment(text: &str) -> Out<i64> {
    let wrong = || tell("`at` is needed as YYYY-MM-DD HH:MM");
    let at = NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%d %H:%M").map_err(|_| wrong())?;
    Local.from_local_datetime(&at).earliest().map(|t| t.timestamp_millis()).ok_or_else(wrong)
}

fn send(asked: &Asked) -> Out<Plan> {
    let (c, a) = (asked.db, asked.args);
    let show = Card::new(asked)?;
    if matches!(asked.action, "retry" | "cancel") {
        let id = a["mail"].as_i64().unwrap_or(0);
        let found = db::one(c, "SELECT recipients, subject, status, doc_id, at FROM mails WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<i64>>(3)?, r.get::<_, i64>(4)?)))?;
        let (to, subject, status, doc, at) = found.ok_or_else(|| tell("`mail`: there is no mail with this id. quote_management_mails lists them"))?;
        if asked.action == "cancel" {
            if matches!(status.as_str(), "sent" | "sending") {
                return Err(tell("That mail is already on its way, so there is nothing to cancel"));
            }
            return quiet(asked, move |c, env, _| {
                mail::cancel_in(c, env, &json!({ "id": id }))?;
                done("It will not be sent.", json!({ "mail": id }))
            });
        }
        if !["failed", "missed", "unsure"].contains(&status.as_str()) {
            return Err(tell("Only a mail that did not go out can be sent again"));
        }
        let to = store::json_of(&to);
        let mut rows = addresses(&show, &to);
        rows.push((show.t("card.subject"), subject));
        if let Some(doc) = doc {
            rows.push(show.doc(doc)?.0);
        }
        return card(asked, "card.send", rows, vec![id, at], move |c, env| {
            mail::retry_in(c, env, &json!({ "id": id }))?;
            done("It goes out within a minute.", json!({ "mail": id }))
        });
    }
    let statement = match a["what"].as_str() {
        Some("statement") => true,
        Some("document") => false,
        _ => return Err(tell("`what` is document or statement")),
    };
    let id = find(c, if statement { Kind::Customer } else { Kind::AnyDoc }, &a["id"], "id")?;
    let people: Map<String, Value> = ["to", "cc", "bcc"].into_iter().map(|k| (k.to_string(), if a[k].is_string() { json!([a[k]]) } else { json!(a[k].as_array().cloned().unwrap_or_default()) })).collect();
    let (subject, body) = (s(a, "subject"), s(a, "body"));
    if people["to"].as_array().is_none_or(Vec::is_empty) || subject.is_empty() || body.is_empty() {
        return Err(tell("`to`, `subject` and `body` are needed. quote_management_mails with `draft_for` gives the usual ones"));
    }
    let mut ask = json!({ "what": if statement { "statement" } else { "doc" }, "id": id, "to": people["to"], "cc": people["cc"], "bcc": people["bcc"], "subject": subject, "body": body });
    if statement {
        let today = dates::today();
        let edge = |key: &str, usual: String| if s(a, key).is_empty() { Ok(usual) } else { dates::parse(&s(a, key)).map(dates::text) };
        ask["params"] = json!({ "customer": id, "from": edge("from", format!("{}-01", today.format("%Y-%m")))?, "to": edge("until", dates::text(dates::month_end(today)))?, "open": false });
    }
    let draft = mail::draft(asked.app, &ask)?;
    if draft["connected"] != true {
        return Err(plugin_kit::rpc::user("error.mail_off"));
    }
    let offered: Vec<(String, String)> = draft["attach"].as_array().into_iter().flatten().map(|x| (s(x, "key"), s(x, "name"))).collect();
    let keys: Vec<String> = match a["attach"].as_array() {
        Some(all) => all.iter().map(typed).collect(),
        None => draft["attach"].as_array().into_iter().flatten().filter(|x| x["on"] == true).map(|x| s(x, "key")).collect(),
    };
    if let Some(other) = keys.iter().find(|k| !offered.iter().any(|(key, _)| key == *k)) {
        return Err(tell(format!("`attach`: there is no {other}. It can hold: {}", offered.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(", "))));
    }
    ask["attach"] = json!(keys);
    let mut rows = addresses(&show, &Value::Object(people));
    rows.push((show.t("card.subject"), subject));
    rows.push((show.t("card.body"), body));
    let names: Vec<&str> = offered.iter().filter(|(k, _)| keys.contains(k)).map(|(_, name)| name.as_str()).collect();
    rows.push((show.t("card.attached"), if names.is_empty() { show.t("card.nothing") } else { names.join(", ") }));
    let mut revs = vec![];
    if !statement {
        let (row, rev) = show.doc(id)?;
        rows.push(row);
        revs.push(rev);
    }
    let later = asked.action == "later";
    if later {
        let at = moment(&s(a, "at"))?;
        ask["at"] = json!(at);
        rows.push((show.t("card.when"), clock(at)));
    }
    let wrong: Vec<String> = mail::check(asked.app, &ask)?["wrong"].as_array().into_iter().flatten().map(typed).collect();
    if !wrong.is_empty() {
        rows.push((show.t("card.differs"), wrong.join(", ")));
    }
    card(asked, if later { "card.send_later" } else { "card.send" }, rows, revs, move |c, env| {
        let out = mail::schedule_in(c, env, &ask)?;
        let said = if later { "It waits for its time." } else { "It goes out within a minute. quote_management_mails tells whether it did." };
        done(said, json!({ "mail": out["mail"]["id"], "status": out["mail"]["status"] }))
    })
}

fn addresses(show: &Card, to: &Value) -> Rows {
    ["to", "cc", "bcc"].into_iter().map(|k| (show.t(&format!("card.{k}")), to[k].as_array().into_iter().flatten().map(typed).collect::<Vec<_>>().join(", "))).filter(|(_, v)| !v.is_empty()).collect()
}

fn made_up(asked: &Asked) -> Out<Plan> {
    if asked.action == "load" {
        return quiet(asked, |c, env, _| {
            sample::load_in(c, env, &json!({}))?;
            done("Put in made-up customers, documents and payments.", json!({}))
        });
    }
    let count = |table: &str| db::count(asked.db, &format!("SELECT count(*) FROM {table} WHERE sample = 1"), []);
    let show = Card::new(asked)?;
    let mut rows = vec![];
    for (table, label) in [("docs", "card.docs"), ("payments", "kind.payment"), ("customers", "card.customers"), ("items", "card.items"), ("recurring", "kind.recurring")] {
        let n = count(table)?;
        if n > 0 {
            rows.push((show.t(label), show.counted("card.many", n as usize)));
        }
    }
    if rows.is_empty() {
        return Err(tell("There is no sample to clear"));
    }
    rows.push((show.t("card.stays"), show.t("card.own_stays")));
    card(asked, "card.clear_sample", rows, vec![], |c, env| {
        let out = sample::clear_in(c, env, &json!({}))?;
        done("Removed the sample.", out)
    })
}
