//! Putting a product at a store and changing it there.
use super::naver;
use super::{Numbers, Product, Seller, coupang, sale, seen};
use crate::app::App;
use crate::market::coupang::Coupang;
use crate::market::{Shop, Trouble, Why, text};
use crate::rpc::{Bad, Out, Rpc, n, s, told, user};
use crate::{db, photos, stores};
use chrono::Utc;
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};

/// A marketplace may show a new product only after a while: one whose answer was lost is not made again before this.
const SETTLE: i64 = 3 * 60;

#[derive(Clone, Default)]
pub struct Listing {
    pub product: i64,
    pub store: i64,
    pub state: String,
    pub market_no: String,
    pub shop_no: String,
    pub there: String,
    pub stopped: Vec<String>,
    pub stopped_before: Vec<String>,
    pub wish: String,
    pub words: String,
    pub sent_at: i64,
    /// When the send that runs now began.
    began: i64,
    pub checked_at: i64,
    pub sent: Numbers,
}

impl Listing {
    pub fn of(r: &Row<'_>) -> rusqlite::Result<Listing> {
        Ok(Listing {
            product: r.get("product_id")?,
            store: r.get("store_id")?,
            state: r.get("state")?,
            market_no: r.get("market_no")?,
            shop_no: r.get("shop_no")?,
            there: r.get("there")?,
            stopped: serde_json::from_str(&r.get::<_, String>("stopped")?).unwrap_or_default(),
            stopped_before: serde_json::from_str(&r.get::<_, String>("stopped_before")?).unwrap_or_default(),
            wish: r.get("wish")?,
            words: r.get("words")?,
            sent_at: r.get("sent_at")?,
            began: 0,
            checked_at: r.get("checked_at")?,
            sent: serde_json::from_str(&r.get::<_, String>("sent")?).unwrap_or_default(),
        })
    }
}

pub fn listing(c: &Connection, product: i64, store: i64) -> Out<Option<Listing>> {
    Ok(db::one(c, "SELECT * FROM listings WHERE product_id = ?1 AND store_id = ?2", [product, store], Listing::of)?)
}

/// `sending` is written before anything leaves, so two windows cannot send the same product and a cut-off send is not forgotten.
pub fn begin(app: &App, product: i64, store: i64) -> Out<(Option<Listing>, i64)> {
    let now = Utc::now().timestamp();
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let before = listing(&tx, product, store)?;
    let changed = tx.execute(
        "INSERT INTO listings (product_id, store_id, state, sent_at) VALUES (?1, ?2, 'sending', ?3)
         ON CONFLICT (product_id, store_id) DO UPDATE SET state = 'sending', sent_at = excluded.sent_at WHERE state <> 'sending'",
        params![product, store, now],
    )?;
    tx.commit()?;
    if changed == 0 { Err(user("error.sending")) } else { Ok((before, now)) }
}

/// One that took so long that it counted as cut off says nothing any more, except the number of a product nobody else found.
pub fn end(app: &App, l: &Listing, began: i64, arrived: bool) -> Out<()> {
    app.db()?.execute(
        "UPDATE listings SET state = ?3, market_no = ?4, shop_no = ?5, words = ?6, checked_at = ?7, sent_at = ?8, sent = ?9, there = ?10, stopped = ?11, wish = ?12, stopped_before = ?14
         WHERE product_id = ?1 AND store_id = ?2 AND ((state = 'sending' AND sent_at = ?13) OR (?15 AND market_no = '' AND ?4 <> '') OR (state = 'unsure' AND sent_at = ?13 AND ?10 = 'gone'))",
        params![l.product, l.store, l.state, l.market_no, l.shop_no, l.words, Utc::now().timestamp(), l.sent_at, json!(l.sent).to_string(), l.there, json!(l.stopped).to_string(), l.wish, began, json!(l.stopped_before).to_string(), arrived],
    )?;
    Ok(())
}

/// Refuses to make a product again while an earlier one may still turn up.
fn settled(l: &Listing) -> Out<()> {
    if l.state == "unsure" && Utc::now().timestamp() - l.sent_at < SETTLE { Err(user("error.just_sent")) } else { Ok(()) }
}

/// Where the product ended up: `state`, the number for later calls and the one in its address.
struct Put {
    state: &'static str,
    no: String,
    shop_no: String,
    there: String,
    /// It should not be sold yet, but buyers may be able to order it.
    selling: bool,
    left_tags: Vec<String>,
}

