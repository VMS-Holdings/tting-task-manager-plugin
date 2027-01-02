//! Tracking numbers: read from a supplier's file or pasted words, matched to orders, and sent when their whole bundle is ready.
use super::collect::confirm_orders;
use super::{Order, open_orders};
use crate::app::App;
use crate::market::{COURIERS, Shop, text};
use crate::rpc::{Bad, Out, Rpc, n, s, told, user};
use crate::sheet::{self, Rows};
use crate::{db, stores};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const SEND_MAX: usize = 30;

struct Parcel {
    id: i64,
    order: i64,
    carrier: String,
    tracking: String,
    words: String,
    both: bool,
    alone: bool,
}

/// Letters and digits only: files write `6401-2233-0917` and `640122330917`.
pub fn bare(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_uppercase()
}

fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

/// `6.40122E+11`: a spreadsheet wrote the number short, and its last digits are gone.
fn shortened(s: &str) -> bool {
    s.trim().to_uppercase().split_once("E+").is_some_and(|(a, b)| [a, b].iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit() || c == '.')))
}

/// The courier's code, from any way of writing its name.
pub fn courier(said: &str) -> Option<&'static str> {
    let said: String = said.to_uppercase().chars().filter(|c| c.is_alphanumeric()).collect();
    let short = |name: &str| name.replace("택배", "").replace("로지스", "").replace("대한통운", "").to_uppercase();
    let hit = |(name, code): &&(&str, &str)| said == *code || said.contains(&name.to_uppercase()) || said.contains(&short(name)) || (*code == "CJGLS" && said.contains("대한통운"));
    if said.is_empty() { None } else { COURIERS.iter().find(hit).map(|c| c.1) }
}

fn parcels(c: &Connection) -> Out<Vec<Parcel>> {
    Ok(db::all(c, "SELECT * FROM parcels ORDER BY id", [], |r| {
        Ok(Parcel { id: r.get("id")?, order: r.get("order_id")?, carrier: r.get("carrier")?, tracking: r.get("tracking")?, words: r.get("words")?, both: r.get("both")?, alone: r.get("alone")? })
    })?)
}

/// `ready`: can be sent now. `ask`: two numbers for one order. `wait`: the rest of its bundle has no number yet.
fn sorted(c: &Connection) -> Out<Vec<(Order, Vec<Parcel>, &'static str)>> {
    let orders = open_orders(c)?;
    let mut of: HashMap<i64, Vec<Parcel>> = HashMap::new();
    for p in parcels(c)? {
        of.entry(p.order).or_default().push(p);
    }
    let bare_of = |o: &Order, of: &HashMap<i64, Vec<Parcel>>| !of.contains_key(&o.id);
    let short: HashSet<(i64, String, String, String)> = orders.iter().filter(|o| !o.receiver.is_empty() && !o.claim && bare_of(o, &of)).map(|o| own(o.bundle())).collect();
    // Coupang takes one number for a whole box.
    let open_boxes: HashSet<(i64, String)> = orders.iter().filter(|o| o.market == "coupang" && bare_of(o, &of)).map(|o| (o.store_id, o.box_no.clone())).collect();
    Ok(orders
        .into_iter()
        .filter_map(|o| {
            let mine = of.remove(&o.id)?;
            let state = if mine.len() > 1 && !mine[0].both {
                "ask"
            } else if open_boxes.contains(&(o.store_id, o.box_no.clone())) || (short.contains(&own(o.bundle())) && !mine[0].alone) {
                "wait"
            } else {
                "ready"
            };
            Some((o, mine, state))
        })
        .collect())
}

fn own(b: (i64, &str, &str, &str)) -> (i64, String, String, String) {
    (b.0, b.1.into(), b.2.into(), b.3.into())
}

pub fn plan(c: &Connection) -> Out<Vec<Value>> {
    let list = sorted(c)?;
    let mut boxes: HashMap<(i64, String), usize> = HashMap::new();
    for (o, p, _) in &list {
        *boxes.entry((o.store_id, p[0].tracking.clone())).or_default() += 1;
    }
    Ok(list
        .iter()
        .map(|(o, p, state)| {
            json!({
                "order": o.id, "state": state, "together": boxes[&(o.store_id, p[0].tracking.clone())] > 1, "can_alone": o.market == "naver", "words": p[0].words,
                "numbers": p.iter().map(|p| json!({ "id": p.id, "carrier": p.carrier, "tracking": p.tracking })).collect::<Vec<_>>(),
            })
        })
        .collect())
}

