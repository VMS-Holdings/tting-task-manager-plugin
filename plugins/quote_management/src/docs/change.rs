//! Changing documents. Every function here works inside the caller's transaction and writes nothing when it refuses.
use super::calc::{Worked, work};
use super::stored;
use crate::money::Off;
use crate::store::{Before, begin, claim, date_or_null, event, forget, id_of, ids_of, json_of, problem, said, take_files, typed};
use crate::dates;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, db, now_ms};

/// The parts of a document as the history names them, with the keys each is made of.
const PARTS: [(&str, &[&str]); 19] = [
    ("number", &["number"]), ("customer", &["customer"]), ("who", &["who"]), ("date", &["date"]), ("due", &["due", "terms"]), ("ref", &["ref"]), ("order_no", &["order_no"]), ("staff", &["staff"]),
    ("price_list", &["price_list"]), ("tax_mode", &["tax_mode"]), ("discount", &["discount_place", "discount_when", "discount_kind", "discount"]), ("shipping", &["shipping"]), ("adjust", &["adjust_name", "adjust"]),
    ("round_to", &["round_to"]), ("tax_own", &["tax_own"]), ("lines", &["lines"]), ("notes", &["notes"]), ("terms_text", &["terms_text"]), ("files", &["files"]),
];

fn changed_parts(old: &Value, new: &Value) -> Vec<String> {
    let mut out: Vec<String> = PARTS.iter().filter(|(_, keys)| keys.iter().any(|k| old[k] != new[k])).map(|(name, _)| format!("event.field.{name}")).collect();
    let empty = plugin_kit::serde_json::Map::new();
    let (was, now) = (old["fields"].as_object().unwrap_or(&empty), new["fields"].as_object().unwrap_or(&empty));
    let text = |m: &plugin_kit::serde_json::Map<String, Value>, k: &String| m.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    for name in now.keys().chain(was.keys().filter(|k| !now.contains_key(*k))) {
        if text(was, name) != text(now, name) {
            out.push(name.clone());
        }
    }
    out
}

/// The names of what was changed after the state `rev`, from the history.
pub fn changed_since(c: &Connection, owner: &str, id: i64, rev: i64) -> Out<Vec<String>> {
    let rows: Vec<String> = db::all(c, "SELECT data FROM comments WHERE owner = ?1 AND owner_id = ?2 AND kind = 'event' ORDER BY id", (owner, id), |r| r.get(0))?;
    let mut out: Vec<String> = vec![];
    for data in rows.iter().map(|d| json_of(d)).filter(|d| d["rev"].as_i64().is_some_and(|n| n > rev)) {
        for name in data["fields"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if !out.iter().any(|o| o == name) {
                out.push(name.to_string());
            }
        }
    }
    Ok(out)
}

/// The payments that have money on an invoice.
pub fn payments_of(c: &Connection, invoice: i64) -> Out<Vec<Value>> {
    let sql = "SELECT DISTINCT p.id, p.number FROM allocations a JOIN payments p ON p.id = a.payment_id WHERE a.invoice_id = ?1 ORDER BY p.id";
    Ok(db::all(c, sql, [invoice], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)? })))?)
}

/// Brings `paid` in step with the allocations.
pub fn recount(c: &Connection, invoices: &[i64]) -> Out<()> {
    for id in invoices {
        c.execute("UPDATE docs SET paid = (SELECT coalesce(sum(amount), 0) FROM allocations WHERE invoice_id = docs.id), updated_at = ?2 WHERE id = ?1", (id, now_ms()))?;
    }
    Ok(())
}

struct Now {
    kind: String,
    number: String,
    customer: i64,
    status: String,
    rev: i64,
    paid: i64,
    lost: bool,
    date: String,
    total: i64,
}

fn now(c: &Connection, id: i64) -> Out<Option<Now>> {
    let sql = "SELECT kind, number, customer_id, status, rev, paid, lost_date IS NOT NULL, date, total FROM docs WHERE id = ?1";
    Ok(db::one(c, sql, [id], |r| Ok(Now { kind: r.get(0)?, number: r.get(1)?, customer: r.get(2)?, status: r.get(3)?, rev: r.get(4)?, paid: r.get(5)?, lost: r.get(6)?, date: r.get(7)?, total: r.get(8)? }))?)
}

