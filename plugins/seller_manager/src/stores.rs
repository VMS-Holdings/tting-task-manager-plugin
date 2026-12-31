//! The connected stores. The keys stay with the app (`host.secret`); this file's table holds the rest.
use crate::app::App;
use crate::db;
use crate::market::{Keys, Seen, Shop, Trouble, Why};
use crate::reg::Seller;
use crate::rpc::{Bad, Out, Rpc, s, user};
use chrono::{Days, Local, NaiveDate, Utc};
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};

const NAME_MAX: usize = 40;
/// Coupang ends a key this many days after it was issued.
const COUPANG_KEY_DAYS: u64 = 180;
/// Days left at which the seller is told, each once.
const TELL_AT: [i64; 2] = [14, 3];
const STALE_OPEN: i64 = 10 * 60;
const STALE_QUIET: i64 = 6 * 60 * 60;
/// How soon to ask again when the marketplace could not be reached.
const RETRY: i64 = 15 * 60;

pub struct Store {
    pub id: i64,
    pub market: String,
    account: String,
    pub name: String,
    pub places: Value,
    pub state: String,
    words: String,
    key_ends: Option<NaiveDate>,
    turn: i64,
    told: Option<i64>,
    checked_at: i64,
}

impl Store {
    fn of(r: &Row<'_>) -> rusqlite::Result<Store> {
        Ok(Store {
            id: r.get("id")?,
            market: r.get("market")?,
            account: r.get("account")?,
            name: r.get("name")?,
            places: serde_json::from_str(&r.get::<_, String>("places")?).unwrap_or_default(),
            state: r.get("state")?,
            words: r.get("words")?,
            key_ends: r.get::<_, Option<String>>("key_ends")?.and_then(|d| d.parse().ok()),
            turn: r.get("turn")?,
            told: r.get("told")?,
            checked_at: r.get("checked_at")?,
        })
    }

    fn days_left(&self) -> Option<i64> {
        self.key_ends.map(|d| (d - Local::now().date_naive()).num_days())
    }

    fn json(&self) -> Value {
        json!({
            "id": self.id, "market": self.market, "account": self.account, "name": self.name, "places": self.places,
            "state": self.state, "words": self.words, "key_ends": self.key_ends.map(|d| d.to_string()), "days_left": self.days_left(),
            "ending": self.days_left().is_some_and(|d| d <= TELL_AT[0]), "checked_at": self.checked_at,
        })
    }
}

pub fn all(c: &Connection) -> rusqlite::Result<Vec<Store>> {
    db::all(c, "SELECT * FROM stores ORDER BY id", [], Store::of)
}

pub fn one(c: &Connection, id: i64) -> Out<Store> {
    db::all(c, "SELECT * FROM stores WHERE id = ?1", [id], Store::of)?.pop().ok_or_else(|| user("error.gone"))
}

pub fn list(app: &App) -> Out<Vec<Value>> {
    Ok(all(&app.db()?)?.iter().map(Store::json).collect())
}

fn secret_key(id: i64) -> String {
    format!("store.{id}.keys")
}

fn typed(args: &Value) -> Out<Keys> {
    Keys::read(&s(args, "market"), &args["keys"]).ok_or_else(|| user("error.need_keys"))
}

/// The day a Coupang key ends, from the day it was issued.
fn ends(keys: &Keys, args: &Value) -> Out<Option<String>> {
    if !matches!(keys, Keys::Coupang { .. }) {
        return Ok(None);
    }
    let today = Local::now().date_naive();
    let issued = match s(args, "issued") {
        d if d.is_empty() => today,
        d => d.parse().map_err(|_| user("error.issued"))?,
    };
    if issued > today || (today - issued).num_days() >= COUPANG_KEY_DAYS as i64 {
        return Err(user("error.issued"));
    }
    Ok(issued.checked_add_days(Days::new(COUPANG_KEY_DAYS)).map(|d| d.to_string()))
}

/// Two stores of one marketplace never share a name. `own`: the store being named again.
fn name_of(c: &Connection, own: i64, args: &Value, seen: &Seen, market: &str) -> Out<String> {
    let said = [Some(s(args, "name")), seen.name.clone()].into_iter().flatten().find(|n| !n.is_empty());
    let name = said.unwrap_or_else(|| if market == "naver" { "Naver Smart Store" } else { "Coupang" }.into());
    let name: String = name.chars().take(NAME_MAX).collect();
    let used = db::all(c, "SELECT name FROM stores WHERE market = ?1 AND id <> ?2", params![market, own], |r| r.get::<_, String>(0))?;
    let numbered = (2..).map(|n| format!("{name} {n}"));
    Ok(std::iter::once(name.clone()).chain(numbered).find(|n| !used.contains(n)).unwrap_or(name))
}

