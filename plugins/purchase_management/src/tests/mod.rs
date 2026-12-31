//! The rules of the plugin, held through the methods the screen calls.
mod bills;
mod many;
mod orders;
mod receipts;
mod stock;

use crate::app::This;
use crate::dates;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

/// A shop with an own storage, whose day is 2026-12-31 (a Thursday) and whose money has no cents.
struct Shop(Arc<App>);

impl Shop {
    fn new() -> Self {
        dates::pretend("2026-12-31");
        Shop(App::test(This, env!("CARGO_MANIFEST_DIR"), "ko"))
    }

    fn ask(&self, method: &str, args: Value) -> Result<Value, String> {
        crate::app::ask(&self.0, "me", method, &args).map_err(|e| e.1)
    }

    fn call(&self, method: &str, args: Value) -> Value {
        self.ask(method, args.clone()).unwrap_or_else(|e| panic!("{method} {args}: {e}"))
    }

    fn no(&self, method: &str, args: Value) -> String {
        match self.ask(method, args.clone()) {
            Err(why) => why,
            Ok(out) => panic!("{method} {args} was not refused: {out}"),
        }
    }

    fn sql(&self, sql: &str) {
        self.0.db().unwrap().execute_batch(sql).unwrap();
    }

    fn vendor(&self, name: &str) -> i64 {
        id(&self.call("vendors.save", json!({ "name": name }))["vendor"])
    }

    /// An item without tax that costs `cost` won.
    fn item(&self, name: &str, vendor: i64, cost: i64) -> i64 {
        id(&self.call("items.save", json!({ "name": name, "vendor_id": vendor, "cost": cost * 10_000, "tax": 0 }))["item"])
    }

    fn price(&self, vendor: i64, item: i64, min: i64, price: i64, lead: i64) -> i64 {
        id(&self.call("prices.save", json!({ "vendor_id": vendor, "item_id": item, "min_qty": min * 1000, "price": price * 10_000, "lead_days": lead }))["price"])
    }

    /// A draft with whole quantities.
    fn draft(&self, vendor: i64, lines: &[(i64, i64)]) -> Value {
        let lines: Vec<Value> = lines.iter().map(|(item, qty)| json!({ "item_id": item, "qty": qty * 1000 })).collect();
        self.call("orders.create", json!({ "vendor_id": vendor, "lines": lines }))["order"].clone()
    }

    fn order(&self, vendor: i64, lines: &[(i64, i64)]) -> Value {
        let draft = self.draft(vendor, lines);
        self.call("orders.confirm", json!({ "ids": [draft["id"]] }))["order"].clone()
    }

    fn get(&self, order: &Value) -> Value {
        self.call("orders.get", json!({ "id": order["id"] }))["order"].clone()
    }

    fn receipt(&self, id: &Value) -> Value {
        self.call("receipts.get", json!({ "id": id }))["receipt"].clone()
    }

    fn open_receipt(&self, order: &Value) -> Value {
        let order = self.get(order);
        let open = order["receipts"].as_array().unwrap().iter().find(|r| r["state"] == "open").expect("an open receipt").clone();
        self.receipt(&open["id"])
    }

    /// Writes whole quantities on the open receipt of an order and completes it.
    fn receive(&self, order: &Value, came: &[i64], rest: Value) -> Value {
        let receipt = self.open_receipt(order);
        for (line, qty) in receipt["lines"].as_array().unwrap().iter().zip(came) {
            self.call("receipts.line", json!({ "id": line["id"], "field": "qty", "value": qty * 1000 }));
        }
        let rev = self.receipt(&receipt["id"])["rev"].clone();
        self.call(if rest == "close" { "receipts.close" } else { "receipts.complete" }, json!({ "id": receipt["id"], "rev": rev, "rest": rest }))
    }

    fn stock(&self, item: i64) -> i64 {
        self.call("items.get", json!({ "id": item }))["item"]["stock"].as_i64().unwrap()
    }

    fn bill_of(&self, order: &Value) -> Value {
        let made = self.call("bills.from_orders", json!({ "ids": [order["id"]] }));
        self.bill(&made["bills"][0]["id"])
    }

    fn bill(&self, id: &Value) -> Value {
        self.call("bills.get", json!({ "id": id }))["bill"].clone()
    }

    fn post(&self, bill: &Value) -> Value {
        self.call("bills.post", json!({ "id": bill["id"], "rev": self.bill(&bill["id"])["rev"] }))["bill"].clone()
    }
}

fn id(v: &Value) -> i64 {
    v["id"].as_i64().unwrap()
}

/// The values of one field of all rows.
fn all(rows: &Value, field: &str) -> Vec<Value> {
    rows.as_array().unwrap().iter().map(|r| r[field].clone()).collect()
}