/// One line of a file: whose number this is.
#[derive(Default)]
struct Row {
    carrier: String,
    tracking: String,
    no: String,
    name: String,
    phone: String,
    goods: String,
    /// What to put right and read again; it names its courier.
    line: String,
}

const HEADS: [(&str, &[&str]); 6] = [
    ("tracking", &["운송장", "송장"]),
    ("carrier", &["택배사", "배송사", "운송사"]),
    ("no", &["상품주문번호", "묶음배송번호", "주문번호"]),
    ("name", &["수취인", "받는", "수령", "수하인"]),
    ("phone", &["전화", "연락처", "휴대폰", "핸드폰"]),
    ("goods", &["상품", "품명", "품목"]),
];

/// Finds the header below any title and reads the columns it knows.
fn rows_of(sheet: &Rows) -> Option<Out<Vec<Row>>> {
    let at = sheet.iter().take(20).position(|r| r.iter().any(|c| c.contains("송장")) && r.iter().filter(|c| !c.is_empty()).count() > 1)?;
    let head: Vec<String> = sheet[at].iter().map(|c| c.split_whitespace().collect()).collect();
    let mut taken = HashSet::new();
    let mut col = |key: &str| {
        let words = HEADS.iter().find(|h| h.0 == key)?.1;
        let i = words.iter().find_map(|w| head.iter().enumerate().position(|(i, h)| h.contains(w) && !taken.contains(&i) && !h.contains("주소")))?;
        taken.insert(i);
        Some(i)
    };
    let cols: Vec<Option<usize>> = HEADS.iter().map(|h| col(h.0)).collect();
    let cell = |r: &Vec<String>, i: usize| cols[i].and_then(|c| r.get(c)).cloned().unwrap_or_default();
    if sheet[at + 1..].iter().any(|r| shortened(&cell(r, 0))) {
        return Some(Err(user("error.shortened")));
    }
    Some(Ok(sheet[at + 1..].iter().map(|r| Row { tracking: bare(&cell(r, 0)), carrier: cell(r, 1), no: cell(r, 2), name: cell(r, 3), phone: digits(&cell(r, 4)), goods: cell(r, 5), line: String::new() }).filter(|r| r.tracking.len() >= 8).collect()))
}

/// One order a line, in any order of words: `이서현 CJ 6401-2233-0917`.
fn rows_in(words: &str) -> Vec<Row> {
    let mut last = String::new();
    words
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split(|c: char| c.is_whitespace() || ",/|:()".contains(c)).filter(|p| !p.is_empty()).collect();
            let own = parts.iter().find(|p| !p.chars().any(|c| c.is_ascii_digit()) && courier(p).is_some());
            let line = if own.is_some() || last.is_empty() { line.trim().to_string() } else { format!("{last} {}", line.trim()) };
            if let Some(c) = own {
                last = c.to_string();
            }
            let number = |p: &&&str| (9..=14).contains(&digits(p).len()) && p.chars().all(|c| c.is_ascii_digit() || c == '-');
            let phone = parts.iter().filter(number).find(|p| p.starts_with("01") || p.starts_with("050")).map(|p| digits(p)).unwrap_or_default();
            // An order number may be on the line too; the tracking number is written last.
            let tracking = parts.iter().filter(number).map(|p| digits(p)).rfind(|d| *d != phone)?;
            let name = parts.iter().find(|p| (2..=5).contains(&p.chars().count()) && p.chars().all(|c| ('가'..='힣').contains(&c)) && courier(p).is_none()).map(|p| p.to_string()).unwrap_or_default();
            let no = parts.iter().map(|p| digits(p)).find(|d| d.len() >= 9 && *d != tracking && *d != phone).unwrap_or_default();
            Some(Row { carrier: last.clone(), tracking, no, name, phone, goods: String::new(), line })
        })
        .collect()
}

