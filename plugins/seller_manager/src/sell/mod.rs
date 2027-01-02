//! 판매 관리: orders of every store in one list, their tracking numbers, and what is left of the money.
pub mod collect;
pub mod parcels;
pub mod profit;

use crate::app::App;
use crate::rpc::{Out, Rpc, n, s, user};
use crate::sheet::{self, Cell};
use crate::{db, pages};
use chrono::{Days, Local};
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};

/// Finished orders are shown this long.
const SHOWN_DAYS: u64 = 30;
/// After this many days nobody needs a buyer's name and address any more.
const FORGET_DAYS: u64 = 90;

#[derive(Debug, Clone)]
pub struct Order {
    pub id: i64,
    pub store_id: i64,
    pub market: String,
    pub market_key: String,
    pub order_no: String,
    pub box_no: String,
    pub item_no: String,
    pub goods_id: Option<i64>,
    pub name: String,
    pub option: String,
    pub qty: i64,
    pub amount: i64,
    pub state: String,
    pub claim: bool,
    pub receiver: String,
    pub phone: String,
    pub zip: String,
    pub address: String,
    pub memo: String,
    pub carrier: String,
    pub tracking: String,
    pub day: String,
}

impl Order {
    pub fn of(r: &Row<'_>) -> rusqlite::Result<Order> {
        Ok(Order {
            id: r.get("id")?,
            store_id: r.get("store_id")?,
            market: r.get("market")?,
            market_key: r.get("market_key")?,
            order_no: r.get("order_no")?,
            box_no: r.get("box_no")?,
            item_no: r.get("item_no")?,
            goods_id: r.get("goods_id")?,
            name: r.get("name")?,
            option: r.get("option")?,
            qty: r.get("qty")?,
            amount: r.get("amount")?,
            state: r.get("state")?,
            claim: r.get("claim")?,
            receiver: r.get("receiver")?,
            phone: r.get("phone")?,
            zip: r.get("zip")?,
            address: r.get("address")?,
            memo: r.get("memo")?,
            carrier: r.get("carrier")?,
            tracking: r.get("tracking")?,
            day: r.get("day")?,
        })
    }

    /// Lines that leave in one box: one person at one address, bought at one store.
    pub fn bundle(&self) -> (i64, &str, &str, &str) {
        (self.store_id, &self.receiver, &self.phone, &self.address)
    }
}

/// `김*수`: enough to recognise, not to know.
fn veiled(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    match letters.as_slice() {
        [] => String::new(),
        [a] => a.to_string(),
        [a, _] => format!("{a}*"),
        [a, .., z] => format!("{a}{}{z}", "*".repeat(letters.len() - 2)),
    }
}

pub fn open_orders(c: &Connection) -> Out<Vec<Order>> {
    Ok(db::all(c, "SELECT * FROM orders WHERE state IN ('new', 'wait') AND store_id IN (SELECT id FROM stores) ORDER BY day, id", [], Order::of)?)
}

/// Everything the order screens show.
pub fn orders(app: &App) -> Rpc {
    let c = app.db()?;
    let from = (Local::now().date_naive() - Days::new(SHOWN_DAYS)).to_string();
    let rows = db::all(&c, "SELECT * FROM orders WHERE (state IN ('new', 'wait') AND store_id IN (SELECT id FROM stores)) OR (state IN ('sent', 'done') AND day >= ?1) ORDER BY day DESC, id DESC", [&from], Order::of)?;
    let orders: Vec<Value> = rows
        .iter()
        .map(|o| {
            json!({
                "id": o.id, "store": o.store_id, "market": o.market, "no": o.order_no, "goods": o.goods_id, "name": o.name, "option": o.option, "qty": o.qty, "amount": o.amount,
                "state": o.state, "claim": o.claim, "receiver": veiled(&o.receiver), "carrier": o.carrier, "tracking": o.tracking, "day": o.day,
                "box": if o.market == "coupang" { o.box_no.as_str() } else { "" },
            })
        })
        .collect();
    let goods = db::all(
        &c,
        "SELECT g.*, (SELECT f.thumb FROM listings l JOIN products p ON p.id = l.product_id JOIN photos f ON f.id = json_extract(p.body, '$.photos[0]') WHERE l.store_id = g.store_id AND g.market_no IN (l.shop_no, l.market_no) LIMIT 1) AS thumb FROM goods g",
        [],
        |r| {
            Ok(json!({
                "id": r.get::<_, i64>("id")?, "name": r.get::<_, String>("name")?, "option": r.get::<_, String>("option")?, "supplier": r.get::<_, String>("supplier")?,
                "cost": r.get::<_, Option<i64>>("cost")?, "ship_cost": r.get::<_, Option<i64>>("ship_cost")?, "thumb": r.get::<_, Option<String>>("thumb")?,
            }))
        },
    )?;
    Ok(json!({ "orders": orders, "goods": goods, "parcels": parcels::plan(&c)?, "read_at": collect::read_at(&c)?, "trouble": collect::trouble(&c)? }))
}

pub fn goods_save(app: &App, args: &Value) -> Rpc {
    let money = |k: &str| args[k].as_i64().filter(|v| *v >= 0);
    let changed = app.db()?.execute("UPDATE goods SET supplier = ?2, cost = ?3, ship_cost = ?4 WHERE id = ?1", params![n(args, "id"), s(args, "supplier"), money("cost"), money("ship_cost")])?;
    if changed == 0 { Err(user("error.failed")) } else { Ok(Value::Null) }
}

pub fn chosen(c: &Connection, args: &Value) -> Out<Vec<Order>> {
    let ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    Ok(open_orders(c)?.into_iter().filter(|o| ids.contains(&o.id)).collect())
}

/// An order sheet for one supplier, with the addresses they send to.
pub fn slip(app: &App, args: &Value) -> Rpc {
    const HEAD: [&str; 9] = ["주문번호", "상품", "옵션", "수량", "받는 분", "전화번호", "우편번호", "주소", "배송 메모"];
    let orders = chosen(&app.db()?, args)?;
    let rows: Vec<Vec<Cell>> = orders
        .iter()
        .map(|o| {
            let text = |s: &str| Cell::Text(s.to_string());
            vec![text(&o.order_no), text(&o.name), text(&o.option), Cell::Number(o.qty), text(&o.receiver), text(&o.phone), text(&o.zip), text(&o.address), text(&o.memo)]
        })
        .collect();
    let lines: Vec<String> = orders.iter().map(|o| [o.name.as_str(), &o.option, &format!("{}개", o.qty), &o.receiver, &o.phone, &o.zip, &o.address, &o.memo].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")).collect();
    if args["text"] == true {
        return Ok(json!({ "text": lines.join("\n") }));
    }
    let (path, file) = pages::export_path(app, &pages::file_name(&format!("{} {}", s(args, "name"), Local::now().format("%Y-%m-%d")), "xlsx"))?;
    sheet::write(&path, &HEAD, &rows)?;
    Ok(json!({ "file": file }))
}

/// Buyers' names and addresses are not kept longer than shipping and returns need them.
pub fn forget(app: &App) -> Out<()> {
    let before = (Local::now().date_naive() - Days::new(FORGET_DAYS)).to_string();
    let sql = "UPDATE orders SET receiver = '', phone = '', zip = '', address = '', memo = '' WHERE day < ?1 AND (state NOT IN ('new', 'wait') OR store_id NOT IN (SELECT id FROM stores)) AND receiver <> ''";
    app.db()?.execute(sql, [before])?;
    pages::sweep(app);
    Ok(())
}
