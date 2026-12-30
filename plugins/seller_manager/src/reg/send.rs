//! Putting a product at a store, changing it there, and following what the store decides.
use super::naver::{self, Pictures};
use super::{Numbers, Product, Seller, coupang, seen};
use crate::app::App;
use crate::market::{Shop, Trouble, Why, text};
use crate::rpc::{Bad, Out, Rpc, n, s, told, user};
use crate::{db, photos, stores};
use chrono::Utc;
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};

/// A send that has not ended after this long was cut off.
const CUT_OFF: i64 = 15 * 60;
const LOOK_EVERY: i64 = 10 * 60;
/// A marketplace may show a new product only after a while: one whose answer was lost is not made again before this.
const SETTLE: i64 = 3 * 60;

struct Listing {
    product: i64,
    store: i64,
    state: String,
    market_no: String,
    shop_no: String,
    sent_at: i64,
    sent: Numbers,
}

impl Listing {
    fn of(r: &Row<'_>) -> rusqlite::Result<Listing> {
        Ok(Listing {
            product: r.get("product_id")?,
            store: r.get("store_id")?,
            state: r.get("state")?,
            market_no: r.get("market_no")?,
            shop_no: r.get("shop_no")?,
            sent_at: r.get("sent_at")?,
            sent: serde_json::from_str(&r.get::<_, String>("sent")?).unwrap_or_default(),
        })
    }
}

fn listing(c: &Connection, product: i64, store: i64) -> Out<Option<Listing>> {
    Ok(db::one(c, "SELECT * FROM listings WHERE product_id = ?1 AND store_id = ?2", [product, store], Listing::of)?)
}

/// `sending` is written before anything leaves, so two windows cannot send the same product and a cut-off send is not forgotten.
fn begin(app: &App, product: i64, store: i64) -> Out<Option<Listing>> {
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let before = listing(&tx, product, store)?;
    let changed = tx.execute(
        "INSERT INTO listings (product_id, store_id, state, sent_at) VALUES (?1, ?2, 'sending', ?3)
         ON CONFLICT (product_id, store_id) DO UPDATE SET state = 'sending', sent_at = excluded.sent_at WHERE state <> 'sending'",
        params![product, store, Utc::now().timestamp()],
    )?;
    tx.commit()?;
    if changed == 0 { Err(user("error.sending")) } else { Ok(before) }
}

fn end(app: &App, l: &Listing, words: &str) -> Out<()> {
    app.db()?.execute(
        "UPDATE listings SET state = ?3, market_no = ?4, shop_no = ?5, words = ?6, checked_at = ?7, sent_at = ?8, sent = ?9 WHERE product_id = ?1 AND store_id = ?2",
        params![l.product, l.store, l.state, l.market_no, l.shop_no, words, Utc::now().timestamp(), l.sent_at, json!(l.sent).to_string()],
    )?;
    Ok(())
}

/// Coupang takes pictures as addresses only, so they are kept at the seller's Naver store. Ones already there need no upload.
fn pictures_for_coupang(app: &App, p: &Product) -> Result<Pictures, Bad> {
    let naver = stores::all(&app.db()?)?.into_iter().find(|s| s.market == "naver" && s.state == "ok").ok_or_else(|| user("error.need_naver"))?;
    match stores::open(app, naver.id)?.1 {
        Shop::Naver(n) => naver::pictures(app, &n, p),
        Shop::Coupang(_) => Err(user("error.need_naver").into()),
    }
}

/// Refuses to make a product again while an earlier one may still turn up.
fn settled(l: &Listing) -> Out<()> {
    if l.state == "unsure" && Utc::now().timestamp() - l.sent_at < SETTLE { Err(user("error.just_sent")) } else { Ok(()) }
}

/// Where the product ended up: `state`, the number for later calls and the one in its address.
type Put = (&'static str, String, String);

fn put(app: &App, p: &Product, l: &Listing) -> Result<Put, Bad> {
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
            let pictures = naver::pictures(app, &naver, p)?;
            if let Some((no, shop_no)) = found {
                let live = naver.origin(&no)?;
                naver.update(&no, &naver::changed(&live, p, &pictures, &l.sent)?)?;
                return Ok(("ok", no, shop_no));
            }
            // Certificates can only go with a new product, so it waits until the category says which. Nothing was made yet.
            let category = naver.category(&p.body.cats["naver"].id).map_err(|t| Trouble { maybe: false, ..t })?;
            let v = naver.post("/v2/products", &naver::new(p, &seller, &store, &pictures, &category)?)?;
            let no = Some(text(&v["originProductNo"])).filter(|n| !n.is_empty()).ok_or_else(|| Trouble { maybe: true, ..Trouble::new(Why::Market, "") })?;
            Ok(("ok", no, text(&v["smartstoreChannelProductNo"])))
        }
        Shop::Coupang(c) => {
            naver::ready(p, &seller, "coupang")?;
            let found = if l.market_no.is_empty() { c.by_code(&format!("{}-0", p.code()))? } else { Some(l.market_no.clone()) };
            if found.is_none() {
                settled(l)?;
            }
            let form = coupang::new(&c, p, &seller, &store, &pictures_for_coupang(app, p)?)?;
            let Some(no) = found else { return Ok(("wait", c.create(&form)?, String::new())) };
            let (form, changes) = coupang::again(&c.product(&no)?, form, p, &l.sent);
            // Once a product is on sale its price and count change by their own calls.
            for (item, what, value) in changes {
                c.set_item(&item, what, value)?;
            }
            c.update(&form)?;
            Ok(("wait", no, l.shop_no.clone()))
        }
    }
}