/// The orders a line speaks of. Two people of one name need a phone number to be told apart.
fn owners<'a>(orders: &'a [Order], left: &HashSet<String>, r: &Row) -> Vec<&'a Order> {
    let no = digits(&r.no);
    if !no.is_empty() {
        for field in [|o: &Order| digits(&o.market_key.replace('-', " ")), |o: &Order| o.order_no.clone(), |o: &Order| o.box_no.clone()] {
            let hit: Vec<&Order> = orders.iter().filter(|o| digits(&field(o)) == no).collect();
            if !hit.is_empty() {
                return narrowed(hit, r);
            }
        }
    }
    // Files often repeat what was sent before. That buyer's next order is another one.
    if r.name.is_empty() || left.contains(&no) || left.contains(&r.tracking) {
        return vec![];
    }
    let hit: Vec<&Order> = orders.iter().filter(|o| o.receiver == r.name && (r.phone.is_empty() || digits(&o.phone) == r.phone)).collect();
    let people: HashSet<_> = hit.iter().map(|o| o.bundle()).collect();
    if people.len() == 1 { narrowed(hit, r) } else { vec![] }
}

/// The line names one of the things in the order.
fn narrowed<'a>(hit: Vec<&'a Order>, r: &Row) -> Vec<&'a Order> {
    let named: Vec<&Order> = hit.iter().filter(|o| !r.goods.is_empty() && !o.name.is_empty() && (r.goods.contains(&o.name) || o.name.contains(&r.goods))).copied().collect();
    if named.is_empty() { hit } else { named }
}

fn add(c: &Connection, order: i64, carrier: &str, tracking: &str) -> rusqlite::Result<usize> {
    c.execute("INSERT INTO parcels (order_id, carrier, tracking) VALUES (?1, ?2, ?3) ON CONFLICT (order_id, tracking) DO UPDATE SET carrier = excluded.carrier, words = ''", params![order, carrier, tracking])
}

fn take(app: &App, rows: &[Row], usual: &str) -> Rpc {
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let orders = open_orders(&tx)?;
    let left: HashSet<String> = db::all(&tx, "SELECT * FROM orders WHERE state IN ('sent', 'done')", [], Order::of)?
        .iter()
        .flat_map(|o| [digits(&o.market_key), digits(&o.order_no), digits(&o.box_no)].into_iter().chain(o.tracking.split(',').map(bare)).collect::<Vec<_>>())
        .filter(|s| !s.is_empty())
        .collect();
    let (mut found, mut lost, mut before) = (HashSet::new(), vec![], 0);
    for r in rows {
        let hit = owners(&orders, &left, r);
        if hit.is_empty() && (left.contains(&digits(&r.no)) || left.contains(&r.tracking)) {
            before += 1;
            continue;
        }
        let carrier = courier(&r.carrier).or_else(|| courier(usual));
        match carrier {
            Some(carrier) if !hit.is_empty() => {
                for o in hit {
                    add(&tx, o.id, carrier, &r.tracking)?;
                    found.insert(o.id);
                }
            }
            _ => lost.push(json!({ "tracking": r.tracking, "carrier": carrier.is_some(), "line": r.line })),
        }
    }
    tx.commit()?;
    Ok(json!({ "found": found.len(), "lost": lost, "before": before }))
}

pub fn read_sheet(app: &App, args: &Value) -> Rpc {
    let sheets = sheet::read(&app.dropped(&s(args, "path"))?)?;
    let rows = sheets.iter().find_map(rows_of).unwrap_or_else(|| Ok(vec![]))?;
    if rows.is_empty() {
        return Err(user("error.no_tracking"));
    }
    take(app, &rows, &s(args, "carrier"))
}

pub fn read_words(app: &App, args: &Value) -> Rpc {
    let rows = rows_in(&s(args, "text"));
    if rows.is_empty() { Err(user("error.no_tracking")) } else { take(app, &rows, &s(args, "carrier")) }
}

/// A number typed for one order, in place of what was there.
pub fn put(app: &App, args: &Value) -> Rpc {
    let (order, tracking) = (n(args, "order"), bare(&s(args, "tracking")));
    let carrier = courier(&s(args, "carrier")).ok_or_else(|| user("error.need_courier"))?;
    if tracking.len() < 8 || shortened(&s(args, "tracking")) {
        return Err(user("error.need_tracking"));
    }
    let mut c = app.db()?;
    let tx = c.transaction()?;
    if !open_orders(&tx)?.iter().any(|o| o.id == order) {
        return Err(user("error.order_moved"));
    }
    tx.execute("DELETE FROM parcels WHERE order_id = ?1", [order])?;
    add(&tx, order, carrier, &tracking)?;
    tx.commit()?;
    Ok(Value::Null)
}

