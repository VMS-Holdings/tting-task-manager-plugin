//! Seafarers.
use crate::book::{Book, Person};
use crate::certs;
use crate::cx::Cx;
use crate::db::{all, one as find, put_setting, setting};
use crate::rpc::{Bad, Out, Rpc, id, s, user};
use crate::rules::{self, iso, iso_or};
use crate::words::{self, plain};
use crate::{files, rpc};
use serde_json::{Value, json};

/// Text boxes and how much fits in each.
const TEXTS: [(&str, usize); 11] = [
    ("name", 60),
    ("name_en", 60),
    ("agency", 60),
    ("nationality", 60),
    ("email", 60),
    ("phone", 60),
    ("mobile", 60),
    ("emergency", 60),
    ("address", 200),
    ("address_en", 200),
    ("note", 2000),
];

/// The next code. The number of a person who was removed is not given again.
pub fn next_code(x: &Cx) -> Out<String> {
    let top = find(x.c, "SELECT MAX(CAST(SUBSTR(code, 2) AS INTEGER)) FROM people", [], |r| r.get::<_, Option<i64>>(0))?.flatten().unwrap_or(0);
    let n = setting(x.c, "last_code")?.as_i64().unwrap_or(0).max(top) + 1;
    put_setting(x.c, "last_code", &json!(n))?;
    Ok(format!("P{n:06}"))
}

/// Names written on stays follow the person and the ship they are of. The past of one who is gone keeps its own.
pub fn sync_names(x: &Cx) -> Out<()> {
    x.c.execute_batch(
        "UPDATE stints SET person_name = p.shown, person_code = p.code
           FROM (SELECT id, code, CASE WHEN name = '' THEN name_en ELSE name END AS shown FROM people) p
          WHERE p.id = stints.person_id AND (person_name <> p.shown OR person_code <> p.code);
         UPDATE stints SET agency = p.agency FROM people p WHERE p.id = stints.person_id AND stints.status <> 'done' AND stints.agency <> p.agency;
         UPDATE stints SET vessel_name = v.name FROM vessels v WHERE v.id = stints.vessel_id AND vessel_name <> v.name;",
    )?;
    Ok(())
}

/// The ship a person is on or will be on.
fn vessel<'b>(book: &'b Book, p: &Person) -> Option<&'b str> {
    let mut mine = book.stints_of(p.id).filter(|s| !s.is("done"));
    book.aboard(p.id).or_else(|| mine.next()).map(|s| s.vessel.as_str())
}

pub fn matches(p: &Person, q: &str) -> bool {
    q.is_empty() || plain(&p.name).contains(q) || plain(&p.name_en).contains(q) || p.code.to_lowercase().contains(q)
}

pub fn rows(book: &Book, args: &Value) -> Vec<Value> {
    let (q, status, rank) = (plain(&s(args, "q")), s(args, "status"), s(args, "rank"));
    let fits = |p: &&Person| matches(p, &q) && (status.is_empty() || book.status(p.id) == status) && (rank.is_empty() || p.rank == rank);
    let row = |p: &Person| {
        let urgent = book.types.iter().any(|t| book.best(p.id, t.id).is_some_and(|c| rules::within(c.expires, book.today, 1)));
        json!({ "id": p.id, "code": p.code, "name": p.name, "name_en": p.name_en, "rank": p.rank, "agency": p.agency, "nationality": p.nationality,
            "status": book.status(p.id), "vessel": vessel(book, p), "urgent": urgent })
    };
    book.people.iter().filter(fits).map(row).collect()
}

pub fn list(x: &Cx, args: &Value) -> Rpc {
    let book = Book::load(x)?;
    Ok(json!({ "rows": rows(&book, args), "total": book.people.len() }))
}