fn write_lines(c: &Connection, id: i64, w: &Worked) -> Out<()> {
    c.execute("DELETE FROM doc_lines WHERE doc_id = ?1", [id])?;
    let kept = w.rows.iter().zip(w.totals.amounts.iter().zip(&w.totals.nets)).filter(|(l, _)| !l.empty);
    for (pos, (l, (amount, net))) in kept.enumerate() {
        let tax = l.line.tax.as_ref();
        c.prepare_cached(
            "INSERT INTO doc_lines (doc_id, pos, part, item_id, name, detail, qty, unit, price, price_own, discount_kind, discount, tax_id, tax_name, tax_rate, amount, net)
             VALUES (?1, ?2, ?3, (SELECT id FROM items WHERE id = ?4), ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        )?
        .execute(plugin_kit::rusqlite::params![id, pos as i64, l.part, l.item, l.name, l.detail, l.line.qty, l.unit, l.line.price, l.price_own, l.off_kind, match l.line.off { Off::Percent(n) | Off::Amount(n) => n }, tax.and_then(|t| t.id), tax.map_or("", |t| &t.name), tax.map(|t| t.rate), amount, net])?;
    }
    Ok(())
}

/// Ties the document to what it was made from. An invoice for a delivery note also settles the quote the note was made from.
fn write_links(c: &Connection, id: i64, kind: &str, from: &[i64]) -> Out<()> {
    c.execute("DELETE FROM doc_links WHERE to_id = ?1", [id])?;
    let fits = match kind {
        "invoice" => "'quote', 'delivery'",
        "delivery" => "'quote', 'invoice'",
        _ => return Ok(()),
    };
    for one in from.iter().filter(|n| **n != id) {
        c.execute(&format!("INSERT OR IGNORE INTO doc_links (from_id, to_id) SELECT id, ?2 FROM docs WHERE id = ?1 AND kind IN ({fits})"), (one, id))?;
        if kind == "invoice" {
            c.execute("INSERT OR IGNORE INTO doc_links (from_id, to_id) SELECT l.from_id, ?2 FROM doc_links l JOIN docs q ON q.id = l.from_id AND q.kind = 'quote' JOIN docs n ON n.id = l.to_id AND n.kind = 'delivery' WHERE l.to_id = ?1", (one, id))?;
        }
    }
    Ok(())
}

pub fn save_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    begin(c, env, None)?;
    let given = &a["doc"];
    let id = id_of(&given["id"]);
    let rev = a["rev"].as_i64().or_else(|| given["rev"].as_i64()).unwrap_or(0);
    let old = id.map(|id| now(c, id)).transpose()?.flatten();
    if let Some(id) = id {
        let Some(old) = &old else { return Ok(json!({ "ok": false, "problems": [], "conflict": { "changed": [], "gone": true } })) };
        if old.rev != rev && a["force"] != json!(true) {
            return Ok(json!({ "ok": false, "problems": [], "conflict": { "changed": changed_since(c, "doc", id, rev)?, "gone": false } }));
        }
        if old.kind != s(given, "kind") {
            return Err(user("bad.kind"));
        }
    }
    let mut w = work(c, env, given)?;
    let mut problems = std::mem::take(&mut w.missing);
    problems.append(&mut w.problems);
    let mut answer = json!({ "ok": false });
    if let (Some(id), Some(old)) = (id, &old) {
        if old.status == "void" {
            problems.push(problem("number", None, "bad.void_edit"));
        }
        if old.lost {
            problems.push(problem("total", None, "bad.lost_first"));
        }
        if old.paid > 0 && w.customer != Some(old.customer) {
            problems.push(problem("customer", None, "bad.paid_customer"));
        }
        if w.totals.total < old.paid {
            let mut p = problem("total", None, "bad.paid_total");
            p["vars"] = json!({ "paid": said(c, env, old.paid)? });
            problems.push(p);
        }
        if old.paid > 0 {
            answer["payments"] = json!(payments_of(c, id)?);
        }
    }
    if !problems.is_empty() {
        answer["problems"] = json!(problems);
        return Ok(answer);
    }
    let number = s(given, "number");
    let auto = given["number_auto"].as_bool().unwrap_or(number.is_empty());
    let claimed = claim(c, &w.kind, &number, auto, old.as_ref().map(|o| o.number.as_str()), id.is_none() && rev > 0)?;
    let (number, renumbered) = match claimed {
        Ok(it) => it,
        Err(key) => return Ok(json!({ "ok": false, "problems": [problem("number", None, key)] })),
    };

    let before = id.map(|id| stored(c, id)).transpose()?;
    let (d, t, at) = (&w.doc, &w.totals, now_ms());
    let none_if_empty = |key: &str| Some(s(d, key)).filter(|v| !v.is_empty());
    let id = match id {
        Some(id) => id,
        None => {
            c.execute("INSERT INTO docs (kind, number, customer_id, date, currency, rev, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?6)", (&w.kind, &number, w.customer, s(d, "date"), s(d, "currency"), at))?;
            c.last_insert_rowid()
        }
    };
    c.prepare_cached(
        "UPDATE docs SET number = ?2, customer_id = ?3, who = ?4, who_name = ?5, date = ?6, due = ?7, terms = ?8, ref = ?9, order_no = ?10, staff_id = (SELECT id FROM staff WHERE id = ?11), price_list_id = (SELECT id FROM price_lists WHERE id = ?12),
            tax_mode = ?13, tax_rounding = ?14, tax_own = ?15, discount_place = ?16, discount_when = ?17, discount_kind = ?18, discount = ?19, shipping = ?20, adjust_name = ?21, adjust = ?22, round_to = ?23, notes = ?24, terms_text = ?25, fields = ?26,
            subtotal = ?27, discount_total = ?28, tax_total = ?29, total = ?30, rev = rev + 1, updated_at = ?31 WHERE id = ?1",
    )?
    .execute(plugin_kit::rusqlite::params![
        id, number, w.customer, d["who"].to_string(), s(&d["who"], "name"), s(d, "date"), none_if_empty("due"), s(d, "terms"), s(d, "ref"), s(d, "order_no"), id_of(&d["staff"]), id_of(&d["price_list"]),
        s(d, "tax_mode"), w.rounding, w.tax_own, s(d, "discount_place"), s(d, "discount_when"), s(d, "discount_kind"), w.discount, w.shipping, s(d, "adjust_name"), w.adjust, w.round_to, s(d, "notes"), s(d, "terms_text"), d["fields"].to_string(),
        t.subtotal, t.discount, t.tax, t.total, at,
    ])?;
    write_lines(c, id, &w)?;
    write_links(c, id, &w.kind, &ids_of(&d["from"]))?;
    take_files(c, env, "doc", id, &given["files"])?;
    let rev = old.map_or(1, |o| o.rev + 1);
    match before {
        None => drop(event(c, "doc", id, "created", json!({ "rev": rev }))?),
        Some(before) => {
            let fields = changed_parts(&before, &stored(c, id)?);
            event(c, "doc", id, "changed", json!({ "rev": rev, "fields": fields }))?;
        }
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id, "number": number, "renumbered": renumbered }))
}

