//! Papers: licences, passports, contracts, their renewals and their copies.
use crate::book::{Book, Cert, CertType, Person};
use crate::cx::Cx;
use crate::db::{count, one as find};
use crate::rpc::{Bad, Out, Rpc, id, list as items, s, user};
use crate::rules::{self, Day, KINDS, NEEDED, day, iso, iso_or};
use crate::words::plain;
use crate::{files, people};
use serde_json::{Value, json};

const ROWS: usize = 500;
const COPIES: usize = 10;

fn whose(book: &Book, p: &Person, t: &CertType) -> Value {
    let on = book.aboard(p.id);
    json!({ "id": null, "rev": null, "person_id": p.id, "code": p.code, "name": p.shown(), "rank": p.rank, "type_id": t.id, "type": t.name, "kind": t.kind,
        "issued": null, "expires": null, "left": null, "vessel_id": on.and_then(|s| s.vessel_id), "vessel": on.map(|s| &s.vessel), "aboard": on.is_some(), "number": "", "copies": [] })
}

pub fn row(book: &Book, c: &Cert, basis: Day) -> Value {
    let (Some(p), Some(t)) = (book.person(c.person_id), book.cert_type(c.type_id)) else { return Value::Null };
    let mut v = whose(book, p, t);
    v["id"] = json!(c.id);
    v["rev"] = json!(c.rev);
    v["issued"] = iso_or(c.issued);
    v["expires"] = iso_or(c.expires);
    v["left"] = json!(rules::left(c.expires, basis));
    v["number"] = json!(c.number);
    v["copies"] = json!(book.copies(c.id));
    v
}

/// The ones this took the place of, the latest first.
pub fn history(book: &Book, c: &Cert) -> Value {
    let all: Vec<&Cert> = book.all_certs_of(c.person_id).collect();
    let (mut at, mut out) = (vec![c.id], vec![]);
    while let Some(id) = at.pop() {
        for old in all.iter().filter(|o| o.replaced_by == Some(id) && o.id != id) {
            out.push(json!({ "id": old.id, "issued": iso_or(old.issued), "expires": iso_or(old.expires), "number": old.number, "copies": book.copies(old.id) }));
            at.push(old.id);
        }
    }
    json!(out)
}

/// The others in the line of renewals a paper is in.
fn line_of(book: &Book, id: i64) -> Vec<i64> {
    let mut line = vec![id];
    let mut at = 0;
    while let Some(&one) = line.get(at) {
        let near = |c: &&Cert| c.replaced_by == Some(one) || book.certs.iter().any(|o| o.id == one && o.replaced_by == Some(c.id));
        let more: Vec<i64> = book.certs.iter().filter(near).map(|c| c.id).filter(|c| !line.contains(c)).collect();
        line.extend(more);
        at += 1;
    }
    line.split_off(1)
}

/// How a person stands with a paper: `na` is for those who need not have it.
fn standing(book: &Book, p: &Person, t: &CertType, basis: Day) -> &'static str {
    match book.best(p.id, t.id) {
        None if t.needed_for(&p.rank) => "none",
        None => "na",
        Some(c) if rules::left(c.expires, basis).is_some_and(|l| l < 0) => "past",
        Some(c) if rules::within(c.expires, basis, 1) => "soon",
        Some(_) => "valid",
    }
}

/// The list as it is filtered, in the order of what runs out first.
pub fn rows(book: &Book, args: &Value) -> (Vec<Value>, Day) {
    let basis = args["basis"].as_str().and_then(day).unwrap_or(book.today);
    let q = plain(&s(args, "q"));
    let (rank, nation, class, aboard, state) = (s(args, "rank"), s(args, "nation"), s(args, "class"), s(args, "aboard"), s(args, "state"));
    let (type_id, vessel) = (args["type"].as_i64(), args["vessel"].as_i64());
    let within = args["within"].as_str().map(String::from).or_else(|| args["within"].as_i64().map(|n| n.to_string())).unwrap_or_default();
    let who = |p: &Person| {
        let on = book.aboard(p.id);
        people::matches(p, &q)
            && (rank.is_empty() || p.rank == rank)
            && (nation.is_empty() || p.nationality == nation)
            && (class.is_empty() || rules::officer(&p.rank) == (class == "officer"))
            && (aboard.is_empty() || on.is_some() == (aboard == "yes"))
            && vessel.is_none_or(|v| on.is_some_and(|s| s.vessel_id == Some(v)))
    };
    let when = |c: &Cert| match within.as_str() {
        "past" => rules::left(c.expires, basis).is_some_and(|l| l < 0),
        w => w.parse().map_or(true, |n: u32| rules::within(c.expires, basis, n.min(120))),
    };
    let mut found: Vec<(Option<Day>, &Person, &CertType, Option<&Cert>)> = vec![];
    for p in book.people.iter().filter(|p| who(p)) {
        for t in book.types.iter().filter(|t| type_id.is_none_or(|id| id == t.id)) {
            // A number of the totals counts each person once, by the paper that counts.
            if !state.is_empty() {
                if standing(book, p, t, basis) == state {
                    let c = book.best(p.id, t.id);
                    found.push((c.and_then(|c| c.expires), p, t, c));
                }
                continue;
            }
            found.extend(book.certs_of(p.id).filter(|c| c.type_id == t.id && when(c)).map(|c| (c.expires, p, t, Some(c))));
        }
    }
    found.sort_by_key(|(e, p, t, c)| (e.is_none(), *e, &p.code, t.id, c.map(|c| c.id)));
    (found.into_iter().map(|(_, p, t, c)| c.map_or_else(|| whose(book, p, t), |c| row(book, c, basis))).collect(), basis)
}

