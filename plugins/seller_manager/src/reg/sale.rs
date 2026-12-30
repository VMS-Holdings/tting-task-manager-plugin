//! Whether a product is selling at its store: what the store says of it, and stopping or starting it from here.
use super::send::{DELETED, Listing, begin, end, listing};
use crate::app::App;
use crate::market::coupang::Coupang;
use crate::market::naver::Naver;
use crate::market::{Shop, Trouble, Why, text};
use crate::rpc::{Bad, Out, Rpc, n, told, user};
use crate::{db, stores};
use chrono::Utc;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::thread::sleep;
use std::time::Duration;

const CUT_OFF: i64 = 15 * 60;
const LOOK_WAITING: i64 = 10 * 60;
const LOOK_THERE: i64 = 60 * 60;
const LOST: i64 = 24 * 60 * 60;
const QUIET_MAX: i64 = 20;
const QUIET_MIN: i64 = 5;
const LIST_MAX: i64 = 40;
const PAUSE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 1200 });
const TRIES: usize = 3;

pub fn at_naver(v: &Value) -> &'static str {
    status(&v["originProduct"]["statusType"])
}

fn status(v: &Value) -> &'static str {
    match v.as_str().unwrap_or_default() {
        "SALE" => "on",
        "SUSPENSION" => "off",
        "OUTOFSTOCK" => "out",
        "WAIT" => "soon",
        "CLOSE" => "ended",
        "PROHIBITION" => "banned",
        "DELETE" => "gone",
        _ => "",
    }
}

fn is_so(there: &str, on: bool) -> bool {
    if on { ["on", "out", "soon"].contains(&there) } else { there == "off" }
}

/// How a try to stop or start ended. `there` is empty when the store could not be read afterwards.
struct Turned {
    trouble: Option<Trouble>,
    there: &'static str,
}

fn turn_naver(naver: &Naver<'_>, no: &str, on: bool) -> Turned {
    let word = if on { "SALE" } else { "SUSPENSION" };
    let mut asked = naver.set_status(no, word);
    let mut there = "";
    for _ in 0..TRIES {
        if let Ok(mut v) = naver.origin(no) {
            there = at_naver(&v);
            if is_so(there, on) {
                return Turned { trouble: None, there };
            }
            if asked.as_ref().is_err_and(|t| on && t.why == Why::Refused) {
                v["originProduct"]["statusType"] = json!(word);
                asked = naver.update(no, &v);
            }
        }
        sleep(PAUSE);
    }
    let trouble = asked.err().or_else(|| (!there.is_empty()).then(|| Trouble::new(Why::Refused, "")));
    Turned { trouble, there }
}

/// Naver takes a new product only as one on sale, so it is stopped right after. False: it may still be on sale.
pub fn hold_naver(naver: &Naver<'_>, no: &str) -> bool {
    (0..TRIES).any(|_| turn_naver(naver, no, false).there == "off")
}

/// The items Coupang has approved: only those have a number and can be sold.
pub fn items(live: &Value) -> Vec<String> {
    live["items"].as_array().into_iter().flatten().map(|i| text(&i["vendorItemId"])).filter(|i| !i.is_empty()).collect()
}