/// Several documents changed together: which are left out, and what is needed to take it back.
struct Many {
    kept: Before,
    changed: usize,
    skipped: usize,
    /// Why the first one was left out.
    why: Option<&'static str>,
}

impl Many {
    fn new(c: &Connection, ids: &[i64]) -> Out<Self> {
        let mut kept = Before::keep(c, &[])?;
        for id in ids {
            kept.add(c, "docs", "id = ?1", json!(id))?;
        }
        Ok(Many { kept, changed: 0, skipped: 0, why: None })
    }

    fn skip(&mut self, why: Option<&'static str>) {
        self.skipped += 1;
        self.why = self.why.or(why);
    }

    fn done(&mut self, c: &Connection, id: i64, what: &str, data: Value) -> Out<()> {
        self.changed += 1;
        c.execute("UPDATE docs SET rev = rev + 1, updated_at = ?2 WHERE id = ?1", (id, now_ms()))?;
        let mut data = data;
        data["rev"] = json!(db::count(c, "SELECT rev FROM docs WHERE id = ?1", [id])?);
        let line = event(c, "doc", id, what, data)?;
        self.kept.made("comments", "id = ?1", json!(line));
        Ok(())
    }

    /// Refuses when the only one asked for could not be changed; then there is a reason to give.
    fn answer(self, c: &Connection) -> Rpc {
        if self.changed == 0 {
            return match self.why.filter(|_| self.skipped == 1) {
                Some(why) => Err(user(why)),
                None => Ok(json!({ "changed": 0, "skipped": self.skipped })),
            };
        }
        db::bump(c)?;
        Ok(json!({ "changed": self.changed, "skipped": self.skipped, "undo": self.kept.token(c)? }))
    }
}

fn wanted(a: &Value) -> Out<Vec<i64>> {
    let ids = if a["ids"].is_array() { ids_of(&a["ids"]) } else { id_of(&a["id"]).into_iter().collect() };
    if ids.is_empty() { Err(user("error.gone")) } else { Ok(ids) }
}