/// `keep`: `both`, `alone`, `none`, or the number of the one that is right.
pub fn pick(app: &App, args: &Value) -> Rpc {
    let (c, order) = (app.db()?, n(args, "order"));
    match args["keep"].as_str() {
        Some("both") => c.execute("UPDATE parcels SET both = 1 WHERE order_id = ?1", [order])?,
        Some("alone") => c.execute("UPDATE parcels SET alone = 1 WHERE order_id = ?1", [order])?,
        Some("none") => c.execute("DELETE FROM parcels WHERE order_id = ?1", [order])?,
        _ => c.execute("DELETE FROM parcels WHERE order_id = ?1 AND id <> ?2", [order, n(args, "keep")])?,
    };
    Ok(Value::Null)
}

/// What became of one order: `None` when the marketplace took it, else its words.
type Said = HashMap<i64, Option<String>>;

fn to_naver(shop: &crate::market::naver::Naver<'_>, part: &[&(Order, Vec<Parcel>, &'static str)]) -> Result<Said, Bad> {
    let now = chrono::Utc::now().with_timezone(&chrono::FixedOffset::east_opt(9 * 3600).expect("nine hours is a real offset")).format("%Y-%m-%dT%H:%M:%S%.3f%:z").to_string();
    let rows: Vec<Value> = part
        .iter()
        .map(|(o, p, _)| json!({ "productOrderId": o.market_key, "deliveryMethod": "DELIVERY", "deliveryCompanyCode": p[0].carrier, "trackingNumber": p[0].tracking, "dispatchDate": now }))
        .collect();
    let v = shop.post("/v1/pay-order/seller/product-orders/dispatch", &json!({ "dispatchProductOrders": rows }))?;
    let good: HashSet<String> = v["data"]["successProductOrderIds"].as_array().into_iter().flatten().map(text).collect();
    let bad: HashMap<String, String> = v["data"]["failProductOrderInfos"].as_array().into_iter().flatten().map(|f| (text(&f["productOrderId"]), text(&f["message"]))).collect();
    Ok(part.iter().map(|(o, _, _)| (o.id, if good.contains(&o.market_key) { None } else { Some(bad.get(&o.market_key).cloned().unwrap_or_default()) })).collect())
}

fn to_coupang(shop: &crate::market::coupang::Coupang<'_>, part: &[&(Order, Vec<Parcel>, &'static str)]) -> Result<Said, Bad> {
    let number = |s: &str| s.parse::<i64>().unwrap_or(0);
    let rows: Vec<Value> = part
        .iter()
        .map(|(o, p, _)| {
            json!({
                "shipmentBoxId": number(&o.box_no), "orderId": number(&o.order_no), "vendorItemId": number(&o.item_no), "deliveryCompanyCode": p[0].carrier, "invoiceNumber": p[0].tracking,
                "splitShipping": false, "preSplitShipped": false, "estimatedShippingDate": "",
            })
        })
        .collect();
    let v = shop.send("POST", &shop.order_path("v4/vendors/{v}/orders/invoices"), "", Some(&json!({ "vendorId": shop.vendor, "orderSheetInvoiceApplyDtos": rows })))?;
    // Answers come in any order, so each is found by its box.
    let said: HashMap<String, Option<String>> = v["data"]["responseList"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| (text(&r["shipmentBoxId"]), if r["succeed"] == true { None } else { Some([text(&r["resultMessage"]), text(&r["resultCode"])].into_iter().find(|w| !w.is_empty()).unwrap_or_default()) }))
        .collect();
    Ok(part.iter().map(|(o, _, _)| (o.id, said.get(&o.box_no).cloned().unwrap_or(Some(String::new())))).collect())
}