pub fn one(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    let book = Book::load(x)?;
    let p = book.person(id).ok_or_else(|| user("error.gone"))?;
    let cols = "joined, email, phone, mobile, emergency, address, address_en, note, photo";
    let own = find(x.c, &format!("SELECT {cols} FROM people WHERE id = ?1"), [id], |r| {
        (0..9).map(|i| r.get::<_, Option<String>>(i)).collect::<rusqlite::Result<Vec<_>>>()
    })?;
    let own = own.ok_or_else(|| user("error.gone"))?;
    let text = |i: usize| own[i].clone().unwrap_or_default();

    let mut mine: Vec<_> = book.certs_of(id).collect();
    mine.sort_by_key(|c| (c.expires.is_none(), c.expires, c.id));
    let of = |key: &str| -> Vec<Value> {
        let kind = book.types.iter().find(|t| t.key == key).map(|t| t.id);
        let row = |c: &&&crate::book::Cert| json!({ "id": c.id, "type": book.type_name(c.type_id), "number": c.number, "expires": iso_or(c.expires), "left": rules::left(c.expires, x.today) });
        mine.iter().filter(|c| Some(c.type_id) == kind).map(|c| row(&c)).collect()
    };
    let contract = book.types.iter().filter(|t| t.kind == "contract").filter_map(|t| book.best(id, t.id)).max_by_key(|c| c.expires);
    let certs: Vec<Value> = mine
        .iter()
        .map(|c| {
            let mut v = certs::row(&book, c, x.today);
            v["history"] = certs::history(&book, c);
            v
        })
        .collect();
    let mut moves =
        all(x.c, "SELECT m.date, m.kind, m.stint_id, m.id FROM moves m JOIN stints s ON s.id = m.stint_id WHERE s.person_id = ?1", [id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
        })?;
    // Leaving one ship and joining another on the same day reads in that order.
    moves.sort_by(|a, b| (&b.0, b.1 == "on", b.3).cmp(&(&a.0, a.1 == "on", a.3)));
    let moves: Vec<Value> = moves
        .iter()
        .filter_map(|(date, kind, stint, _)| Some((date, kind, book.stint(*stint)?)))
        .map(|(date, kind, st)| json!({ "date": date, "kind": kind, "vessel": st.vessel, "rank": st.rank, "seat": st.seat }))
        .collect();
    let planned: Vec<Value> = book
        .stints_of(id)
        .filter(|s| s.is("planned"))
        .map(|s| json!({ "id": s.id, "rev": s.rev, "vessel": s.vessel, "rank": s.rank, "seat": s.seat, "on": iso(s.on), "due": iso_or(s.due), "prev_name": book.prev(s).filter(|p| !p.is("done")).map(|p| &p.name) }))
        .collect();
    Ok(json!({
        "id": p.id, "rev": p.rev, "code": p.code, "name": p.name, "name_en": p.name_en, "rank": p.rank, "agency": p.agency, "nationality": p.nationality,
        "joined": own[0], "born": iso_or(p.born), "email": text(1), "phone": text(2), "mobile": text(3), "emergency": text(4), "address": text(5), "address_en": text(6), "note": text(7),
        "photo": own[8].as_deref().map_or(Value::Null, |f| files::photo(x, f)), "sample": p.sample, "status": book.status(id), "vessel": vessel(&book, p),
        "main": { "license": of("license"), "radio": of("radio"), "passport": of("passport"), "seaman_book": of("seaman_book"), "medical": of("medical"),
            "contract": contract.map(|c| json!({ "id": c.id, "from": iso_or(c.issued), "to": iso_or(c.expires), "left": rules::left(c.expires, x.today) })) },
        "certs": certs, "moves": moves, "planned": planned,
    }))
}

