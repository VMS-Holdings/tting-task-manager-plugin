//! What to look after today: the first screen, the search over everything, notices, and the days other plugins may show.
use crate::app::Cx;
use crate::history::change_ref;
use crate::model::{self, Briefs, day, id, like, lot_name, plus, rows};
use crate::{changes, lots, out};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, rusqlite};

const SOON_DAYS: i64 = 7;
const MOST_DATES: usize = 500;

/// The person's name on approvals.
pub fn my_name(cx: &Cx) -> Out<String> {
    let kept = db::setting(cx.c, "me")?;
    Ok(kept.as_str().filter(|n| !n.is_empty()).map_or_else(|| cx.t("common.me", &[]), String::from))
}

fn notify(cx: &Cx) -> Out<bool> {
    Ok(db::setting(cx.c, "notify")?.as_bool().unwrap_or(true))
}

pub fn prefs(cx: &Cx, a: &Value) -> Rpc {
    if a["me"].is_string() {
        let name: String = s(a, "me").chars().take(120).collect();
        db::put_setting(cx.c, "me", &json!(name))?;
    }
    if a["notify"].is_boolean() {
        db::put_setting(cx.c, "notify", &a["notify"])?;
    }
    Ok(json!({ "me": db::setting(cx.c, "me")?.as_str().unwrap_or_default(), "notify": notify(cx)? }))
}

