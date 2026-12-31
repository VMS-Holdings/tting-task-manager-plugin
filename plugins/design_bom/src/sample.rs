//! The sample: a made-up folding cart whose parts, changes, lots and suppliers show each thing there is to look after.
//! It is made by the same functions as the person's own data, with the clock set back.
mod drawings;

use crate::app::Cx;
use crate::history::{self, Mark};
use crate::model::{self, item, plus, rows};
use crate::{changes, docs, items, lots, out};
use drawings::{Shape, Title};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const HOUR: i64 = 60 * 60 * 1000;

/// The same storage some hours ago. What is made through it belongs to the sample.
fn ago<'a>(cx: &Cx<'a>, hours: i64) -> Cx<'a> {
    let at = cx.at - hours * HOUR;
    let today = if hours % 24 == 0 { plus(&cx.today, -hours / 24) } else { model::day_of(at) };
    Cx { c: cx.c, env: cx.env.clone(), today, at, by: "me", sample: true }
}

struct Story<'a> {
    cx: &'a Cx<'a>,
    items: HashMap<&'static str, i64>,
    suppliers: Vec<i64>,
}

/// key, category, outside number, unit, weight
const ITEMS: [(&str, &str, &str, &str, &str); 12] = [
    ("cart", "product", "", "ea", "28.5"),
    ("drive", "assembly", "DRV-200", "ea", "9.84"),
    ("frame", "assembly", "", "ea", "7.2"),
    ("bracket", "made", "", "ea", "0.36"),
    ("housing", "made", "", "ea", "0.4"),
    ("plate", "made", "", "ea", "1.15"),
    ("motor", "bought", "HM-350", "ea", "3.1"),
    ("battery", "bought", "BP-2410", "ea", "4.6"),
    ("controller", "electric", "MC-36", "ea", "0.42"),
    ("bolt", "fastener", "", "ea", "0.008"),
    ("nut", "fastener", "", "ea", "0.003"),
    ("pipe", "raw", "", "m", ""),
];

/// key, the item it shows, first file, material, scale
const DRAWINGS: [(&str, &str, Shape, &str, &str); 6] = [
    ("bracket", "bracket", Shape::BracketA, "AL6061-T6", "2:1"),
    ("housing", "housing", Shape::HousingA, "AL6061-T6", "2:1"),
    ("plate", "plate", Shape::Plate, "AL5052 t4", "1:2"),
    ("drive", "drive", Shape::Drive, "-", "1:3"),
    ("frame", "frame", Shape::Frame, "-", "1:5"),
    ("cart", "cart", Shape::Cart, "-", "1:8"),
];