/// Runs one change of a listing and writes down how it ended. `sent`: the numbers that went along.
fn change(app: &App, product: i64, store: i64, sent: Option<Numbers>, run: impl FnOnce(&Listing) -> Result<Put, Bad>) -> Rpc {
    let before = begin(app, product, store)?;
    let first = before.is_none();
    let mut l = before.unwrap_or(Listing { product, store, state: "bad".into(), market_no: String::new(), shop_no: String::new(), sent_at: 0, sent: Numbers::default() });
    let result = run(&l);
    let mut words = String::new();
    match &result {
        Ok((state, no, shop_no)) => {
            (l.state, l.market_no, l.shop_no, l.sent_at) = (state.to_string(), no.clone(), shop_no.clone(), Utc::now().timestamp());
            l.sent = sent.unwrap_or(l.sent);
        }
        Err(Bad::Theirs(t)) => {
            l.sent_at = Utc::now().timestamp();
            words = t.words.clone();
            // What is already at the store stays as it was. A new one may have arrived although no answer did.
            if l.market_no.is_empty() {
                let unsure = t.maybe || (l.state == "unsure" && t.why != Why::Refused);
                l.state = if unsure { "unsure" } else { "bad" }.into();
            }
        }
        Err(Bad::Ours(_)) => {}
    }
    if first && matches!(result, Err(Bad::Ours(_))) {
        app.db()?.execute("DELETE FROM listings WHERE product_id = ?1 AND store_id = ?2", [product, store])?;
    } else {
        end(app, &l, &words)?;
    }
    told(result.map(|(state, _, shop_no)| json!({ "ok": true, "state": state, "shop_no": shop_no })))
}

pub fn send(app: &App, args: &Value) -> Rpc {
    let (id, store) = (n(args, "id"), n(args, "store"));
    let p = seen(&app.db()?, args)?;
    let market = stores::one(&app.db()?, store)?.market;
    change(app, id, store, Some(Numbers::of(&p, &market)), |l| put(app, &p, l))
}

/// Gives a product that is already at a store a new detail page, and nothing else.
pub fn swap(app: &App, args: &Value) -> Rpc {
    let (id, store) = (n(args, "id"), n(args, "store"));
    let p = seen(&app.db()?, args)?;
    if p.body.page.photos.is_empty() {
        return Err(user("error.need_page"));
    }
    if listing(&app.db()?, id, store)?.is_none_or(|l| l.market_no.is_empty()) {
        return Err(user("error.not_there"));
    }
    change(app, id, store, None, |l| {
        let (_, shop) = stores::open(app, store)?;
        match shop {
            Shop::Naver(naver) => {
                let page = photos::urls(app, &naver, &p.body.page.photos)?;
                let mut live = naver.origin(&l.market_no)?;
                live["originProduct"]["detailContent"] = json!(naver::detail(&p, &page));
                naver.update(&l.market_no, &live)?;
                let now = naver.origin(&l.market_no)?;
                if !page.iter().all(|u| now["originProduct"]["detailContent"].as_str().is_some_and(|d| d.contains(u.as_str()))) {
                    return Err(Trouble::new(Why::Refused, "").into());
                }
                Ok(("ok", l.market_no.clone(), l.shop_no.clone()))
            }
            Shop::Coupang(c) => {
                let pictures = pictures_for_coupang(app, &p)?;
                let mut live = c.product(&l.market_no)?;
                for item in live["items"].as_array_mut().into_iter().flatten() {
                    item["contents"] = coupang::contents(&p, &pictures);
                }
                live["requested"] = json!(true);
                c.update(&live)?;
                Ok(("wait", l.market_no.clone(), l.shop_no.clone()))
            }
        }
    })
}

/// Asks Coupang about products it is still looking at, and settles sends that were cut off.
pub fn follow(app: &App) -> Out<()> {
    let now = Utc::now().timestamp();
    let c = app.db()?;
    c.execute("UPDATE listings SET state = CASE WHEN market_no = '' THEN 'unsure' ELSE 'ok' END WHERE state = 'sending' AND sent_at < ?1", [now - CUT_OFF])?;
    let due = db::all(
        &c,
        "SELECT l.*, p.name FROM listings l JOIN products p ON p.id = l.product_id JOIN stores s ON s.id = l.store_id
         WHERE l.state = 'wait' AND l.checked_at < ?1 AND s.market = 'coupang' AND s.state = 'ok'",
        [now - LOOK_EVERY],
        |r| Ok((Listing::of(r)?, r.get::<_, String>("name")?)),
    )?;
    drop(c);
    for (mut l, name) in due {
        let Ok((_, Shop::Coupang(shop))) = stores::open(app, l.store) else { continue };
        let Ok(live) = shop.product(&l.market_no) else { continue };
        let mut words = String::new();
        match text(&live["statusName"]).as_str() {
            "승인완료" | "부분승인완료" => (l.state, l.shop_no) = ("ok".into(), text(&live["productId"])),
            "승인반려" => (l.state, words) = ("bad".into(), shop.comment(&l.market_no).unwrap_or_default()),
            _ => {}
        }
        // The seller may have sent it again meanwhile.
        if listing(&app.db()?, l.product, l.store)?.is_some_and(|x| x.state == "wait") {
            end(app, &l, &words)?;
            match l.state.as_str() {
                "ok" => app.host.tell("notice.approved", json!({ "name": name }), "info"),
                "bad" => app.host.notify("notice.returned", json!({ "name": name })),
                _ => {}
            }
        }
    }
    Ok(())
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