impl Put {
    fn new(state: &'static str, no: String, shop_no: String, there: &str) -> Put {
        Put { state, no, shop_no, there: there.into(), selling: false, left_tags: vec![] }
    }
}

pub const DELETED: &str = "상품삭제";

pub fn made(c: &Coupang<'_>, code: &str) -> Result<Option<(String, Value)>, Trouble> {
    for no in c.by_code(&format!("{code}-0"))? {
        let live = c.product(&no)?;
        if text(&live["statusName"]) != DELETED {
            return Ok(Some((no, live)));
        }
    }
    Ok(None)
}

/// `hold`: it goes there without being sold yet. One that already sells there goes on selling.
fn put(app: &App, p: &Product, l: &Listing, now: &Numbers, hold: bool) -> Result<Put, Bad> {
    let seller = Seller::load(&app.db()?)?;
    let (store, shop) = stores::open(app, l.store)?;
    match shop {
        Shop::Naver(naver) => {
            // An earlier send may have arrived although it did not look so.
            let found = if l.market_no.is_empty() { naver.by_code(&p.code())? } else { Some((l.market_no.clone(), l.shop_no.clone())) };
            if found.is_none() {
                settled(l)?;
                naver::ready(p, &seller, "naver")?;
            }
            let pictures = naver::pictures(p, &seller, |ids| photos::at_naver(app, &naver, ids))?;
            if let Some((no, shop_no)) = found {
                let live = naver.origin(&no)?;
                naver.update(&no, &naver::changed(&live, p, &pictures, &l.sent)?)?;
                let hold = hold && (l.market_no.is_empty() || l.wish == "hold");
                let selling = hold && !sale::hold_naver(&naver, &no);
                let there = if hold && !selling { "off" } else { sale::at_naver(&live) };
                return Ok(Put { selling, ..Put::new("ok", no, shop_no, there) });
            }
            // Certificates can only go with a new product, so it waits until the category says which. Nothing was made yet.
            let category = naver.category(&p.body.cats["naver"].id).map_err(|t| Trouble { maybe: false, ..t })?;
            let form = naver::new(p, &seller, &store, &pictures, &category)?;
            making(app, l, now)?;
            let v = naver.post("/v2/products", &form)?;
            let no = Some(text(&v["originProductNo"])).filter(|n| !n.is_empty()).ok_or_else(|| Trouble { maybe: true, ..Trouble::new(Why::Market, "") })?;
            let shop_no = text(&v["smartstoreChannelProductNo"]);
            // Kept at once: if this is cut off, the product is still known and gets stopped.
            let kept = app.db().and_then(|c| Ok(c.execute("UPDATE listings SET market_no = ?3, shop_no = ?4 WHERE product_id = ?1 AND store_id = ?2 AND market_no = ''", params![l.product, l.store, no, shop_no])?));
            if let Err(e) = kept {
                eprintln!("listing: {}", e.1);
            }
            let selling = hold && !sale::hold_naver(&naver, &no);
            Ok(Put { selling, ..Put::new("ok", no, shop_no, if hold && !selling { "off" } else { "on" }) })
        }
        Shop::Coupang(c) => {
            naver::ready(p, &seller, "coupang")?;
            let there = if l.market_no.is_empty() { made(&c, &p.code())? } else { Some((l.market_no.clone(), c.product(&l.market_no)?)) };
            if there.as_ref().is_some_and(|t| text(&t.1["statusName"]) == DELETED) {
                return Err(user("error.deleted").into());
            }
            if there.is_none() {
                settled(l)?;
            }
            let mut form = coupang::new(&c, p, &seller, &store, &naver::pictures(p, &seller, |ids| photos::at_place(app, ids))?)?;
            // Items that have a number were approved before, and sell unless they were stopped.
            let approved = there.as_ref().map(|t| sale::items(&t.1)).unwrap_or_default();
            let asked = there.as_ref().is_some_and(|t| ["심사중", "승인대기중"].contains(&text(&t.1["statusName"]).as_str()));
            let waits = hold && approved.is_empty() && !asked;
            form["requested"] = json!(!waits);
            let (state, said) = if waits { ("ok", "held") } else { ("wait", "") };
            let Some((no, live)) = there else {
                let left_tags = coupang::left_tags(&form, now, &Numbers::default());
                making(app, l, &now.without(&left_tags))?;
                return Ok(Put { left_tags, ..Put::new(state, c.create(&form)?, String::new(), said) });
            };
            let (form, changes) = coupang::again(&live, form, p, now, &l.sent);
            // Once a product is on sale its price and count change by their own calls.
            for (item, what, value) in changes {
                c.set_item(&item, what, value)?;
            }
            c.update(&form)?;
            let left_tags = coupang::left_tags(&form, now, &l.sent);
            if approved.is_empty() {
                return Ok(Put { left_tags, ..Put::new(state, no, String::new(), said) });
            }
            let there = sale::at_coupang(&c, &approved, &mut vec![]).unwrap_or(if l.there == "off" { "off" } else { "on" });
            Ok(Put { selling: hold && there != "off", left_tags, ..Put::new(state, no, text(&live["productId"]), there) })
        }
    }
}