impl Story<'_> {
    fn t(&self, key: &str) -> String {
        self.cx.t(&format!("sample.data.{key}"), &[])
    }

    fn id(&self, key: &str) -> i64 {
        self.items.get(key).copied().unwrap_or(0)
    }

    /// Items with their BOM and drawings, a month ago.
    fn items(&mut self) -> Out<()> {
        let cx = &ago(self.cx, 30 * 24);
        for (key, category, ext, unit, weight) in ITEMS {
            let ext = if items::ext_free(cx, ext, None)? { ext } else { "" };
            let labels = if ["cart", "drive"].contains(&key) { json!([self.t("label_drive"), self.t("label_cart")]) } else { json!([]) };
            let fields = json!({ "name": self.t(key), "descr": self.t(&format!("{key}_about")), "category": category, "ext": ext, "unit": unit, "weight": weight, "labels": labels });
            self.items.insert(key, items::create(cx, &fields)?);
        }
        let row = |key: &str, qty: &str, seq: &str, refs: &str| json!({ "item": self.id(key), "qty": qty, "seq": seq, "refs": refs });
        let mut housing = row("housing", "2", "20", "H1, H2");
        housing["note"] = json!(self.t("note_bearing"));
        let mut pipe = row("pipe", "3.6", "20", "");
        pipe["note"] = json!(self.t("note_pipe"));
        let boms = [
            ("drive", json!([row("bracket", "2", "10", "BR1, BR2"), housing, row("motor", "2", "30", "M1, M2"), row("controller", "1", "40", "U1"), row("bolt", "4", "50", ""), row("nut", "4", "60", "")])),
            ("frame", json!([row("plate", "2", "10", ""), pipe])),
            ("cart", json!([row("drive", "1", "10", ""), row("frame", "1", "20", ""), row("battery", "1", "30", "BT1")])),
        ];
        for (key, bom) in boms {
            items::save(cx, &json!({ "id": self.id(key), "bom": bom }))?;
        }
        let photo = docs::store(&cx.env, drawings::photo().as_bytes())?;
        history::edit(cx, self.id("cart"), Mark::default(), || {
            cx.c.execute("UPDATE items SET photo = ?2 WHERE id = ?1", (self.id("cart"), photo))?;
            Ok(())
        })?;
        self.drawings()
    }

    fn drawings(&mut self) -> Out<()> {
        let cx = &ago(self.cx, 29 * 24);
        for (key, of, shape, material, scale) in DRAWINGS {
            let name = self.t(&format!("doc_{key}"));
            let doc = items::create(cx, &json!({ "name": name, "category": "doc" }))?;
            history::edit(cx, doc, Mark { log: None, ..Mark::default() }, || {
                cx.c.execute("UPDATE items SET draws = ?2 WHERE id = ?1", (doc, self.id(of)))?;
                self.file(cx, doc, shape, ("A", material, scale), &self.t("memo_first"))
            })?;
            docs::link(cx, &json!({ "item": self.id(of), "docs": [doc] }))?;
            self.items.insert(match key {
                "bracket" => "doc_bracket",
                "housing" => "doc_housing",
                _ => continue,
            }, doc);
        }
        Ok(())
    }

    fn file(&self, cx: &Cx, doc: i64, shape: Shape, (rev, material, scale): (&str, &str, &str), memo: &str) -> Out<()> {
        let i = item(cx, doc)?;
        let heads = ["number", "name", "rev", "day"].map(|k| cx.t(&format!("field.{k}"), &[]));
        let title = Title { number: &i.number, name: &i.name, rev, day: &cx.today, heads, material, scale };
        docs::put_file(cx, &i, &format!("{}_{rev}.svg", i.number), drawings::svg(shape, &title).as_bytes(), memo).map(|_| ())
    }

    fn suppliers(&mut self) -> Out<()> {
        let cx = &ago(self.cx, 30 * 24);
        for n in 1..=3 {
            let fields = json!({ "name": self.t(&format!("supplier{n}")), "person": self.t(&format!("person{n}")), "mail": format!("supplier{n}@example.com") });
            self.suppliers.push(out::save_supplier(cx, &fields)?["id"].as_i64().unwrap_or(0));
        }
        Ok(())
    }

    /// Submits a change and approves it, and gives the deliveries made from it.
    fn approve(&self, cx: &Cx, change: &Value) -> Out<Vec<i64>> {
        changes::submit(cx, &json!({ "id": change["id"] }))?;
        changes::decide(cx, &json!({ "id": change["id"], "decision": "yes", "memo": self.t("memo_yes") }))?;
        model::ids(cx, "SELECT id FROM deliveries WHERE change = ?1 ORDER BY supplier", &[change["id"].as_i64().into()])
    }

    fn first_release(&self) -> Out<()> {
        let cx = &ago(self.cx, 28 * 24);
        let status = |key: &str| if key == "controller" { "proto" } else { "prod" };
        let lines: Vec<Value> =
            ITEMS.iter().filter(|i| i.0 != "pipe").map(|i| json!({ "item": self.id(i.0), "next_status": status(i.0) })).collect();
        let change = changes::save(cx, &json!({ "kind": "eco", "name": self.t("eco1"), "descr": self.t("eco1_about"), "lines": lines }))?;
        self.approve(cx, &change)?;
        for (n, parts) in [(0, vec!["housing"]), (1, vec!["housing"]), (2, vec!["housing", "plate"])] {
            let cx = &ago(self.cx, 27 * 24);
            let lines: Vec<Value> = parts.iter().map(|k| json!({ "item": self.id(k) })).collect();
            let made = out::save(cx, &json!({ "supplier": self.suppliers[n], "items": lines, "message": self.t("message") }))?;
            let delivery = made["id"].as_i64().unwrap_or(0);
            out::sent(cx, &json!({ "id": delivery, "how": "mail" }))?;
            self.confirm(&ago(self.cx, 26 * 24), delivery, n, "14:20")?;
        }
        Ok(())
    }

    fn confirm(&self, cx: &Cx, delivery: i64, supplier: usize, time: &str) -> Out<()> {
        let d = out::one(cx, delivery)?;
        let one = |l: &Value| json!({ "line": l["id"], "kind": "confirmed", "time": time, "person": self.t(&format!("person{}", supplier + 1)), "note": self.t("reply") });
        out::ack(cx, &json!({ "rows": rows(&d, "lines").iter().map(one).collect::<Vec<_>>() })).map(|_| ())
    }

    /// Makes a lot and gives its id. `due` counts from the real today.
    fn lot(&self, days: i64, of: &str, qty: i64, due: i64, label: &str, state: &str) -> Out<i64> {
        let cx = &ago(self.cx, days * 24);
        let labels = if label.is_empty() { json!([]) } else { json!([self.t(label)]) };
        let lot = lots::make(cx, &json!({ "item": self.id(of), "qty": qty, "due": plus(&self.cx.today, due), "labels": labels, "children": true }))?["id"].clone();
        if state != "wait" {
            lots::save(&ago(self.cx, days * 24 - 5), &json!({ "id": lot, "state": state }))?;
        }
        Ok(lot.as_i64().unwrap_or(0))
    }

    fn number(&self, lot: i64) -> Out<i64> {
        Ok(db::count(self.cx.c, "SELECT n FROM lots WHERE id = ?1", [lot])?)
    }

    /// A wider bearing seat: approved, one supplier confirmed, one is late, one still has the old version.
    fn housing_change(&self, first_lot: i64) -> Out<()> {
        let cx = &ago(self.cx, 13 * 24);
        items::save(cx, &json!({ "id": self.id("housing"), "weight": "0.42", "descr": self.t("housing_about_b") }))?;
        self.new_file(cx, "doc_housing", Shape::HousingB, "memo_housing")?;
        let eff = json!({ "by_date": true, "start": plus(&self.cx.today, -10), "end": plus(&self.cx.today, -6), "by_lot": true, "lot": first_lot });
        let cx = &ago(self.cx, 12 * 24);
        let change = changes::save(cx, &json!({ "kind": "eco", "name": self.t("eco2"), "descr": self.t("eco2_about"), "eff": eff,
            "lines": [{ "item": self.id("housing"), "next_status": "prod" }], "suppliers": &self.suppliers[..2] }))?;
        for (n, delivery) in self.approve(cx, &change)?.into_iter().enumerate() {
            let cx = &ago(self.cx, 10 * 24);
            out::save(cx, &json!({ "id": delivery, "reply_due": plus(&self.cx.today, -3) }))?;
            out::sent(cx, &json!({ "id": delivery, "how": "mail" }))?;
            if n == 0 {
                self.confirm(&ago(self.cx, 9 * 24), delivery, n, "10:12")?;
            }
        }
        Ok(())
    }

    fn new_file(&self, cx: &Cx, doc: &str, shape: Shape, memo: &str) -> Out<()> {
        let doc = self.id(doc);
        history::edit(cx, doc, Mark { log: Some("doc_file"), ..Mark::default() }, || self.file(cx, doc, shape, ("B", "AL6061-T6", "2:1"), &self.t(memo)))?;
        Ok(())
    }

    /// Holes further out and six bolts: waits for an approval.
    fn bracket_change(&self, last_lot: i64) -> Out<Value> {
        let cx = &ago(self.cx, 3 * 24);
        items::save(cx, &json!({ "id": self.id("bracket"), "descr": self.t("bracket_about_b") }))?;
        self.new_file(cx, "doc_bracket", Shape::BracketB, "memo_bracket")?;
        let drive = history::snap(cx, self.id("drive"))?;
        let six = |r: &Value| {
            let more = [self.id("bolt"), self.id("nut")].iter().any(|i| r["item"] == *i);
            let qty = if more { "6".into() } else { model::qty_text(r["qty"].as_i64().unwrap_or(0)) };
            json!({ "key": r["key"], "item": r["item"], "qty": qty, "seq": r["seq"], "refs": r["refs"], "note": r["note"] })
        };
        items::save(cx, &json!({ "id": self.id("drive"), "bom": rows(&drive, "bom").iter().map(six).collect::<Vec<_>>() }))?;
        let eff = json!({ "by_date": true, "start": plus(&self.cx.today, 7), "end": plus(&self.cx.today, 11), "by_lot": true, "lot": last_lot + 1 });
        let lines = json!([{ "item": self.id("bracket"), "next_status": "prod" }, { "item": self.id("drive"), "next_status": "prod" }]);
        changes::save(&ago(self.cx, 26), &json!({ "kind": "eco", "name": self.t("eco3"), "descr": self.t("eco3_about"), "eff": eff, "lines": lines, "suppliers": &self.suppliers[..2] }))
    }

    /// Thicker pipes: still a draft, and the pipe has no version yet.
    fn pipe_change(&self) -> Out<()> {
        let cx = &ago(self.cx, 12);
        items::save(cx, &json!({ "id": self.id("frame"), "descr": self.t("frame_about_b") }))?;
        let lines = json!([{ "item": self.id("pipe") }, { "item": self.id("frame"), "next_status": "prod" }]);
        changes::save(cx, &json!({ "kind": "eco", "name": self.t("eco4"), "descr": self.t("eco4_about"), "lines": lines })).map(|_| ())
    }
}

