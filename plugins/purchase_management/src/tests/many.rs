use super::*;
use std::time::Instant;

const LIMIT_MS: u128 = if cfg!(debug_assertions) { 5_000 } else { 1_000 };

/// Ten thousand of each: no list takes a second in the build people use.
#[test]
fn lists_stay_quick_with_ten_thousand() {
    let shop = Shop::new();
    shop.vendor("처음");
    shop.sql(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000)
         INSERT INTO vendors (id, name, created_at) SELECT i + 10, 'vendor ' || i, 0 FROM n WHERE i <= 1000;
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000)
         INSERT INTO items (id, name, code, category, cost, vendor_id, created_at) SELECT i, 'item ' || i, 'C' || i, 'c' || (i % 9), 10000000, 11 + i % 1000, 0 FROM n;
         INSERT INTO prices (vendor_id, item_id, min_qty, price, lead_days) SELECT vendor_id, id, 1000, 9000000, 4 FROM items;
         INSERT INTO rules (item_id, min_qty, max_qty) SELECT id, 5000, 9000 FROM items;
         INSERT INTO moves (item_id, day, qty, kind, at) SELECT i.id, date('2026-12-31', '-' || (d.id * 7) || ' days'), -1000, 'use', 0 FROM items i, (SELECT id FROM items LIMIT 10) d;
         INSERT INTO orders (id, number, vendor_id, state, deadline, created_at, confirmed_at, confirmed_day, arrival, due, total, net, received, billed, buyer)
           SELECT id, 'P' || id, 11 + id % 1000, CASE WHEN id % 3 = 0 THEN 'draft' ELSE 'order' END, '2026-12-01', 1796000000000, 1796500000000, CASE WHEN id % 3 = 0 THEN '' ELSE date('2026-12-31', '-' || (id % 360) || ' days') END,
             '2026-12-30', CASE WHEN id % 3 = 1 THEN '2026-12-30' ELSE '' END, 5000, 5000, CASE WHEN id % 3 = 0 THEN '' WHEN id % 3 = 1 THEN 'none' ELSE 'all' END, CASE WHEN id % 3 = 0 THEN '' WHEN id % 3 = 1 THEN 'nothing' ELSE 'waiting' END, 'me' FROM items;
         INSERT INTO order_lines (order_id, kind, pos, item_id, name, code, qty, price, arrival, promised)
           SELECT o.id, 'item', p.id, 1 + (o.id * 5 + p.id) % 10000, 'item', 'C' || p.id, 1000, 10000000, '2026-12-30', CASE WHEN o.state = 'order' THEN '2026-12-30' ELSE '' END FROM orders o, (SELECT id FROM items LIMIT 5) p;
         INSERT INTO receipts (id, number, order_id, state, due, done_day, created_at) SELECT id, 'IN' || id, id, CASE WHEN id % 3 = 1 THEN 'open' ELSE 'done' END, '2026-12-30', '2026-12-30', 0 FROM orders WHERE state = 'order';
         INSERT INTO receipt_lines (receipt_id, order_line_id, due_qty, qty) SELECT order_id, id, qty, qty FROM order_lines WHERE order_id IN (SELECT id FROM receipts);
         INSERT INTO bills (id, number, vendor_id, day, due, state, net, total, created_at) SELECT id, 'BILL/' || id, 11 + id % 1000, '2026-10-01', date('2026-12-31', (40 - id % 200) || ' days'), 'posted', 5000, 5000, 0 FROM items;
         INSERT INTO bill_lines (bill_id, pos, name, qty, price) SELECT id, 1, 'x', 1000, 50000000 FROM bills;",
    );
    let mut slow = vec![];
    for (method, args) in [
        ("orders.summary", json!({})),
        ("orders.list", json!({})),
        ("orders.list", json!({ "q": "item", "offset": 9_000 })),
        ("orders.list", json!({ "q": "없는 말", "mine": true })),
        ("orders.list", json!({ "group": "vendor" })),
        ("orders.list", json!({ "tile": "late", "group": "confirmed_month" })),
        ("orders.calendar", json!({ "from": "2026-12-01", "to": "2026-12-31" })),
        ("orders.get", json!({ "id": 1 })),
        ("orders.prices", json!({ "order_id": 1 })),
        ("catalog.get", json!({ "order_id": 3, "all": true, "days": 14 })),
        ("need.list", json!({ "show": "all" })),
        ("need.info", json!({ "item_id": 5 })),
        ("receipts.list", json!({ "q": "item" })),
        ("receipts.get", json!({ "id": 1 })),
        ("bills.summary", json!({})),
        ("bills.list", json!({ "q": "vendor" })),
        ("bills.match", json!({ "id": 1 })),
        ("owed.get", json!({})),
        ("vendors.list", json!({})),
        ("vendors.get", json!({ "id": 11 })),
        ("items.list", json!({ "vendor_id": 11 })),
        ("items.get", json!({ "id": 5 })),
        ("report.get", json!({ "by": "item" })),
        ("report.get", json!({ "by": "day", "value": "qty" })),
        ("rules.set", json!({ "item_id": 5, "min": 6_000 })),
        ("need.order", json!({ "items": null })),
    ] {
        let from = Instant::now();
        shop.call(method, args.clone());
        let ms = from.elapsed().as_millis();
        println!("{ms:>5} ms  {method} {args}");
        // Putting ten thousand items into a thousand orders is no list.
        if ms > LIMIT_MS && method != "need.order" {
            slow.push(method);
        }
    }
    assert!(slow.is_empty(), "{slow:?}");
}