fn failed(t: &Trouble) -> Rpc {
    Ok(json!({ "ok": false, "trouble": t.json() }))
}

fn places_text(seen: &Seen) -> String {
    seen.places.as_ref().map_or_else(|| "{}".into(), |p| p.json().to_string())
}

/// Asks the marketplace first: keys that do not work are not kept.
pub fn connect(app: &App, args: &Value) -> Rpc {
    let keys = typed(args)?;
    let ends = ends(&keys, args)?;
    let known: i64 = app.db()?.query_row("SELECT count(*) FROM stores WHERE market = ?1 AND account = ?2", [keys.market(), keys.account()], |r| r.get(0))?;
    if known > 0 {
        return Err(user("error.already"));
    }
    let seen = match keys.look(app.http.as_ref()) {
        Ok(seen) => seen,
        Err(t) => return failed(&t),
    };
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let before: Option<(i64, i64)> = db::one(&tx, "DELETE FROM left_stores WHERE market = ?1 AND account = ?2 RETURNING id, turn", [keys.market(), keys.account()], |r| Ok((r.get(0)?, r.get(1)?)))?;
    tx.execute(
        "INSERT INTO stores (id, turn, market, account, name, places, key_ends, checked_at) VALUES (?7, ?8, ?1, ?2, ?3, ?4, ?5, ?6)",
        params![keys.market(), keys.account(), name_of(&tx, 0, args, &seen, keys.market())?, places_text(&seen), ends, Utc::now().timestamp(), before.map(|b| b.0), before.map_or(1, |b| b.1 + 1)],
    )?;
    let id = tx.last_insert_rowid();
    if keys.market() == "naver" {
        crate::sell::profit::come(&tx, id)?;
    }
    let wing_id = s(args, "wing_id");
    if keys.market() == "coupang" && !wing_id.is_empty() {
        let mut seller = Seller::load(&tx)?;
        seller.wing_ids.insert(id.to_string(), wing_id);
        db::put_setting(&tx, "seller", &json!(seller).to_string())?;
    }
    app.host.set_secret(&secret_key(id), Some(&keys.json().to_string()))?;
    if let Err(e) = tx.commit() {
        let _ = app.host.set_secret(&secret_key(id), None);
        return Err(e.into());
    }
    Ok(json!({ "ok": true, "id": id }))
}

/// New keys for a store that is already here.
pub fn rekey(app: &App, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or_default();
    let store = one(&app.db()?, id)?;
    let mut args = args.clone();
    args["market"] = json!(store.market);
    let keys = typed(&args)?;
    let ends = ends(&keys, &args)?;
    let seen = match keys.look(app.http.as_ref()) {
        Ok(seen) => seen,
        Err(t) => return failed(&t),
    };
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let changed = tx.execute(
        "UPDATE stores SET account = ?2, name = ?3, places = CASE WHEN ?4 = '{}' AND account = ?2 THEN places ELSE ?4 END, key_ends = ?5, checked_at = ?6, state = 'ok', words = '', told = NULL, turn = turn + 1 WHERE id = ?1",
        params![id, keys.account(), name_of(&tx, id, &args, &seen, keys.market())?, places_text(&seen), ends, Utc::now().timestamp()],
    )?;
    if changed == 0 {
        return Err(user("error.gone"));
    }
    // The keys before may have been another seller's, who has none of these products.
    tx.execute("UPDATE listings SET there = '', checked_at = 0 WHERE store_id = ?1 AND there = 'gone'", [id])?;
    app.host.set_secret(&secret_key(id), Some(&keys.json().to_string()))?;
    tx.commit()?;
    Ok(json!({ "ok": true, "id": id }))
}

/// A connected store, ready to be asked.
pub fn open(app: &App, id: i64) -> Result<(Store, Shop<'_>), Bad> {
    let store = one(&app.db()?, id)?;
    let kept = app.host.secret(&secret_key(id))?.and_then(|t| serde_json::from_str(&t).ok());
    let keys = kept.and_then(|v: Value| Keys::read(&store.market, &v)).ok_or_else(|| Trouble::new(Why::Key, ""))?;
    let shop = keys.open(app.http.as_ref())?;
    Ok((store, shop))
}