fn has_sample(cx: &Cx) -> Out<bool> {
    Ok(db::count(cx.c, "SELECT count(*) FROM items WHERE sample = 1", [])? > 0)
}

pub fn load(cx: &Cx) -> Rpc {
    if has_sample(cx)? {
        return Ok(json!({ "added": 0 }));
    }
    let mut story = Story { cx, items: HashMap::new(), suppliers: vec![] };
    story.items()?;
    story.suppliers()?;
    story.first_release()?;
    let done = story.lot(26, "drive", 600, -20, "", "run")?;
    lots::save(&ago(cx, 20 * 24), &json!({ "id": done, "state": "done" }))?;
    let old = story.lot(20, "housing", 200, 13, "supplier2", "run")?;
    story.housing_change(story.number(old)?)?;
    story.lot(8, "housing", 400, 16, "supplier1", "run")?;
    let last = story.lot(2, "cart", 50, 29, "label_first", "wait")?;
    let open = story.bracket_change(story.number(last)?)?;
    story.pipe_change()?;
    changes::submit(&ago(cx, 5), &json!({ "id": open["id"] }))?;
    Ok(json!({ "added": db::count(cx.c, "SELECT count(*) FROM items WHERE sample = 1", [])? }))
}

// ---------- taking it away ----------
/// Sample rows something of the person's own needs, with everything those need. They become the person's.
fn keep(cx: &Cx) -> Out<usize> {
    let items = "WITH RECURSIVE need (id) AS (
        SELECT b.child FROM bom b JOIN items p ON p.id = b.parent WHERE p.sample = 0
        UNION SELECT l.doc FROM links l JOIN items p ON p.id = l.item WHERE p.sample = 0
        UNION SELECT draws FROM items WHERE sample = 0 AND draws IS NOT NULL
        UNION SELECT l.item FROM change_lines l JOIN changes c ON c.id = l.change WHERE c.sample = 0
        UNION SELECT item FROM lots WHERE sample = 0
        UNION SELECT r.item FROM lot_rows r JOIN lots l ON l.id = r.lot WHERE l.sample = 0
        UNION SELECT l.item FROM delivery_lines l JOIN deliveries d ON d.id = l.delivery WHERE d.sample = 0
        UNION SELECT b.child FROM bom b JOIN need n ON b.parent = n.id
        UNION SELECT l.doc FROM links l JOIN need n ON l.item = n.id
      ) UPDATE items SET sample = 0 WHERE sample = 1 AND id IN (SELECT id FROM need)";
    let suppliers = "UPDATE suppliers SET sample = 0 WHERE sample = 1 AND (id IN (SELECT supplier FROM deliveries WHERE sample = 0)
        OR id IN (SELECT x.supplier FROM change_suppliers x JOIN changes c ON c.id = x.change WHERE c.sample = 0))";
    Ok(cx.c.execute(items, [])? + cx.c.execute(suppliers, [])?)
}