/// Versions that begin or end within a week, and those that would when an open change is approved.
fn soon(cx: &Cx) -> Out<Vec<Value>> {
    let briefs = Briefs::new(cx);
    let until = plus(&cx.today, SOON_DAYS);
    let before = "(SELECT p.rev FROM releases p WHERE p.item = r.item AND p.id < r.id AND p.replaced = 0 ORDER BY p.id DESC LIMIT 1)";
    let sql = format!(
        "SELECT r.starts, r.item, {before}, r.rev, r.change, 'start' FROM releases r WHERE r.replaced = 0 AND r.starts BETWEEN ?1 AND ?2
         UNION ALL SELECT r.ends, r.item, {before}, r.rev, r.change, 'end' FROM releases r WHERE r.replaced = 0 AND r.ends BETWEEN ?1 AND ?2 AND {before} IS NOT NULL
         UNION ALL SELECT c.starts, l.item, l.was_rev, l.next_rev, c.id, 'open' FROM changes c JOIN change_lines l ON l.change = c.id AND l.auto = 0
           WHERE c.state = 'open' AND c.result = 'none' AND c.kind <> 'dco' AND c.starts BETWEEN ?1 AND ?2 ORDER BY 1, 6 DESC, 2 LIMIT 50"
    );
    type Row = (String, i64, Option<String>, String, Option<i64>, String);
    let found: Vec<Row> = db::all(cx.c, &sql, (&cx.today, until), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?;
    let one = |(day, item, from, rev, change, kind): Row| {
        Ok(json!({ "day": day, "item": briefs.get(item)?, "from_rev": from.unwrap_or_default(), "rev": rev, "change": change_ref(cx, change)?, "kind": kind }))
    };
    found.into_iter().map(one).collect()
}

fn recent(cx: &Cx) -> Out<Vec<Value>> {
    let sql = "SELECT at, by, what, name, number, change, item, lot, delivery FROM log WHERE what NOT IN ('change_edit', 'vote_yes', 'vote_no') ORDER BY at DESC, id DESC LIMIT 8";
    Ok(db::all(cx.c, sql, [], |r| {
        let of = |i: usize| r.get::<_, Option<i64>>(i);
        let (screen, id) = match (of(5)?, of(8)?, of(7)?, of(6)?) {
            (Some(id), ..) => ("change", id),
            (_, Some(id), ..) => ("deliveries", id),
            (_, _, Some(id), _) => ("lot", id),
            (.., id) => ("item", id.unwrap_or(0)),
        };
        Ok(json!({ "at": r.get::<_, i64>(0)?, "by": r.get::<_, String>(1)?, "what": r.get::<_, String>(2)?, "name": r.get::<_, String>(3)?,
            "number": r.get::<_, String>(4)?, "ref": { "screen": screen, "id": id } }))
    })?)
}

pub fn state(cx: &Cx) -> Rpc {
    let old = lots::warned(cx)?;
    let pairs = out::pressing(cx)?;
    let open = model::ids(cx, "SELECT id FROM changes WHERE state = 'open' AND result = 'none' ORDER BY id DESC", &[])?;
    let approvals = open.into_iter().map(|id| changes::row(cx, id)).collect::<Out<Vec<_>>>()?;
    let ready = out::list(cx, &json!({ "state": "ready" }))?["rows"].take();
    let n = |table: &str| db::count(cx.c, &format!("SELECT count(*) FROM {table}"), []);
    let todo = old.len() + pairs.len() + approvals.len() + rows(&json!({ "r": ready }), "r").len();
    let sample = db::count(cx.c, "SELECT (SELECT count(*) FROM items WHERE sample = 1) + (SELECT count(*) FROM suppliers WHERE sample = 1)", [])? > 0;
    Ok(json!({
        "rev": db::rev(cx.c)?, "today": cx.today, "sample": sample, "me": db::setting(cx.c, "me")?.as_str().unwrap_or_default(), "notify": notify(cx)?,
        "counts": { "items": n("items")?, "changes": n("changes")?, "lots": n("lots")?, "suppliers": n("suppliers")?, "todo": todo, "open_changes": approvals.len() },
        "next_lot": lot_name(model::next_lot(cx)?),
        "home": { "lots": old, "pairs": pairs, "approvals": approvals, "ready": ready, "soon": soon(cx)?, "recent": recent(cx)? }
    }))
}

pub fn search(cx: &Cx, a: &Value) -> Rpc {
    let q = s(a, "q");
    if q.is_empty() {
        return Ok(json!({ "items": [], "changes": [], "lots": [], "suppliers": [] }));
    }
    let word = like(&q);
    let any = |columns: &[&str]| columns.iter().map(|c| format!("{c} LIKE ?1 ESCAPE '\\'")).collect::<Vec<_>>().join(" OR ");
    let items = format!("SELECT id FROM items WHERE {} ORDER BY number LIMIT 8", any(&["number", "ext", "name", "labels"]));
    let items = Briefs::new(cx).all(&model::ids(cx, &items, &[word.clone().into()])?)?;
    let sql = format!("SELECT id, number, name, state FROM changes WHERE {} ORDER BY id DESC LIMIT 5", any(&["number", "name"]));
    let changes = db::all(cx.c, &sql, [&word], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "state": r.get::<_, String>(3)? }))
    })?;
    let sql = format!(
        "SELECT l.id, l.n, i.name, r.rev FROM lots l JOIN items i ON i.id = l.item JOIN releases r ON r.id = l.rel WHERE {} ORDER BY l.n DESC LIMIT 5",
        any(&["printf('LOT-%05d', l.n)", "i.name", "i.number", "l.labels"])
    );
    let lots = db::all(cx.c, &sql, [&word], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": lot_name(r.get(1)?), "name": r.get::<_, String>(2)?, "rev": r.get::<_, String>(3)? }))
    })?;
    let sql = format!("SELECT id, name FROM suppliers WHERE {} ORDER BY ended, id LIMIT 5", any(&["name", "person", "mail"]));
    let suppliers = db::all(cx.c, &sql, [&word], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)? })))?;
    Ok(json!({ "items": items, "changes": changes, "lots": lots, "suppliers": suppliers }))
}

/// `share.dates`: days other plugins may show, without samples and without names of suppliers or drawings.
pub fn dates(cx: &Cx, a: &Value) -> Rpc {
    let bound = |k: &str| Some(s(a, k)).filter(|t| day(t).is_some()).ok_or(user("error.date"));
    let (from, to) = (bound("from")?, bound("to")?);
    let sql = format!(
        "SELECT * FROM (
           SELECT 'start:' || r.id, 'new_version', r.starts AS day, i.number || ' ' || r.rev AS title FROM releases r JOIN items i ON i.id = r.item
             WHERE r.replaced = 0 AND r.starts IS NOT NULL AND i.sample = 0
           UNION ALL SELECT 'end:' || r.id, 'old_version_ends', r.ends,
             i.number || ' ' || (SELECT p.rev FROM releases p WHERE p.item = r.item AND p.id < r.id AND p.replaced = 0 ORDER BY p.id DESC LIMIT 1)
             FROM releases r JOIN items i ON i.id = r.item WHERE r.replaced = 0 AND r.ends IS NOT NULL AND i.sample = 0
             AND EXISTS (SELECT 1 FROM releases p WHERE p.item = r.item AND p.id < r.id AND p.replaced = 0)
           UNION ALL SELECT 'lot:' || id, 'lot_due', due, printf('LOT-%05d', n) FROM lots WHERE state <> 'done' AND sample = 0
           UNION ALL SELECT 'reply:' || d.id, 'reply_due', d.reply_due, (SELECT i.number || ' ' || r.rev FROM delivery_lines l JOIN items i ON i.id = l.item
             JOIN releases r ON r.id = l.rel WHERE l.delivery = d.id AND {waits} ORDER BY l.id LIMIT 1) AS title
             FROM deliveries d WHERE d.reply_due IS NOT NULL AND d.sample = 0
         ) WHERE title IS NOT NULL AND day BETWEEN ?1 AND ?2 ORDER BY day, 1 LIMIT {}",
        MOST_DATES + 1,
        waits = out::WAITS
    );
    let mut all: Vec<Value> = db::all(cx.c, &sql, (from, to), |r| {
        Ok(json!({ "id": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?, "date": r.get::<_, String>(2)?, "title": r.get::<_, String>(3)? }))
    })?;
    let more = all.len() > MOST_DATES;
    all.truncate(MOST_DATES);
    Ok(json!({ "dates": all, "more": more }))
}

