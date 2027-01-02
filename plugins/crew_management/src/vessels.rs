//! Ships and how many of each rank they carry.
use crate::book::Book;
use crate::cx::Cx;
use crate::people::sync_names;
use crate::rpc::{Bad, Out, Rpc, id, user};
use crate::rules::{RANKS, SEATS_TOP, default_seats, seats_json};
use crate::words::plain;
use serde_json::{Value, json};

pub fn row(book: &Book, id: i64) -> Value {
    let Some(v) = book.vessel(id) else { return Value::Null };
    let total: i64 = RANKS.iter().map(|r| book.seats(id, r.0)).sum();
    let aboard = book.stints.iter().filter(|s| s.vessel_id == Some(id) && s.is("aboard")).count() as i64;
    let used = book.stints.iter().any(|s| s.vessel_id == Some(id) && !s.is("done"));
    json!({ "id": v.id, "name": v.name, "used": used, "rev": v.rev, "seats": seats_json(|r| v.seats.get(r).copied().unwrap_or(0)), "total": total, "aboard": aboard })
}

pub fn put_seats(x: &Cx, id: i64, seats: &[(&str, i64)]) -> Out<()> {
    x.touch("vessels", id)?;
    for (rank, n) in seats {
        x.c.execute(
            "INSERT INTO seats (vessel_id, rank, n) VALUES (?1, ?2, ?3) ON CONFLICT (vessel_id, rank) DO UPDATE SET n = excluded.n",
            (id, rank, n),
        )?;
    }
    Ok(())
}

pub fn save(x: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64();
    let book = Book::load(x)?;
    if let Some(answer) = id.map(|id| x.stale("vessels", id, &args["rev"], || Ok(row(&book, id)))).transpose()?.flatten() {
        return Ok(answer);
    }
    let mut bad = Bad::default();
    let name = bad.text(args, "name", 60);
    if name.as_deref().map_or(id.is_none(), str::is_empty) {
        bad.add("name", "bad.required", json!({}));
    }
    if let Some(n) = &name
        && book.vessels.iter().any(|v| Some(v.id) != id && plain(&v.name) == plain(n))
    {
        bad.add("name", "bad.same_name", json!({}));
    }
    let mut seats: Vec<(&str, i64)> = if id.is_none() { RANKS.iter().map(|r| (r.0, default_seats(r.0))).collect() } else { vec![] };
    for (rank, n) in args["seats"].as_object().into_iter().flatten() {
        let Some(rank) = RANKS.iter().map(|r| r.0).find(|r| r == rank) else { continue };
        let Some(n) = n.as_i64().filter(|n| (0..=SEATS_TOP).contains(n)) else {
            bad.add(rank, "bad.seat", json!({}));
            continue;
        };
        if id.is_some_and(|id| n < book.used(id, rank)) {
            bad.add(rank, "bad.seat_used", json!({}));
        }
        seats.retain(|s| s.0 != rank);
        seats.push((rank, n));
    }
    if !bad.clear() {
        return Ok(bad.answer());
    }
    let id = match id {
        Some(id) => {
            x.set("vessels", id, &name.map(|n| ("name", json!(n))).into_iter().collect::<Vec<_>>())?;
            id
        }
        None => x.insert("vessels", &[("name", json!(name))])?,
    };
    put_seats(x, id, &seats)?;
    sync_names(x)?;
    Ok(json!({ "ok": true, "id": id, "rev": x.rev("vessels", id)? }))
}

pub fn delete(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    let book = Book::load(x)?;
    if let Some(answer) = x.stale("vessels", id, &args["rev"], || Ok(row(&book, id)))? {
        return Ok(answer);
    }
    if book.stints.iter().any(|s| s.vessel_id == Some(id) && !s.is("done")) {
        return Err(user("bad.vessel_used"));
    }
    remove(x, &book, id)?;
    Ok(json!({ "ok": true }))
}

/// The past keeps the ship's name.
pub fn remove(x: &Cx, book: &Book, id: i64) -> Out<()> {
    for s in book.stints.iter().filter(|s| s.vessel_id == Some(id)) {
        x.set("stints", s.id, &[("vessel_id", Value::Null)])?;
    }
    x.delete("vessels", id)
}