/// Numbers go on from the highest one that is left.
fn recount(cx: &Cx) -> Out<()> {
    cx.c.execute("DELETE FROM counters", [])?;
    cx.c.execute_batch(
        "INSERT INTO counters (key, n) SELECT substr(number, 1, 3), max(CAST(substr(number, 5) AS INTEGER)) FROM items GROUP BY 1;
         INSERT INTO counters (key, n) SELECT kind, max(CAST(substr(number, 5) AS INTEGER)) FROM changes GROUP BY 1;
         INSERT INTO counters (key, n) SELECT 'lot', max(n) FROM lots HAVING count(*) > 0;",
    )?;
    Ok(())
}

pub fn clear(cx: &Cx) -> Rpc {
    let kept = keep(cx)?;
    let mut n = 0;
    for sql in [
        "DELETE FROM deliveries WHERE sample = 1",
        "DELETE FROM lots WHERE sample = 1",
        "DELETE FROM changes WHERE sample = 1",
        "DELETE FROM bom WHERE parent IN (SELECT id FROM items WHERE sample = 1)",
        "DELETE FROM items WHERE sample = 1",
        "DELETE FROM suppliers WHERE sample = 1",
    ] {
        n += cx.c.execute(sql, [])?;
    }
    recount(cx)?;
    // Ids are given out again, so nothing that stays may still name one that is gone.
    cx.c.execute_batch(
        "DELETE FROM log WHERE sample = 1 OR lot IS NOT NULL AND lot NOT IN (SELECT id FROM lots) OR delivery IS NOT NULL AND delivery NOT IN (SELECT id FROM deliveries);
         UPDATE releases SET change = NULL WHERE change NOT IN (SELECT id FROM changes);
         UPDATE history SET change = NULL WHERE change NOT IN (SELECT id FROM changes);",
    )?;
    for tab in ["changes", "lots", "suppliers", "deliveries"] {
        cx.c.execute(&format!("DELETE FROM edits WHERE tab = ?1 AND id NOT IN (SELECT id FROM {tab})"), [tab])?;
    }
    Ok(json!({ "n": n, "kept": kept }))
}

#[cfg(test)]
pub fn pictures(title: &str) -> Vec<String> {
    let heads = || ["No.", "Name", "Rev", "Date"].map(String::from);
    let one = |shape| drawings::svg(shape, &Title { number: "700-00001", name: title, rev: "A", day: "2026-12-30", heads: heads(), material: "AL6061-T6", scale: "1:1" });
    let shapes = [Shape::BracketA, Shape::BracketB, Shape::HousingA, Shape::HousingB, Shape::Plate, Shape::Drive, Shape::Frame, Shape::Cart];
    shapes.into_iter().map(one).chain([drawings::photo()]).collect()
}