// ---------- notices ----------
/// One thing to tell: what it is, so that it is told once, and its text.
struct News {
    key: String,
    text: &'static str,
    vars: Value,
}

fn news(cx: &Cx) -> Out<Vec<News>> {
    let sql = "SELECT r.id, i.name, r.rev FROM releases r JOIN items i ON i.id = r.item WHERE r.replaced = 0 AND r.starts = ?1 AND i.sample = 0";
    let mut out: Vec<News> = db::all(cx.c, sql, [&cx.today], |r| {
        let vars = json!({ "name": r.get::<_, String>(1)?, "rev": r.get::<_, String>(2)? });
        Ok(News { key: format!("start:{}", r.get::<_, i64>(0)?), text: "notice.start", vars })
    })?;
    for l in lots::warned(cx)?.iter().filter(|l| l["warn"]["level"] == "red" && l["sample"] == false) {
        let key = format!("lot:{}:{}:{}", s(l, "number"), id(&l["warn"]["item"], "id").unwrap_or(0), s(&l["warn"], "rev"));
        out.push(News { key, text: "notice.lot_old", vars: json!({ "lot": l["number"] }) });
    }
    let sent = out::list(cx, &json!({ "state": "sent" }))?;
    for d in rows(&sent, "rows").iter().filter(|d| d["late"] == true && d["sample"] == false) {
        out.push(News { key: format!("late:{}:{}", d["id"], s(d, "reply_due")), text: "notice.reply_late", vars: json!({ "name": d["supplier"]["name"] }) });
    }
    let told = |key: &str| db::count(cx.c, "SELECT count(*) FROM notified WHERE key = ?1", [key]);
    let mut fresh = vec![];
    for n in out {
        if told(&n.key)? == 0 {
            fresh.push(n);
        }
    }
    Ok(fresh)
}

/// What to tell now, as a text and its words. At most once a day, several things as one, nothing twice.
pub fn take_notice(cx: &Cx) -> Out<Option<(&'static str, Value)>> {
    if !notify(cx)? || db::setting(cx.c, "noticed")? == cx.today.as_str() {
        return Ok(None);
    }
    let mut all = news(cx)?;
    for n in &all {
        cx.c.execute("INSERT OR IGNORE INTO notified (key) VALUES (?1)", rusqlite::params![n.key])?;
    }
    if !all.is_empty() {
        db::put_setting(cx.c, "noticed", &json!(cx.today))?;
    }
    Ok(match all.len() {
        0 => None,
        1 => all.pop().map(|n| (n.text, n.vars)),
        n => Some(("notice.many", json!({ "n": n }))),
    })
}

/// Runs every minute. It looks first without holding the storage, since there is hardly ever something to write.
pub fn notices(app: &App) -> Out<()> {
    let c = app.db()?;
    let cx = Cx::new(app, &c, "me");
    if !notify(&cx)? || db::setting(&c, "noticed")? == cx.today.as_str() || news(&cx)?.is_empty() {
        return Ok(());
    }
    let mut told = None;
    app.write(|c| {
        told = take_notice(&Cx::new(app, c, "me"))?;
        Ok(Value::Null)
    })?;
    if let Some((key, vars)) = told {
        app.host.notify(key, vars);
    }
    Ok(())
}