/// The numbers a new product goes with are kept before it leaves: if its answer is lost, what sells there meanwhile can still be told from them.
/// A send whose photos took so long that it counted as cut off makes nothing: another may be on its way.
fn making(app: &App, l: &Listing, now: &Numbers) -> Out<()> {
    let sql = "UPDATE listings SET sent = ?3 WHERE product_id = ?1 AND store_id = ?2 AND state = 'sending' AND sent_at = ?4";
    if app.db()?.execute(sql, params![l.product, l.store, json!(now).to_string(), l.began])? == 0 { Err(user("error.sending")) } else { Ok(()) }
}

/// Runs one change of a listing and writes down how it ended. `sent`: the numbers that went along.
fn change(app: &App, product: i64, store: i64, sent: Option<Numbers>, hold: Option<bool>, run: impl FnOnce(&Listing) -> Result<Put, Bad>) -> Rpc {
    let (before, began) = begin(app, product, store)?;
    let first = before.is_none();
    let blank = Listing { product, store, state: "bad".into(), ..Listing::default() };
    let kept = before.unwrap_or_else(|| blank.clone());
    // Deleted at the store: it goes there as a new one.
    let mut l = if kept.there == "gone" { blank } else { kept.clone() };
    l.began = began;
    match hold {
        Some(true) if l.market_no.is_empty() => l.wish = "hold".into(),
        Some(false) if l.wish == "hold" => l.wish.clear(),
        _ => {}
    }
    app.db()?.execute(
        "UPDATE listings SET wish = ?3, market_no = ?4, shop_no = ?5, there = ?6, stopped = ?7, stopped_before = ?8 WHERE product_id = ?1 AND store_id = ?2",
        params![product, store, l.wish, l.market_no, l.shop_no, l.there, json!(l.stopped).to_string(), json!(l.stopped_before).to_string()],
    )?;
    let result = run(&l);
    if !matches!(result, Err(Bad::Ours(_))) {
        l.words.clear();
    }
    match &result {
        Ok(put) => {
            (l.state, l.market_no, l.shop_no, l.there, l.sent_at) = (put.state.into(), put.no.clone(), put.shop_no.clone(), put.there.clone(), Utc::now().timestamp());
            l.sent = sent.map_or(l.sent, |s| s.without(&put.left_tags));
            if hold.is_some() && l.wish == "hold" && !put.selling {
                l.wish = if l.there == "off" { "off" } else { "" }.into();
            }
        }
        Err(Bad::Theirs(t)) => {
            l.sent_at = Utc::now().timestamp();
            l.words = t.words.clone();
            // What is already at the store stays as it was. A new one may have arrived although no answer did.
            if l.market_no.is_empty() {
                let unsure = t.maybe || (l.state == "unsure" && t.why != Why::Refused);
                l.state = if unsure { "unsure" } else { "bad" }.into();
                l.sent = listing(&app.db()?, product, store)?.map_or(l.sent, |kept| kept.sent);
            }
        }
        Err(Bad::Ours(_)) => l = kept,
    }
    if first && matches!(result, Err(Bad::Ours(_))) {
        app.db()?.execute("DELETE FROM listings WHERE product_id = ?1 AND store_id = ?2 AND sent_at = ?3 AND market_no = ''", [product, store, began])?;
    } else {
        end(app, &l, began, result.is_ok())?;
    }
    told(result.map(|put| json!({ "ok": true, "state": put.state, "shop_no": put.shop_no, "there": put.there, "selling": put.selling, "left_tags": put.left_tags })))
}