pub fn list(x: &Cx, args: &Value) -> Rpc {
    let (mut rows, basis) = rows(&Book::load(x)?, args);
    let total = rows.len();
    rows.truncate(ROWS);
    Ok(json!({ "rows": rows, "total": total, "basis": iso(basis) }))
}

pub fn stats(x: &Cx) -> Rpc {
    let book = Book::load(x)?;
    let row = |t: &CertType| {
        let mut v = json!({ "type_id": t.id, "name": t.name, "kind": t.kind, "valid": 0, "soon": 0, "past": 0, "none": 0, "na": 0 });
        for p in &book.people {
            let k = standing(&book, p, t, x.today);
            v[k] = json!(v[k].as_i64().unwrap_or(0) + 1);
        }
        v
    };
    Ok(json!({ "people": book.people.len(), "rows": book.types.iter().map(row).collect::<Vec<_>>() }))
}

/// Current papers that run out within a month or have already, the first ones first.
pub fn urgent(book: &Book) -> Vec<&Cert> {
    let mut out: Vec<&Cert> = book.certs.iter().filter(|c| c.replaced_by.is_none() && rules::within(c.expires, book.today, 1)).collect();
    out.sort_by_key(|c| (c.expires, book.person(c.person_id).map(|p| p.code.clone()), c.id));
    out
}

pub fn one(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    let book = Book::load(x)?;
    let c = book.certs.iter().find(|c| c.id == id).ok_or_else(|| user("error.gone"))?;
    let mut v = row(&book, c, x.today);
    let p = book.person(c.person_id).ok_or_else(|| user("error.gone"))?;
    v["status"] = json!(book.status(p.id));
    v["needed"] = json!(book.cert_type(c.type_id).is_some_and(|t| t.needed_for(&p.rank)));
    v["history"] = history(&book, c);
    Ok(v)
}

// ---------- changes ----------
/// The days of a paper: a contract has both.
pub fn check_days(bad: &mut Bad, contract: bool, issued: Option<Day>, expires: Option<Day>) {
    if contract {
        for (field, d) in [("issued", issued), ("expires", expires)] {
            if d.is_none() {
                bad.add(field, "bad.required", json!({}));
            }
        }
    }
    if issued.zip(expires).is_some_and(|(a, b)| b < a) {
        bad.add("expires", "bad.before_issued", json!({}));
    }
}

fn tokens(args: &Value) -> Vec<String> {
    items(args, "tokens").iter().filter_map(|t| t.as_str().map(String::from)).collect()
}

fn attach(x: &Cx, cert: i64, tokens: &[String]) -> Out<()> {
    let there = count(x.c, "SELECT COUNT(*) FROM copies WHERE cert_id = ?1", [cert])? as usize;
    if there + tokens.len() > COPIES {
        return Err(user("bad.copies"));
    }
    for token in tokens {
        let f = files::sent(x.env, token)?;
        let mime = files::mime(&f.bytes).ok_or_else(|| user("error.copy_kind"))?;
        let file = files::keep(x.env, &f.bytes, mime)?;
        x.insert(
            "copies",
            &[("cert_id", json!(cert)), ("name", json!(f.name)), ("file", json!(file)), ("mime", json!(mime)), ("size", json!(f.bytes.len()))],
        )?;
    }
    Ok(())
}

fn saved(x: &Cx, id: i64) -> Rpc {
    Ok(json!({ "ok": true, "id": id, "rev": x.rev("certs", id)? }))
}