struct Checked {
    trouble: Option<Trouble>,
    /// This answer is what the store now says, not one that came too late.
    kept: bool,
}

/// Asks the marketplace whether the kept keys still work.
fn verify(app: &App, id: i64) -> Out<Checked> {
    // `turn`: of several answers about a store, only the one asked for last counts.
    let store = db::all(&app.db()?, "UPDATE stores SET turn = turn + 1 WHERE id = ?1 RETURNING *", [id], Store::of)?.pop().ok_or_else(|| user("error.gone"))?;
    let kept = app.host.secret(&secret_key(id))?.and_then(|t| serde_json::from_str(&t).ok());
    let keys = kept.and_then(|v: Value| Keys::read(&store.market, &v));
    let answer = keys.map_or_else(|| Err(Trouble::new(Why::Key, "")), |k| k.look(app.http.as_ref()));
    let now = Utc::now().timestamp();
    let (state, words, at) = match &answer {
        Ok(_) => ("ok", "", now),
        Err(t) if t.why.lasts() => (t.why.code(), t.words.as_str(), now),
        Err(_) => (store.state.as_str(), store.words.as_str(), now - STALE_QUIET + RETRY),
    };
    let places = answer.as_ref().map_or_else(|_| "{}".into(), places_text);
    let changed = app.db()?.execute(
        "UPDATE stores SET state = ?3, words = ?4, checked_at = ?5, places = CASE WHEN ?6 = '{}' THEN places ELSE ?6 END WHERE id = ?1 AND turn = ?2",
        params![id, store.turn, state, words, at, places],
    )?;
    Ok(Checked { trouble: answer.err(), kept: changed > 0 })
}

pub fn check(app: &App, args: &Value) -> Rpc {
    match verify(app, args["id"].as_i64().unwrap_or_default())?.trouble {
        None => Ok(json!({ "ok": true })),
        Some(t) => failed(&t),
    }
}

/// Checks the stores nobody looked at for a while. `quiet`: no screen is open, so what changed is told as a notice.
pub fn refresh(app: &App, quiet: bool) -> Rpc {
    let Some(_busy) = app.refreshing() else { return Ok(json!({ "checked": 0 })) };
    let old = Utc::now().timestamp() - if quiet { STALE_QUIET } else { STALE_OPEN };
    let ids: Vec<i64> = all(&app.db()?)?.iter().map(|s| s.id).collect();
    let mut checked = 0;
    for id in ids {
        // The seller may have disconnected it or put in new keys while the ones before it were asked.
        let Ok(store) = one(&app.db()?, id) else { continue };
        if store.checked_at <= old {
            checked += 1;
            let broke = verify(app, id).is_ok_and(|c| c.kept && c.trouble.is_some_and(|t| t.why.lasts()));
            if quiet && broke && store.state == "ok" {
                app.host.notify("notice.broken", json!({ "name": store.name }));
            }
        }
        if quiet {
            tell_ending(app, id)?;
        }
    }
    Ok(json!({ "checked": checked }))
}

fn tell_ending(app: &App, id: i64) -> Out<()> {
    let c = app.db()?;
    let Ok(store) = one(&c, id) else { return Ok(()) };
    let Some(left) = store.days_left() else { return Ok(()) };
    let Some(step) = TELL_AT.into_iter().filter(|at| left <= *at).min() else { return Ok(()) };
    if store.told.is_some_and(|told| told <= step) {
        return Ok(());
    }
    if c.execute("UPDATE stores SET told = ?2 WHERE id = ?1 AND turn = ?3", [id, step, store.turn])? > 0 {
        app.host.notify(if left < 0 { "notice.ended" } else { "notice.ending" }, json!({ "name": store.name, "n": left }));
    }
    Ok(())
}

pub fn remove(app: &App, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or_default();
    let mut c = app.db()?;
    let tx = c.transaction()?;
    crate::sell::profit::leave(&tx, id)?;
    tx.execute("INSERT OR REPLACE INTO left_stores (market, account, id, turn, name) SELECT market, account, id, turn, name FROM stores WHERE id = ?1", [id])?;
    tx.execute("DELETE FROM stores WHERE id = ?1", [id])?;
    app.host.set_secret(&secret_key(id), None)?;
    tx.commit()?;
    Ok(Value::Null)
}