/// Those in `stopped` that sell again are taken out of it.
pub fn at_coupang(c: &Coupang<'_>, items: &[String], stopped: &mut Vec<String>) -> Result<&'static str, Trouble> {
    let mut there = "off";
    for item in items {
        if there == "on" && stopped.is_empty() {
            break;
        }
        if there == "on" && !stopped.contains(item) {
            continue;
        }
        let (on, left) = c.stock_of(item)?;
        if on {
            stopped.retain(|i| i != item);
            there = if left > 0 || there == "on" { "on" } else { "out" };
        }
    }
    Ok(there)
}

#[derive(Default)]
struct Said {
    sure: bool,
    /// Every option would start, also ones the seller stopped at Coupang: asked first. How many.
    every: usize,
    later: bool,
}

fn turn_coupang(app: &App, c: &Coupang<'_>, l: &mut Listing, on: bool, every: bool) -> Result<Said, Bad> {
    if on && l.there == "held" {
        c.ask_approval(&l.market_no)?;
        (l.state, l.there, l.wish, l.sent_at) = ("wait".into(), String::new(), String::new(), Utc::now().timestamp());
        return Ok(Said { sure: true, ..Said::default() });
    }
    let live = c.product(&l.market_no)?;
    let all = items(&live);
    if all.is_empty() {
        return Err(user("error.not_selling").into());
    }
    let mut chosen: Vec<String> = vec![];
    if on {
        chosen.extend(l.stopped.iter().chain(&l.stopped_before).filter(|i| all.contains(i)).cloned());
        let known = !chosen.is_empty();
        if !known {
            chosen = all.clone();
        }
        if all.len() > 1 && !every && (!known || !l.stopped_before.is_empty()) {
            return Ok(Said { every: chosen.len(), ..Said::default() });
        }
        l.stopped = chosen.clone();
        l.stopped_before.clear();
    } else {
        for item in &all {
            if c.stock_of(item)?.0 {
                chosen.push(item.clone());
            }
        }
        if !chosen.is_empty() {
            if l.wish != "stop" {
                l.stopped_before.append(&mut l.stopped);
            }
            l.stopped.retain(|i| !chosen.contains(i));
            l.stopped_before.retain(|i| !chosen.contains(i));
            l.stopped.extend(chosen.iter().cloned());
        }
        l.wish = "stop".into();
        // Kept before anything stops, so that a try that is cut off is not forgotten.
        app.db()?.execute("UPDATE listings SET stopped = ?3, wish = ?4, stopped_before = ?5 WHERE product_id = ?1 AND store_id = ?2", params![l.product, l.store, json!(l.stopped).to_string(), l.wish, json!(l.stopped_before).to_string()])?;
    }
    let mut trouble = None;
    for item in &chosen {
        match c.sell_item(item, on) {
            Ok(_) if on => {
                l.stopped.retain(|i| i != item);
                l.wish.clear();
            }
            Ok(_) => {}
            Err(t) => {
                let stop = t.why != Why::Refused;
                trouble.get_or_insert(t);
                if stop {
                    break;
                }
            }
        }
    }
    let mut sure = false;
    for n in 0..TRIES {
        if let Ok(there) = at_coupang(c, &all, &mut vec![]) {
            l.there = there.into();
            sure = is_so(there, on);
        }
        if sure || trouble.is_some() {
            break;
        }
        if n + 1 < TRIES {
            sleep(PAUSE);
        }
    }
    if let Some(t) = trouble {
        return Err(t.into());
    }
    if on {
        l.stopped.clear();
        l.wish.clear();
    } else if sure {
        l.wish = "off".into();
    }
    let later = !on && live["items"].as_array().is_some_and(|i| i.len() > all.len());
    Ok(Said { sure, later, every: 0 })
}

fn turn(app: &App, l: &mut Listing, on: bool, every: bool) -> Result<Said, Bad> {
    match stores::open(app, l.store)?.1 {
        Shop::Naver(naver) => {
            let turned = turn_naver(&naver, &l.market_no, on);
            if !turned.there.is_empty() {
                l.there = turned.there.into();
            }
            if let Some(t) = turned.trouble {
                return Err(t.into());
            }
            let sure = !turned.there.is_empty();
            l.wish = if on { "" } else if sure { "off" } else { "stop" }.into();
            Ok(Said { sure, ..Said::default() })
        }
        Shop::Coupang(c) => turn_coupang(app, &c, l, on, every),
    }
}

pub fn set(app: &App, args: &Value) -> Rpc {
    let (id, store, on) = (n(args, "id"), n(args, "store"), args["on"] == true);
    if listing(&app.db()?, id, store)?.is_none_or(|l| l.market_no.is_empty() || l.there == "gone") {
        return Err(user("error.not_there"));
    }
    let (before, began) = begin(app, id, store)?;
    let mut l = before.ok_or_else(|| user("error.not_there"))?;
    let result = turn(app, &mut l, on, args["every"] == true);
    end(app, &l, began)?;
    told(result.map(|said| json!({ "ok": true, "state": l.state, "there": l.there, "sure": said.sure, "every": said.every, "later": said.later })))
}

struct Answer {
    words: String,
    whole: bool,
}

fn ask(shop: &Shop<'_>, l: &mut Listing) -> Result<Answer, Trouble> {
    let mut a = Answer { words: String::new(), whole: true };
    match shop {
        Shop::Naver(naver) => {
            l.there = match naver.origin(&l.market_no) {
                Ok(v) => at_naver(&v),
                // Two answers have to agree before a product counts as deleted.
                Err(t) if t.why == Why::Refused => naver.found(&l.market_no)?.map_or("gone", |v| status(&v["statusType"])),
                Err(t) => return Err(t),
            }
            .into();
        }
        Shop::Coupang(c) => {
            let live = c.product(&l.market_no)?;
            let status = text(&live["statusName"]);
            if status == DELETED {
                (l.state, l.there) = ("ok".into(), "gone".into());
                return Ok(a);
            }
            let items = items(&live);
            // Whether it was approved counts even when its items cannot be read.
            let mut off = [l.stopped.clone(), l.stopped_before.clone()].concat();
            let read = at_coupang(c, &items, &mut off);
            l.stopped.retain(|i| off.contains(i));
            l.stopped_before.retain(|i| off.contains(i));
            let there = match read {
                _ if items.is_empty() => String::new(),
                Ok(there) => there.into(),
                Err(_) => {
                    a.whole = false;
                    l.there.clone()
                }
            };
            match status.as_str() {
                "승인완료" | "부분승인완료" => (l.state, l.shop_no, l.there) = ("ok".into(), text(&live["productId"]), there),
                "승인반려" => {
                    (l.state, l.there) = ("bad".into(), there);
                    a.words = c.comment(&l.market_no).unwrap_or_default();
                }
                "심사중" | "승인대기중" => (l.state, l.there) = ("wait".into(), there),
                // Coupang may say so for a moment before it begins to look at a product.
                "임시저장" if l.state != "wait" || Utc::now().timestamp() - l.sent_at > LOOK_WAITING => {
                    (l.state, l.there) = ("ok".into(), if items.is_empty() { "held".into() } else { there });
                }
                _ => {}
            }
        }
    }
    Ok(a)
}

/// Finds a product whose answer was lost, and stops one that must not be sold yet. It is locked meanwhile, as a send is.
fn catch_up(app: &App, shop: &Shop<'_>, before: &Listing) -> Result<Listing, Bad> {
    let (kept, began) = begin(app, before.product, before.store)?;
    let mut l = kept.ok_or_else(|| user("error.not_there"))?;
    let result = (|| {
        let lost = l.market_no.is_empty();
        if lost {
            let p = super::one(&app.db()?, l.product)?;
            let code = p.code();
            // An older version did not keep what it sent.
            if l.sent.is_empty() {
                l.sent = super::Numbers::of(&p, if matches!(shop, Shop::Naver(_)) { "naver" } else { "coupang" });
            }
            let hit = match shop {
                Shop::Naver(naver) => naver.by_code(&code)?,
                Shop::Coupang(c) => super::send::made(c, &code)?.map(|(no, _)| (no, String::new())),
            };
            let Some((no, shop_no)) = hit else { return Ok(()) };
            (l.market_no, l.shop_no) = (no, shop_no);
            l.state = if l.wish == "hold" || matches!(shop, Shop::Naver(_)) { "ok" } else { "wait" }.into();
        }
        l.words = ask(shop, &mut l)?.words;
        if l.wish == "hold" {
            match shop {
                Shop::Naver(naver) => {
                    if is_so(&l.there, true) && hold_naver(naver, &l.market_no) {
                        l.there = "off".into();
                    }
                    if !is_so(&l.there, true) && !l.there.is_empty() {
                        l.wish = "off".into();
                    } else if lost {
                        app.host.notify("notice.selling", json!({ "name": super::one(&app.db()?, l.product)?.name }));
                    }
                }
                Shop::Coupang(_) => l.wish.clear(),
            }
        }
        Ok(())
    })();
    end(app, &l, began)?;
    result.map(|()| l)
}

fn due(c: &Connection, which: &str, p: impl rusqlite::Params) -> Out<Vec<(Listing, String)>> {
    let sql = format!(
        "SELECT l.*, p.name FROM listings l JOIN products p ON p.id = l.product_id JOIN stores s ON s.id = l.store_id
         WHERE ((l.market_no <> '' AND l.state IN ('ok', 'wait', 'bad')) OR (l.market_no = '' AND l.state = 'unsure')) AND s.state = 'ok' AND {which}"
    );
    Ok(db::all(c, &sql, p, |r| Ok((Listing::of(r)?, r.get("name")?)))?)
}

fn ask_all(app: &App, due: Vec<(Listing, String)>) -> Out<(usize, usize)> {
    let mut shops: HashMap<i64, Option<Shop<'_>>> = HashMap::new();
    let (mut changed, mut failed) = (0, 0);
    for (before, name) in due {
        let slot = shops.entry(before.store).or_insert_with(|| stores::open(app, before.store).ok().map(|s| s.1));
        let Some(shop) = slot else {
            failed += 1;
            continue;
        };
        if before.market_no.is_empty() || before.wish == "hold" {
            match catch_up(app, shop, &before) {
                Ok(l) => changed += usize::from(l.market_no != before.market_no || l.there != before.there || l.state != before.state),
                Err(Bad::Theirs(t)) => {
                    failed += 1;
                    if t.why != Why::Refused {
                        *slot = None;
                    }
                }
                Err(Bad::Ours(_)) => {}
            }
            continue;
        }
        let mut l = before.clone();
        match ask(shop, &mut l) {
            Ok(a) => {
                failed += usize::from(!a.whole);
                if l.state != before.state || l.there == "gone" {
                    l.words = a.words;
                }
            }
            Err(t) => {
                failed += 1;
                l = before.clone();
                if t.why != Why::Refused {
                    *slot = None;
                }
            }
        }
        if l.wish == "stop" && l.there == "off" {
            l.wish = "off".into();
        }
        // It sells again although it was stopped here: the seller or a newly approved option did that.
        let again = l.wish == "off" && l.there == "on";
        if again {
            l.wish.clear();
            l.stopped_before.append(&mut l.stopped);
        }
        // The seller may have sent, stopped or started it meanwhile: then this answer is old.
        let kept = app.db()?.execute(
            "UPDATE listings SET state = ?3, there = ?4, shop_no = ?5, words = ?6, checked_at = ?7, wish = ?11, stopped = ?12, stopped_before = ?13
             WHERE product_id = ?1 AND store_id = ?2 AND state = ?8 AND sent_at = ?9 AND checked_at = ?10",
            params![l.product, l.store, l.state, l.there, l.shop_no, l.words, Utc::now().timestamp(), before.state, before.sent_at, before.checked_at, l.wish, json!(l.stopped).to_string(), json!(l.stopped_before).to_string()],
        )?;
        if kept == 0 || (l.state == before.state && l.there == before.there) {
            continue;
        }
        changed += 1;
        match (before.state.as_str(), l.state.as_str()) {
            _ if again => app.host.notify("notice.selling", json!({ "name": name })),
            ("wait", "ok") if !["gone", "held"].contains(&l.there.as_str()) => app.host.tell("notice.approved", json!({ "name": name }), "info"),
            ("wait", "bad") => app.host.notify("notice.returned", json!({ "name": name })),
            _ => {}
        }
    }
    Ok((changed, failed))
}

pub fn follow(app: &App) -> Out<()> {
    let Some(_busy) = app.following() else { return Ok(()) };
    let now = Utc::now().timestamp();
    let c = app.db()?;
    c.execute("UPDATE listings SET state = CASE WHEN market_no = '' THEN 'unsure' ELSE 'ok' END WHERE state = 'sending' AND sent_at < ?1", [now - CUT_OFF])?;
    // Each store has its share, so that one that does not answer keeps nobody waiting.
    let stores = stores::all(&c)?;
    let share = (QUIET_MAX / stores.len().max(1) as i64).max(QUIET_MIN);
    let mut old = vec![];
    for store in stores {
        old.extend(due(
            &c,
            "l.store_id = ?1 AND l.there <> 'gone' AND (l.state <> 'unsure' OR l.wish = 'hold' OR l.sent_at > ?2)
             AND l.checked_at < CASE WHEN l.state IN ('wait', 'unsure') OR l.wish = 'hold' THEN ?3 ELSE ?4 END ORDER BY l.wish <> 'hold', l.checked_at LIMIT ?5",
            [store.id, now - LOST, now - LOOK_WAITING, now - LOOK_THERE, share],
        )?);
    }
    drop(c);
    ask_all(app, old).map(|_| ())
}

pub fn look(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let rows = match n(args, "id") {
        0 => due(&c, "l.there <> 'gone' AND l.checked_at < ?1 ORDER BY l.checked_at LIMIT ?2", [Utc::now().timestamp() - LOOK_WAITING, LIST_MAX])?,
        id => due(&c, "l.product_id = ?1", [id])?,
    };
    drop(c);
    let (changed, failed) = ask_all(app, rows)?;
    Ok(json!({ "changed": changed, "failed": failed }))
}

/// Before a product that counts as deleted is made again: the store is asked once more.
pub fn still_gone(app: &App, product: i64, store: i64) -> Out<()> {
    let rows = due(&app.db()?, "l.product_id = ?1 AND l.store_id = ?2 AND l.there = 'gone'", [product, store])?;
    if ask_all(app, rows)?.1 > 0 { Err(user("error.no_answer")) } else { Ok(()) }
}