pub fn save(x: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64();
    if let Some(answer) = id.map(|id| x.stale("people", id, &args["rev"], || one(x, args))).transpose()?.flatten() {
        return Ok(answer);
    }
    let old = id
        .map(|id| find(x.c, "SELECT name, name_en FROM people WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))))
        .transpose()?
        .flatten()
        .unwrap_or_default();
    let mut bad = Bad::default();
    let mut cols: Vec<(&str, Value)> = vec![];
    for (field, max) in TEXTS {
        if let Some(mut text) = bad.text(args, field, max) {
            if field == "nationality" {
                text = words::country(&x.env.texts, &text);
            }
            cols.push((field, json!(text)));
        }
    }
    let now = |field: &str, before: &str| cols.iter().find(|c| c.0 == field).and_then(|c| c.1.as_str()).unwrap_or(before).to_string();
    if now("name", &old.0).is_empty() && now("name_en", &old.1).is_empty() {
        bad.add("name", "bad.name", json!({}));
    }
    match (args.get("rank").and_then(Value::as_str), id) {
        (Some(r), _) if rules::rank_at(r).is_some() => cols.push(("rank", json!(r))),
        (None, Some(_)) => {}
        _ => bad.add("rank", "bad.required", json!({})),
    }
    for field in ["joined", "born"] {
        if let Some(d) = bad.day(args, field) {
            if field == "born" && d.is_some_and(|d| d > x.today) {
                bad.add(field, "bad.future", json!({}));
            }
            cols.push((field, iso_or(d)));
        }
    }
    if !bad.clear() {
        return Ok(bad.answer());
    }
    let id = match id {
        Some(id) => {
            if !cols.is_empty() {
                x.set("people", id, &cols)?;
            }
            id
        }
        None => {
            cols.push(("code", json!(next_code(x)?)));
            x.insert("people", &cols)?
        }
    };
    sync_names(x)?;
    let code: Option<String> = find(x.c, "SELECT code FROM people WHERE id = ?1", [id], |r| r.get(0))?;
    Ok(json!({ "ok": true, "id": id, "code": code, "rev": x.rev("people", id)? }))
}

/// How many papers and copies go with a person.
pub fn with(book: &Book, id: i64) -> (usize, usize) {
    let certs = book.certs_of(id).count();
    (certs, book.all_certs_of(id).map(|c| book.copy_count(c.id)).sum())
}

pub fn delete(x: &Cx, args: &Value) -> Rpc {
    let id = rpc::id(args, "id")?;
    if let Some(answer) = x.stale("people", id, &args["rev"], || one(x, args))? {
        return Ok(answer);
    }
    let book = Book::load(x)?;
    if book.stints_of(id).any(|s| !s.is("done")) {
        return Err(user("bad.person_used"));
    }
    remove(x, &book, id)?;
    Ok(json!({ "ok": true }))
}

/// The past keeps the name and the code.
pub fn remove(x: &Cx, book: &Book, id: i64) -> Out<()> {
    for s in book.stints_of(id) {
        x.set("stints", s.id, &[("person_id", Value::Null)])?;
    }
    for c in book.all_certs_of(id) {
        certs::remove(x, c.id)?;
    }
    if let Some(Some(photo)) = find(x.c, "SELECT photo FROM people WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0))? {
        x.trash(&photo)?;
    }
    x.delete("people", id)
}

pub fn set_photo(x: &Cx, args: &Value) -> Rpc {
    let id = rpc::id(args, "person_id")?;
    if let Some(answer) = x.stale("people", id, &args["rev"], || one(x, &json!({ "id": id })))? {
        return Ok(answer);
    }
    let new = match args["token"].as_str() {
        None => Value::Null,
        Some(token) => {
            let f = files::sent(x.env, token)?;
            if f.bytes.len() as u64 > files::PHOTO_TOP {
                return Err(user("error.too_big"));
            }
            let mime = files::mime(&f.bytes).filter(|m| m.starts_with("image/")).ok_or_else(|| user("error.copy_kind"))?;
            json!(files::keep(x.env, &f.bytes, mime)?)
        }
    };
    if let Some(Some(old)) = find(x.c, "SELECT photo FROM people WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0))? {
        x.trash(&old)?;
    }
    x.set("people", id, &[("photo", new)])?;
    Ok(json!({ "ok": true, "id": id, "rev": x.rev("people", id)? }))
}
