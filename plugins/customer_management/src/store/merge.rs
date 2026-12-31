//! Two records become one. This cannot be undone.
use super::rows::{Row, address_key, live};
use super::{Res, Work, act_change, id_of, links, records};
use crate::fields::{self, Edit};
use plugin_kit::db;
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Value, json};

pub fn merge(w: &Work, a: &Value) -> Res<Value> {
    let (keep, drop) = (live(w.cx, w.c, id_of(a, "keep")?)?, live(w.cx, w.c, id_of(a, "drop")?)?);
    if keep.id == drop.id || keep.kind != drop.kind || keep.kind == "deal" {
        return Err(user("error.merge_kind").into());
    }
    if keep.sample != drop.sample {
        return Err(user("error.merge_sample").into());
    }
    values(w, &keep, &drop, &a["take"])?;
    addresses(w, &keep, &drop, address_key(keep.kind).is_some_and(|k| a["take"][k] == "drop"))?;
    ties(w, keep.id, drop.id)?;
    rest(w, keep.id, drop.id)?;
    w.c.execute("UPDATE records SET created_at = min(created_at, ?2) WHERE id = ?1", (keep.id, drop.created_at))?;
    w.c.execute("UPDATE records SET merged_into = ?2, deleted_at = ?3 WHERE id = ?1", (drop.id, keep.id, w.cx.now))?;
    act_change::auto_line(w, keep.id, &json!({ "what": "merged", "from": null, "to": null, "name": drop.name }))?;
    Ok(json!({ "id": keep.id }))
}

/// The chosen side wins, unless it has nothing there.
fn values(w: &Work, keep: &Row, drop: &Row, take: &Value) -> Out<()> {
    let address = address_key(keep.kind);
    for f in fields::of(keep.kind).iter().filter(|f| f.edit != Edit::No && Some(f.key) != address) {
        let (own, other) = (&keep.v[f.key], &drop.v[f.key]);
        if !other.is_null() && (own.is_null() || take[f.key] == "drop") {
            records::put(w, keep.id, f.key, own, other, w.cx.how)?;
        }
    }
    Ok(())
}

fn addresses(w: &Work, keep: &Row, drop: &Row, main_of_drop: bool) -> Out<()> {
    let main = |r: &Row| r.addresses.iter().find(|a| a.1).map(|a| a.0.clone());
    let (own, other) = (main(keep), main(drop));
    let chosen = if main_of_drop { other.or(own.clone()) } else { own.clone().or(other) };
    w.c.execute("UPDATE addresses SET record = ?1 WHERE record = ?2", (keep.id, drop.id))?;
    w.c.execute("UPDATE addresses SET main = (value IS ?2) WHERE record = ?1", (keep.id, &chosen))?;
    if let Some(key) = address_key(keep.kind).filter(|_| own != chosen) {
        w.history(keep.id, key, &json!(own), &json!(chosen), w.cx.how)?;
    }
    Ok(())
}

fn ties(w: &Work, keep: i64, drop: i64) -> Out<()> {
    let others: Vec<i64> = db::all(w.c, "SELECT other FROM links WHERE record = ?1 ORDER BY main DESC, at", [drop], |r| r.get(0))?;
    // What only the dropped one had comes over without its mark; a primary is settled after.
    for sql in [
        "INSERT OR IGNORE INTO links (record, other, main, at, batch) SELECT ?1, other, 0, at, batch FROM links WHERE record = ?2",
        "INSERT OR IGNORE INTO links (record, other, main, at, batch) SELECT record, ?1, main, at, batch FROM links WHERE other = ?2",
        "UPDATE links SET main = 1 WHERE other = ?1 AND record IN (SELECT record FROM links WHERE other = ?2 AND main = 1)",
    ] {
        w.c.execute(sql, (keep, drop))?;
    }
    w.c.execute("DELETE FROM links WHERE record = ?1 OR other = ?1", [drop])?;
    others.into_iter().chain([keep]).try_for_each(|id| links::settle_main(w, id))
}

fn rest(w: &Work, keep: i64, drop: i64) -> Out<()> {
    for sql in [
        "UPDATE activity_links SET pinned = 0 WHERE record = ?2 AND EXISTS (SELECT 1 FROM activity_links WHERE record = ?1 AND pinned = 1)",
        "INSERT INTO activity_links (activity, record, person, pinned) SELECT activity, ?1, person, pinned FROM activity_links WHERE record = ?2
           ON CONFLICT (activity, record) DO UPDATE SET person = max(person, excluded.person), pinned = max(pinned, excluded.pinned)",
        "DELETE FROM activity_links WHERE record = ?2 AND ?1 = ?1",
        "UPDATE files SET record = ?1 WHERE record = ?2",
        "INSERT OR IGNORE INTO sources (record, plugin, row_id) SELECT ?1, plugin, row_id FROM sources WHERE record = ?2",
        "INSERT OR IGNORE INTO not_same (a, b) SELECT min(?1, iif(a = ?2, b, a)), max(?1, iif(a = ?2, b, a)) FROM not_same WHERE ?2 IN (a, b) AND ?1 NOT IN (a, b)",
        "DELETE FROM not_same WHERE ?2 IN (a, b) AND ?1 = ?1",
        "DELETE FROM sources WHERE record = ?2 AND ?1 = ?1",
    ] {
        w.c.execute(sql, (keep, drop))?;
    }
    Ok(())
}

pub fn not_same(w: &Work, a: &Value) -> Res<Value> {
    let (x, y) = (live(w.cx, w.c, id_of(a, "a")?)?.id, live(w.cx, w.c, id_of(a, "b")?)?.id);
    w.c.execute("INSERT OR IGNORE INTO not_same (a, b) VALUES (?1, ?2)", (x.min(y), x.max(y)))?;
    Ok(json!({}))
}