pub fn save(x: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64();
    if let Some(answer) = id.map(|id| x.stale("certs", id, &args["rev"], || one(x, args))).transpose()?.flatten() {
        return Ok(answer);
    }
    let book = Book::load(x)?;
    let old = id.and_then(|id| book.certs.iter().find(|c| c.id == id));
    let mut bad = Bad::default();
    let mut cols: Vec<(&str, Value)> = vec![];
    let person = args["person_id"].as_i64().or(old.map(|c| c.person_id)).and_then(|p| book.person(p));
    let kind = args["type_id"].as_i64().or(old.map(|c| c.type_id)).and_then(|t| book.cert_type(t));
    match person {
        Some(p) if old.is_none_or(|c| c.person_id != p.id) => cols.push(("person_id", json!(p.id))),
        Some(_) => {}
        None => bad.add("person_id", "bad.required", json!({})),
    }
    match kind {
        Some(t) if old.is_none_or(|c| c.type_id != t.id) => cols.push(("type_id", json!(t.id))),
        Some(_) => {}
        None => bad.add("type_id", "bad.required", json!({})),
    }
    let (issued, expires) = (bad.day(args, "issued"), bad.day(args, "expires"));
    if let Some(d) = issued {
        cols.push(("issued", iso_or(d)));
    }
    if let Some(d) = expires {
        cols.push(("expires", iso_or(d)));
    }
    if let Some(n) = bad.text(args, "number", 60) {
        cols.push(("number", json!(n)));
    }
    let now = |new: Option<Option<Day>>, old: Option<Day>| new.unwrap_or(old);
    check_days(
        &mut bad,
        kind.is_some_and(|t| t.kind == "contract"),
        now(issued, old.and_then(|c| c.issued)),
        now(expires, old.and_then(|c| c.expires)),
    );
    if !bad.clear() {
        return Ok(bad.answer());
    }
    let id = match id {
        Some(id) => {
            // Its renewals and the ones before it are one paper, so they stay together.
            let whose: Vec<(&str, Value)> = cols.iter().filter(|c| matches!(c.0, "person_id" | "type_id")).cloned().collect();
            for other in if whose.is_empty() { vec![] } else { line_of(&book, id) } {
                x.set("certs", other, &whose)?;
            }
            if !cols.is_empty() {
                x.set("certs", id, &cols)?;
            }
            id
        }
        None => x.insert("certs", &cols)?,
    };
    attach(x, id, &tokens(args))?;
    saved(x, id)
}

/// A new paper in the place of one of the same kind. It is the user's, also when the old one is made up.
pub fn replace(x: &Cx, old: &Cert, issued: Option<Day>, expires: Option<Day>, number: &str) -> Out<i64> {
    let new = x.insert(
        "certs",
        &[
            ("person_id", json!(old.person_id)),
            ("type_id", json!(old.type_id)),
            ("issued", iso_or(issued)),
            ("expires", iso_or(expires)),
            ("number", json!(number)),
        ],
    )?;
    x.set("certs", old.id, &[("replaced_by", json!(new))])?;
    Ok(new)
}

pub fn renew(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    if let Some(answer) = x.stale("certs", id, &args["rev"], || one(x, args))? {
        return Ok(answer);
    }
    let book = Book::load(x)?;
    let old = book.certs.iter().find(|c| c.id == id).ok_or_else(|| user("error.gone"))?;
    if old.replaced_by.is_some() {
        return Ok(json!({ "ok": false, "conflict": { "gone": false, "now": one(x, args)?, "fields": [] } }));
    }
    let mut bad = Bad::default();
    let (issued, expires) = (bad.day(args, "issued").flatten(), bad.day(args, "expires").flatten());
    let number = bad.text(args, "number", 60).unwrap_or_default();
    check_days(&mut bad, book.cert_type(old.type_id).is_some_and(|t| t.kind == "contract"), issued, expires);
    if !bad.clear() {
        return Ok(bad.answer());
    }
    let new = replace(x, old, issued, expires, &number)?;
    attach(x, new, &tokens(args))?;
    saved(x, new)
}

pub fn delete(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    if let Some(answer) = x.stale("certs", id, &args["rev"], || one(x, args))? {
        return Ok(answer);
    }
    // The one it took the place of counts again, or goes behind the one that came after.
    let book = Book::load(x)?;
    let after = book.certs.iter().find(|c| c.id == id).and_then(|c| c.replaced_by);
    for old in book.certs.iter().filter(|c| c.replaced_by == Some(id)) {
        x.set("certs", old.id, &[("replaced_by", json!(after))])?;
    }
    remove(x, id)?;
    Ok(json!({ "ok": true }))
}