/// Sends the chosen orders that are ready. Buyers are told by the marketplace at once.
pub fn send(app: &App, args: &Value) -> Rpc {
    let Some(_busy) = app.sending() else { return Err(user("error.sending")) };
    let ids: HashSet<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    let ready: Vec<_> = sorted(&app.db()?)?.into_iter().filter(|(o, _, state)| *state == "ready" && !o.claim && ids.contains(&o.id)).collect();
    let stores_of: HashSet<i64> = ready.iter().map(|(o, _, _)| o.store_id).collect();
    let (mut sent, mut failed, mut trouble) = (0, 0, Value::Null);
    for store in stores_of {
        let mine: Vec<_> = ready.iter().filter(|(o, _, _)| o.store_id == store).collect();
        let result = (|| -> Result<(), Bad> {
            let new: Vec<Order> = mine.iter().filter(|(o, _, _)| o.state == "new").map(|(o, _, _)| o.clone()).collect();
            if !new.is_empty() {
                confirm_orders(app, &new)?;
            }
            let (_, shop) = stores::open(app, store)?;
            for part in mine.chunks(SEND_MAX) {
                let said = match &shop {
                    Shop::Naver(n) => to_naver(n, part)?,
                    Shop::Coupang(c) => to_coupang(c, part)?,
                };
                let c = app.db()?;
                for (o, p, _) in part {
                    match &said[&o.id] {
                        None => {
                            c.execute("UPDATE orders SET state = 'sent', carrier = ?2, tracking = ?3 WHERE id = ?1", params![o.id, p[0].carrier, p.iter().map(|p| p.tracking.as_str()).collect::<Vec<_>>().join(", ")])?;
                            c.execute("DELETE FROM parcels WHERE order_id = ?1", [o.id])?;
                            sent += 1;
                        }
                        Some(words) => {
                            c.execute("UPDATE parcels SET words = ?2 WHERE order_id = ?1", params![o.id, words])?;
                            failed += 1;
                        }
                    }
                }
            }
            Ok(())
        })();
        if let Err(Bad::Theirs(t)) = told_apart(result)? {
            trouble = t.json();
        }
    }
    Ok(json!({ "ok": trouble.is_null(), "sent": sent, "failed": failed, "trouble": trouble }))
}

/// Our own failure ends the work; the marketplace's is told next to what went through.
fn told_apart(r: Result<(), Bad>) -> Out<Result<(), Bad>> {
    match r {
        Err(Bad::Ours(f)) => Err(f),
        other => Ok(other),
    }
}

pub fn read(app: &App, args: &Value) -> Rpc {
    told(if args["path"].is_string() { read_sheet(app, args) } else { read_words(app, args) }.map_err(Bad::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_couriers_however_they_are_written() {
        for (said, code) in [("CJ대한통운", "CJGLS"), ("cj 택배", "CJGLS"), ("대한통운", "CJGLS"), ("한진", "HANJIN"), ("롯데글로벌로지스", "HYUNDAI"), ("우체국", "EPOST"), ("KGB", "KGB"), ("일양", "ILYANG")] {
            assert_eq!(courier(said), Some(code), "{said}");
        }
        assert_eq!((courier(""), courier("이서현")), (None, None));
    }

    #[test]
    fn reads_pasted_lines() {
        let rows = rows_in("이서현 CJ대한통운 6401-2233-0917\n010-1234-5678 박민수 640122330918\n주문 2026122911111 한진 512088417702\n안녕하세요");
        let got: Vec<_> = rows.iter().map(|r| (r.name.as_str(), r.phone.as_str(), r.no.as_str(), r.tracking.as_str(), courier(&r.carrier))).collect();
        assert_eq!(got[0], ("이서현", "", "", "640122330917", Some("CJGLS")));
        assert_eq!(got[1], ("박민수", "01012345678", "", "640122330918", Some("CJGLS")));
        assert_eq!((got[2].2, got[2].3, got[2].4), ("2026122911111", "512088417702", Some("HANJIN")));
        assert_eq!(got.len(), 3);
    }

    #[test]
    fn finds_the_columns_under_a_title() {
        let row = |s: &str| s.split('|').map(String::from).collect::<Vec<_>>();
        let sheet = vec![row("12월 출고||"), row("받는 분|받는 분 주소|연락처|택배사|운송장번호|상품명"), row("이서현|경기|010-1|한진택배|5120-8841-7702|머그컵"), row("합계||||")];
        let rows = rows_of(&sheet).unwrap().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].name.as_str(), rows[0].tracking.as_str(), rows[0].goods.as_str(), rows[0].carrier.as_str()), ("이서현", "512088417702", "머그컵", "한진택배"));
        let short = vec![row("받는 분|운송장번호"), row("이서현|6.40122E+11")];
        assert_eq!(rows_of(&short).unwrap().err(), Some(user("error.shortened")));
    }
}