/// Another state than the one the screen showed: `revs` is `{ id: rev }`, when the screen sends it.
fn moved(a: &Value, id: i64, rev: i64) -> bool {
    a["revs"][id.to_string()].as_i64().is_some_and(|seen| seen != rev)
}

/// Whether a document can go from its state to another, and what is stored then.
fn step(d: &Now, to: &str) -> Result<&'static str, Option<&'static str>> {
    let held = if d.lost { Some("bad.lost_first") } else if d.paid > 0 { Some("bad.paid_first") } else { None };
    match (d.kind.as_str(), to) {
        ("delivery", "sent" | "issued") if d.status == "draft" => Ok("issued"),
        ("quote" | "invoice", "sent" | "issued") if d.status == "draft" => Ok("sent"),
        (_, "sent" | "issued") => Err(Some("bad.only_draft")),
        ("quote", "accepted") if d.status != "accepted" => Ok("accepted"),
        ("quote", "declined") if d.status != "declined" => Ok("declined"),
        (_, "draft" | "void") if held.is_some() => Err(held),
        (_, "draft") if d.status != "draft" => Ok("draft"),
        ("delivery" | "invoice", "void") if d.status != "void" => Ok("void"),
        _ => Err(None),
    }
}

pub fn status_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let (ids, to, reason) = (wanted(a)?, s(a, "to"), s(a, "reason"));
    if !["sent", "issued", "accepted", "declined", "draft", "void"].contains(&to.as_str()) {
        return Err(user("bad.choice"));
    }
    if to == "void" && reason.is_empty() {
        return Err(user("bad.need_reason"));
    }
    if reason.chars().count() > 500 {
        return Err(user("bad.long"));
    }
    let mut many = Many::new(c, &ids)?;
    for id in ids {
        let Some(d) = now(c, id)? else { many.skip(Some("error.gone")); continue };
        if moved(a, id, d.rev) {
            many.skip(Some("bad.moved"));
            continue;
        }
        let status = match step(&d, &to) {
            Ok(status) => status,
            Err(why) => { many.skip(why); continue }
        };
        if status == "void" {
            many.kept.add(c, "mails", "doc_id = ?1 AND status = 'scheduled'", json!(id))?;
            c.execute("DELETE FROM mails WHERE doc_id = ?1 AND status = 'scheduled'", [id])?;
        }
        c.execute(
            "UPDATE docs SET status = ?2, void_reason = ?3, sent_at = CASE WHEN ?2 IN ('sent', 'issued') THEN ?4 WHEN ?2 = 'draft' THEN NULL ELSE sent_at END,
                promise_date = CASE WHEN ?2 IN ('draft', 'void') THEN NULL ELSE promise_date END WHERE id = ?1",
            (id, status, if status == "void" { reason.as_str() } else { "" }, now_ms()),
        )?;
        many.done(c, id, if status == "sent" || status == "issued" { "sent" } else { "status" }, json!({ "from": d.status, "to": status, "reason": reason, "fields": ["event.field.status"] }))?;
    }
    many.answer(c)
}

pub fn delete_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let (mut deleted, mut blocked) = (0, vec![]);
    for id in wanted(a)? {
        let Some(d) = now(c, id)? else { continue };
        if d.paid > 0 {
            blocked.push(json!({ "id": id, "number": d.number, "payments": payments_of(c, id)? }));
            continue;
        }
        remove(c, env, id)?;
        deleted += 1;
    }
    if deleted > 0 {
        db::bump(c)?;
    }
    Ok(json!({ "deleted": deleted, "blocked": blocked }))
}

/// Removes a document and what hangs on it. Its number stays used.
pub fn remove(c: &Connection, env: &Env, id: i64) -> Out<()> {
    forget(c, env, "doc", id)?;
    c.execute("DELETE FROM mails WHERE doc_id = ?1 AND status = 'scheduled'", [id])?;
    for sql in ["DELETE FROM doc_lines WHERE doc_id = ?1", "DELETE FROM doc_links WHERE from_id = ?1 OR to_id = ?1", "UPDATE recurring_runs SET doc_id = NULL WHERE doc_id = ?1", "UPDATE mails SET doc_id = NULL WHERE doc_id = ?1", "DELETE FROM docs WHERE id = ?1"] {
        c.execute(sql, [id])?;
    }
    Ok(())
}