pub fn send(app: &App, args: &Value) -> Rpc {
    let (id, store) = (n(args, "id"), n(args, "store"));
    let p = seen(&app.db()?, args)?;
    let market = stores::one(&app.db()?, store)?.market;
    let mut now = Numbers::of(&p, &market);
    if market == "coupang" {
        now.remote = Seller::load(&app.db()?)?.remote;
    }
    sale::still_gone(app, id, store)?;
    let hold = args["hold"] == true;
    let told = change(app, id, store, Some(now.clone()), Some(hold), |l| put(app, &p, l, &now, hold))?;
    app.db()?.execute("UPDATE asked SET read_at = 0 WHERE store_id = ?1 AND market_no = (SELECT shop_no FROM listings WHERE product_id = ?2 AND store_id = ?1)", [store, id])?;
    Ok(told)
}

/// Gives a product that is already at a store a new detail page, and nothing else.
pub fn swap(app: &App, args: &Value) -> Rpc {
    let (id, store) = (n(args, "id"), n(args, "store"));
    let p = seen(&app.db()?, args)?;
    if p.body.page.photos.is_empty() {
        return Err(user("error.need_page"));
    }
    if listing(&app.db()?, id, store)?.is_none_or(|l| l.market_no.is_empty() || l.there == "gone") {
        return Err(user("error.not_there"));
    }
    let notice = Seller::load(&app.db()?)?.notice.photos;
    let ids = [&p.body.page.photos[..], &notice].concat();
    let made = |mut urls: Vec<String>| naver::Pictures { notice: urls.split_off(p.body.page.photos.len()), page: urls, main: vec![] };
    change(app, id, store, None, None, |l| {
        let (_, shop) = stores::open(app, store)?;
        match shop {
            Shop::Naver(naver) => {
                let made = made(photos::at_naver(app, &naver, &ids)?);
                let mut live = naver.origin(&l.market_no)?;
                live["originProduct"]["detailContent"] = json!(naver::detail(&p, &made));
                naver.update(&l.market_no, &live)?;
                let now = naver.origin(&l.market_no)?;
                if !made.page.iter().chain(&made.notice).all(|u| now["originProduct"]["detailContent"].as_str().is_some_and(|d| d.contains(u.as_str()))) {
                    return Err(Trouble::new(Why::Refused, "").into());
                }
                Ok(Put::new("ok", l.market_no.clone(), l.shop_no.clone(), &l.there))
            }
            Shop::Coupang(c) => {
                let made = made(photos::at_place(app, &ids)?);
                let mut live = c.product(&l.market_no)?;
                for item in live["items"].as_array_mut().into_iter().flatten() {
                    item["contents"] = coupang::contents(&p, &made);
                }
                let held = sale::items(&live).is_empty() && text(&live["statusName"]) == "임시저장";
                live["requested"] = json!(!held);
                c.update(&live)?;
                Ok(Put::new(if held { "ok" } else { "wait" }, l.market_no.clone(), l.shop_no.clone(), if held { "held" } else if l.there == "held" { "" } else { &l.there }))
            }
        }
    })
}

/// The stores where this product is on sale, with what its detail page shows there now.
pub fn live(app: &App, args: &Value) -> Rpc {
    let (id, store) = (n(args, "id"), n(args, "store"));
    let l = listing(&app.db()?, id, store)?.filter(|l| !l.market_no.is_empty()).ok_or_else(|| user("error.not_there"))?;
    told((|| {
        let html = match stores::open(app, store)?.1 {
            Shop::Naver(naver) => text(&naver.origin(&l.market_no)?["originProduct"]["detailContent"]),
            Shop::Coupang(c) => {
                let v = c.product(&l.market_no)?;
                let blocks = v["items"][0]["contents"].as_array().cloned().unwrap_or_default();
                let one = |d: &Value| if d["detailType"] == "IMAGE" { format!("<img src=\"{}\">", naver::escape(&s(d, "content"))) } else { s(d, "content") };
                blocks.iter().flat_map(|b| b["contentDetails"].as_array().cloned().unwrap_or_default()).map(|d| one(&d)).collect()
            }
        };
        Ok(json!({ "ok": true, "html": html }))
    })())
}
