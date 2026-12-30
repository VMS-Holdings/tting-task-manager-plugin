//! Which records belong together, the primary company, and how far a relation has come.
use super::rows::{Row, live};
use super::stages::stages;
use super::work::Table::Links;
use super::{How, Res, Work, act_change, addresses, check, id_of, ids_of, records, settings, stop};
use crate::fields::LIFECYCLE;
use plugin_kit::db;
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Value, json};

/// Both sides keep the link. Nothing changes when they are linked already.
pub fn tie(w: &Work, x: (i64, &str), y: (i64, &str)) -> Res<()> {
    if x.1 == y.1 {
        return Err(user("error.same_kind").into());
    }
    for ((a, a_kind), (b, b_kind)) in [(x, y), (y, x)] {
        if db::count(w.c, "SELECT count(*) FROM links WHERE record = ?1 AND other = ?2", (a, b))? > 0 {
            return Ok(());
        }
        let main =
            b_kind == "company" && a_kind != "company" && db::count(w.c, "SELECT count(*) FROM links WHERE record = ?1 AND main = 1", [a])? == 0;
        // Later than every other link of the record, so that the order they were made in stays known.
        let at = w.cx.now.max(db::count(w.c, "SELECT coalesce(max(at), 0) + 1 FROM links WHERE record = ?1", [a])?);
        w.touch((Links, a, b))?;
        w.c.prepare_cached("INSERT INTO links (record, other, main, at, batch) VALUES (?1, ?2, ?3, ?4, ?5)")?.execute((a, b, main, at, &w.batch))?;
    }
    Ok(())
}

fn untie(w: &Work, a: i64, b: i64) -> Out<()> {
    for (x, y) in [(a, b), (b, a)] {
        w.touch((Links, x, y))?;
        w.c.execute("DELETE FROM links WHERE record = ?1 AND other = ?2", (x, y))?;
    }
    settle_main(w, a)?;
    settle_main(w, b)
}

/// A record with companies has exactly one primary: without one, the company linked first.
pub fn settle_main(w: &Work, id: i64) -> Out<()> {
    let sql = "SELECT l.other, l.main FROM links l JOIN records r ON r.id = l.other JOIN records o ON o.id = l.record
        WHERE l.record = ?1 AND r.kind = 'company' AND o.kind <> 'company' ORDER BY l.main DESC, l.at, l.other";
    let companies: Vec<(i64, bool)> = db::all(w.c, sql, [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    for (i, (company, main)) in companies.into_iter().enumerate() {
        if main != (i == 0) {
            set_flag(w, id, company, i == 0)?;
        }
    }
    Ok(())
}

fn set_flag(w: &Work, id: i64, company: i64, main: bool) -> Out<()> {
    w.touch((Links, id, company))?;
    w.c.execute("UPDATE links SET main = ?3 WHERE record = ?1 AND other = ?2", (id, company, main))?;
    Ok(())
}

pub fn link(w: &Work, a: &Value) -> Res<Value> {
    let x = live(w.cx, w.c, id_of(a, "a")?)?;
    for id in ids_of(&a["b"]) {
        if a["on"] == false {
            untie(w, x.id, id)?;
            continue;
        }
        let y = live(w.cx, w.c, id)?;
        tie(w, (x.id, x.kind), (y.id, y.kind))?;
        for deal in [&x, &y].into_iter().filter(|r| r.kind == "deal") {
            advance(w, deal.id)?;
        }
    }
    Ok(json!({ "batch": w.batch }))
}

pub fn main(w: &Work, a: &Value) -> Res<Value> {
    let r = live(w.cx, w.c, id_of(a, "id")?)?;
    let company = id_of(a, "company")?;
    make_main(w, &r, company)?;
    Ok(json!({ "batch": w.batch }))
}

pub fn make_main(w: &Work, r: &Row, company: i64) -> Res<()> {
    let sql = "SELECT count(*) FROM links l JOIN records c ON c.id = l.other WHERE l.record = ?1 AND l.other = ?2 AND c.kind = 'company'";
    if r.kind == "company" || db::count(w.c, sql, (r.id, company))? == 0 {
        return stop(json!({ "gone": "purged" }));
    }
    let old = db::one(w.c, "SELECT other FROM links WHERE record = ?1 AND main = 1", [r.id], |r| r.get(0))?;
    old.map(|o| set_flag(w, r.id, o, false)).transpose()?;
    Ok(set_flag(w, r.id, company, true)?)
}

/// Links a contact without a company to the one that has the domain of its main email. The sample keeps to itself.
pub fn by_domain(w: &Work, contact: i64) -> Res<()> {
    if !settings::auto_link(w.c)? {
        return Ok(());
    }
    let sql = "SELECT a.value, r.sample FROM addresses a JOIN records r ON r.id = a.record WHERE a.record = ?1 AND a.main = 1 AND r.kind = 'contact'
        AND NOT EXISTS (SELECT 1 FROM links l JOIN records c ON c.id = l.other WHERE l.record = r.id AND c.kind = 'company')";
    let Some((email, sample)) = db::one(w.c, sql, [contact], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))? else { return Ok(()) };
    let domain = email.rsplit('@').next().unwrap_or_default();
    if check::is_open_mail(domain) {
        return Ok(());
    }
    let Some(found) = addresses::taken(w, domain, None)?.filter(|d| d["trashed"] == false && d["kind"] == "company") else { return Ok(()) };
    let company = id_of(&found, "id")?;
    let same = db::count(w.c, "SELECT count(*) FROM records WHERE id = ?1 AND sample = ?2", (company, sample))? > 0;
    if same { tie(w, (contact, "contact"), (company, "company")) } else { Ok(()) }
}

/// Moves the contacts and companies of a deal forward, never back: to an opportunity, and to a customer when it is won.
pub fn advance(w: &Work, deal: i64) -> Res<()> {
    let stage = db::one(w.c, "SELECT stage FROM records WHERE id = ?1", [deal], |r| r.get::<_, i64>(0))?;
    let to = match stages(w.c)?.iter().find(|s| Some(s.id) == stage).map(|s| s.kind.as_str()) {
        Some("won") => "customer",
        Some("open") => "opportunity",
        _ => return Ok(()),
    };
    let sql =
        "SELECT r.id, r.lifecycle FROM links l JOIN records r ON r.id = l.other WHERE l.record = ?1 AND r.deleted_at IS NULL AND r.kind <> 'deal'";
    let place = |l: Option<&str>| l.and_then(|l| LIFECYCLE.iter().position(|x| *x == l));
    for (id, now) in db::all(w.c, sql, [deal], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?)))? {
        if place(now.as_deref()) < place(Some(to)) {
            records::put(w, id, "lifecycle", &json!(now), &json!(to), How::Auto)?;
            act_change::auto_line(w, id, &json!({ "what": "lifecycle", "from": now, "to": to, "name": null }))?;
        }
    }
    Ok(())
}