pub fn bulk_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let (ids, field) = (wanted(a)?, s(a, "field"));
    let text = typed(&a["value"]);
    let most = if matches!(field.as_str(), "notes" | "terms_text") { 5000 } else if field.starts_with("fields.") { 1000 } else { 100 };
    if text.chars().count() > most {
        return Err(user("bad.long"));
    }
    let due = if field == "due" { date_or_null(&a["value"])? } else { None };
    let staff = if field == "staff" { id_of(&a["value"]) } else { None };
    let own = field.strip_prefix("fields.").map(str::to_string);
    if own.as_deref().is_some_and(|n| n.is_empty() || n.contains('"')) || (own.is_none() && !["staff", "due", "ref", "order_no", "notes", "terms_text"].contains(&field.as_str())) {
        return Err(user("bad.choice"));
    }
    let mut many = Many::new(c, &ids)?;
    for id in ids {
        let Some(d) = now(c, id)? else { many.skip(Some("error.gone")); continue };
        let why = if moved(a, id, d.rev) { Some("bad.moved") } else if d.status == "void" { Some("bad.void_edit") } else if field == "due" && d.kind == "delivery" { Some("bad.no_due") } else if due.as_ref().is_some_and(|day| *day < d.date) { Some("bad.due_before") } else { None };
        if why.is_some() {
            many.skip(why);
            continue;
        }
        match (field.as_str(), &own) {
            (_, Some(name)) => c.execute("UPDATE docs SET fields = json_set(fields, '$.\"' || ?2 || '\"', ?3) WHERE id = ?1", (id, name, &text))?,
            ("staff", _) => c.execute("UPDATE docs SET staff_id = (SELECT id FROM staff WHERE id = ?2) WHERE id = ?1", (id, staff))?,
            ("due", _) => c.execute("UPDATE docs SET due = ?2, terms = CASE WHEN kind = 'invoice' THEN 'own' ELSE terms END WHERE id = ?1", (id, &due))?,
            (column, _) => c.execute(&format!("UPDATE docs SET {column} = ?2 WHERE id = ?1"), (id, &text))?,
        };
        let name = own.clone().unwrap_or_else(|| format!("event.field.{field}"));
        many.done(c, id, "changed", json!({ "fields": [name] }))?;
    }
    many.answer(c)
}

/// One invoice that was sent and has money to come.
fn waiting(c: &Connection, a: &Value) -> Out<(i64, Now, Many)> {
    let id = id_of(&a["id"]).ok_or_else(|| user("error.gone"))?;
    let d = now(c, id)?.ok_or_else(|| user("error.gone"))?;
    if d.kind != "invoice" || d.status != "sent" || d.lost || d.total <= d.paid {
        return Err(user("bad.not_open"));
    }
    Ok((id, d, Many::new(c, &[id])?))
}

pub fn promise_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let (id, _, mut many) = waiting(c, a)?;
    let (date, note) = (date_or_null(&a["date"])?, s(a, "note"));
    if note.chars().count() > 500 {
        return Err(user("bad.long"));
    }
    c.execute("UPDATE docs SET promise_date = ?2, promise_note = ?3 WHERE id = ?1", (id, &date, if date.is_some() { note.as_str() } else { "" }))?;
    many.done(c, id, "promise", json!({ "date": date, "note": note, "fields": ["event.field.promise"] }))?;
    many.answer(c)
}

pub fn lose_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let (id, d, mut many) = waiting(c, a)?;
    let date = date_or_null(&a["date"])?.unwrap_or_else(|| dates::text(dates::today()));
    let reason = s(a, "reason");
    if reason.is_empty() {
        return Err(user("bad.need_reason"));
    }
    if reason.chars().count() > 500 {
        return Err(user("bad.long"));
    }
    if date < d.date {
        return Err(user("bad.before_invoice"));
    }
    let amount = d.total - d.paid;
    c.execute("UPDATE docs SET lost = ?2, lost_date = ?3, lost_reason = ?4, promise_date = NULL WHERE id = ?1", (id, amount, &date, &reason))?;
    many.done(c, id, "lost", json!({ "date": date, "reason": reason, "amount": amount, "fields": ["event.field.status"] }))?;
    many.answer(c)
}

pub fn unlose_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let id = id_of(&a["id"]).ok_or_else(|| user("error.gone"))?;
    if !now(c, id)?.is_some_and(|d| d.lost) {
        return Err(user("error.gone"));
    }
    let mut many = Many::new(c, &[id])?;
    c.execute("UPDATE docs SET lost = 0, lost_date = NULL, lost_reason = '' WHERE id = ?1", [id])?;
    many.done(c, id, "unlost", json!({ "fields": ["event.field.status"] }))?;
    many.answer(c)
}