/// A paper with its copies.
pub fn remove(x: &Cx, id: i64) -> Out<()> {
    for (copy, file) in
        crate::db::all(x.c, "SELECT id, file FROM copies WHERE cert_id = ?1", [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
    {
        x.trash(&file)?;
        x.delete("copies", copy)?;
    }
    x.delete("certs", id)
}

// ---------- copies ----------
struct Copy {
    name: String,
    file: String,
    mime: String,
}

fn copy(x: &Cx, args: &Value) -> Out<Copy> {
    let id = id(args, "id")?;
    let found =
        find(x.c, "SELECT name, file, mime FROM copies WHERE id = ?1", [id], |r| Ok(Copy { name: r.get(0)?, file: r.get(1)?, mime: r.get(2)? }))?;
    found.ok_or_else(|| user("error.gone"))
}

pub fn add_copies(x: &Cx, args: &Value) -> Rpc {
    let cert = id(args, "cert_id")?;
    x.rev("certs", cert)?.ok_or_else(|| user("error.gone"))?;
    attach(x, cert, &tokens(args))?;
    Ok(json!({ "ok": true, "id": cert }))
}

pub fn read_copy(x: &Cx, args: &Value) -> Rpc {
    let c = copy(x, args)?;
    if !c.mime.starts_with("image/") {
        return Err(user("error.copy_kind"));
    }
    Ok(json!({ "name": c.name, "mime": c.mime, "url": files::data_url(x.env, &c.file, &c.mime)? }))
}

pub fn export_copy(x: &Cx, args: &Value) -> Rpc {
    let c = copy(x, args)?;
    files::hand(x.env, &c.name, &std::fs::read(files::inside(x.env, &c.file)?)?)
}

pub fn delete_copy(x: &Cx, args: &Value) -> Rpc {
    let c = copy(x, args)?;
    x.trash(&c.file)?;
    x.delete("copies", id(args, "id")?)?;
    Ok(json!({ "ok": true }))
}

// ---------- kinds of paper ----------
pub fn types(x: &Cx, book: &Book) -> Out<Value> {
    let used = crate::db::all(x.c, "SELECT DISTINCT type_id FROM certs", [], |r| r.get::<_, i64>(0))?;
    let row = |t: &CertType| json!({ "id": t.id, "key": (!t.key.is_empty()).then_some(&t.key), "name": t.name, "kind": t.kind, "needed": t.needed, "used": used.contains(&t.id), "rev": t.rev });
    Ok(json!(book.types.iter().map(row).collect::<Vec<_>>()))
}

pub fn save_type(x: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64();
    let book = Book::load(x)?;
    let now = || {
        Ok(id
            .and_then(|id| book.cert_type(id))
            .map_or(Value::Null, |t| json!({ "id": t.id, "rev": t.rev, "name": t.name, "kind": t.kind, "needed": t.needed })))
    };
    if let Some(answer) = id.map(|id| x.stale("cert_types", id, &args["rev"], now)).transpose()?.flatten() {
        return Ok(answer);
    }
    let old = id.and_then(|id| book.cert_type(id));
    let mut bad = Bad::default();
    let mut cols: Vec<(&str, Value)> = vec![];
    let name = bad.text(args, "name", 60);
    if name.as_deref().map_or(old.is_none(), str::is_empty) {
        bad.add("name", "bad.required", json!({}));
    }
    if let Some(n) = &name {
        if book.types.iter().any(|t| Some(t.id) != id && plain(&t.name) == plain(n)) {
            bad.add("name", "bad.same_name", json!({}));
        }
        // Left as it reads now, a built-in name goes on following the language.
        let own = old.filter(|t| !t.key.is_empty()).is_some_and(|t| t.name == *n);
        if !own {
            cols.push(("name", json!(n)));
        }
    }
    for (field, all, first) in [("kind", &KINDS[..], "paper"), ("needed", &NEEDED[..], "none")] {
        match args[field].as_str() {
            Some(v) if all.contains(&v) => cols.push((field, json!(v))),
            Some(_) => bad.add(field, "bad.required", json!({})),
            None if id.is_none() => cols.push((field, json!(first))),
            None => {}
        }
    }
    if !bad.clear() {
        return Ok(bad.answer());
    }
    let id = match id {
        Some(id) => {
            if !cols.is_empty() {
                x.set("cert_types", id, &cols)?;
            }
            id
        }
        None => x.insert("cert_types", &cols)?,
    };
    Ok(json!({ "ok": true, "id": id, "rev": x.rev("cert_types", id)? }))
}

pub fn delete_type(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    if let Some(answer) = x.stale("cert_types", id, &args["rev"], || Ok(Value::Null))? {
        return Ok(answer);
    }
    if count(x.c, "SELECT COUNT(*) FROM certs WHERE type_id = ?1", [id])? > 0 {
        return Err(user("bad.type_used"));
    }
    x.delete("cert_types", id)?;
    Ok(json!({ "ok": true }))
}
