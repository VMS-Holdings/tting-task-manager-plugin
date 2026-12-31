//! The lines of requests, quote requests and orders: the same item everywhere, with what each document adds.
use crate::books::cx::{Cx, Row, fault, opt_id};
use crate::books::fields::{self, ITEM, Kind, Spec};
use crate::num;
use plugin_kit::rpc::{Out, USER_ERROR, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

pub const TOP: usize = 500;

/// The columns every table of lines has.
pub const COLUMNS: &[&str] = &[
    "part_id",
    "number",
    "number_kind",
    "name",
    "spec",
    "maker",
    "gear",
    "model",
    "serial",
    "unit",
    "qty",
    "memo",
    "hazard",
];

/// What an order adds to a line.
pub const PRICED: &Spec = &[
    ("price", Kind::Price),
    ("discount", Kind::Off),
    ("discount_pct", Kind::Pct),
    ("days", Kind::Days(3650)),
    ("quality", Kind::Code("quality", fields::QUALITIES)),
];

pub struct Table {
    pub name: &'static str,
    pub owner: &'static str,
    /// As the table `files` calls the document.
    pub files: &'static str,
    pub more: &'static Spec,
}

pub const REQUEST: Table = Table {
    name: "request_lines",
    owner: "request_id",
    files: "request",
    more: &[],
};
pub const QUOTE: Table = Table {
    name: "quote_request_lines",
    owner: "quote_request_id",
    files: "quote_request",
    more: &[],
};
pub const ORDER: Table = Table {
    name: "order_lines",
    owner: "order_id",
    files: "order",
    more: PRICED,
};

pub fn of(cx: &Cx, t: &Table, id: i64) -> Out<Vec<Row>> {
    cx.rows(
        &format!(
            "SELECT * FROM {} WHERE {} = ?1 ORDER BY no, id",
            t.name, t.owner
        ),
        [id],
    )
}

/// An error of one line, with its place in the table.
pub fn at<T>(cx: &Cx, no: usize, r: Out<T>) -> Out<T> {
    r.map_err(|e| {
        if e.0 == USER_ERROR {
            fault("bad.line", json!({ "no": no, "why": cx.say(&e) }))
        } else {
            e
        }
    })
}

/// Not both kinds of discount, and none larger than the price.
pub fn check_price(row: &Row) -> Out<()> {
    if row.o("discount").is_some() && row.o("discount_pct").is_some() {
        return Err(user("bad.two_discounts"));
    }
    if row.n("discount") > row.n("price") {
        return Err(user("bad.discount_over_price"));
    }
    Ok(())
}

/// The lines as they are to be: those with an `id` of `old` change, the others are new. A new one of a part starts from the part.
pub fn read(cx: &Cx, t: &Table, given: &[Value], old: &[Row]) -> Out<Vec<Row>> {
    if given.len() > TOP {
        return Err(fault("bad.lines_many", json!({ "n": TOP })));
    }
    let mut old: HashMap<i64, &Row> = old.iter().map(|r| (r.n("id"), r)).collect();
    given
        .iter()
        .enumerate()
        .map(|(i, v)| at(cx, i + 1, one(cx, t, v, &mut old)))
        .collect()
}

fn one(cx: &Cx, t: &Table, v: &Value, old: &mut HashMap<i64, &Row>) -> Out<Row> {
    let part = match opt_id(v, "part_id") {
        Some(id) => cx.row("parts", id)?,
        None => None,
    };
    let mut row = match opt_id(v, "id").and_then(|id| old.remove(&id)) {
        Some(r) => r.clone(),
        None => part
            .as_ref()
            .map(|p| p.only(COLUMNS).without(&["memo"]))
            .unwrap_or_default(),
    };
    fields::merge(cx, ITEM, v, &mut row)?;
    fields::merge(cx, t.more, v, &mut row)?;
    if v.get("part_id").is_some() || !row.0.contains_key("part_id") {
        row.put("part_id", part.map(|p| p.n("id")));
    }
    if !t.more.is_empty() {
        check_price(&row)?;
    }
    Ok(row)
}

/// Makes the lines of a document these, in this order.
pub fn write(cx: &Cx, t: &Table, owner: i64, rows: &[Row]) -> Out<()> {
    let keep: Vec<i64> = rows.iter().filter_map(|r| r.o("id")).collect();
    let keep = json!(keep).to_string();
    let gone = format!(
        "SELECT id FROM {} WHERE {} = ?1 AND id NOT IN (SELECT value FROM json_each(?2))",
        t.name, t.owner
    );
    cx.run(&format!("UPDATE files SET line_id = NULL WHERE owner = ?3 AND owner_id = ?1 AND line_id IN ({gone})"), (owner, &keep, t.files))?;
    cx.run(
        &format!("DELETE FROM {} WHERE id IN ({gone})", t.name),
        (owner, &keep),
    )?;
    for (i, r) in rows.iter().enumerate() {
        let mut row = r.clone().without(&["id"]);
        row.put("no", i as i64 + 1);
        row.put(t.owner, owner);
        match r.o("id") {
            Some(id) => cx.update(t.name, id, &row)?,
            None => _ = cx.insert(t.name, &row)?,
        }
    }
    Ok(())
}

/// The item of the contract.
pub fn item(row: &Row) -> Value {
    let mut out = fields::view(ITEM, row);
    for key in ["id", "no", "part_id"] {
        out.insert(key.into(), row.v(key));
    }
    Value::Object(out)
}

/// `Nozzle 4 EA, Gasket 6 SET`, for the window that asks which version to keep.
fn words(rows: &[Row]) -> String {
    let mut all: Vec<String> = rows
        .iter()
        .map(|r| {
            let price = if r.o("price").is_some() {
                format!(" × {}", num::text(r.n("price").into(), num::PRICE))
            } else {
                String::new()
            };
            format!(
                "{} {} {}{price}",
                r.s("name"),
                num::text(r.n("qty").into(), num::QTY),
                r.s("unit")
            )
        })
        .collect();
    if all.len() > 8 {
        all.truncate(8);
        all.push("…".into());
    }
    all.join(", ")
}

/// One entry for `conflict` when the lines differ in anything a person can write.
pub fn differ(t: &Table, now: &[Row], mine: &[Row]) -> Option<Value> {
    let plain = |rows: &[Row]| -> Vec<Row> {
        let keys: Vec<&str> = COLUMNS
            .iter()
            .copied()
            .chain(t.more.iter().map(|(k, _)| *k))
            .collect();
        rows.iter().map(|r| r.only(&keys)).collect()
    };
    (plain(now) != plain(mine)).then(|| json!({ "field": "lines", "label": "field.lines", "now": words(now), "mine": words(mine) }))
}

/// Whether the papers on hazardous material are complete. A declaration and its statement go together: one without the other holds
/// the document back, neither for a hazardous line is only told. A file of the whole document counts for every line.
pub fn papers(cx: &Cx, t: &Table, id: i64, rows: &[Row]) -> Out<Value> {
    let sql = "SELECT line_id, NULL AS part_id, kind FROM files WHERE owner = ?1 AND owner_id = ?2 AND kind IN ('md', 'sdoc')
        UNION ALL SELECT NULL, owner_id, kind FROM files WHERE owner = 'part' AND kind IN ('md', 'sdoc')
        AND owner_id IN (SELECT value FROM json_each(?3))";
    let parts: Vec<i64> = rows.iter().filter_map(|r| r.o("part_id")).collect();
    let files = cx.rows(sql, (t.files, id, json!(parts).to_string()))?;
    let whole = |kind: &str| {
        files
            .iter()
            .any(|f| f.s("kind") == kind && f.o("line_id").is_none() && f.o("part_id").is_none())
    };
    let (mut block, mut says) = (false, vec![]);
    for r in rows {
        let own = |kind: &str| {
            files.iter().any(|f| {
                f.s("kind") == kind
                    && (f.o("line_id") == r.o("id") && f.o("line_id").is_some()
                        || f.o("part_id") == r.o("part_id") && f.o("part_id").is_some())
            })
        };
        let (md, sdoc) = (own("md"), own("sdoc"));
        let key = match (md, sdoc) {
            (true, false) if !whole("sdoc") => "papers.no_sdoc",
            (false, true) if !whole("md") => "papers.no_md",
            (false, false) if r.on("hazard") && !(whole("md") && whole("sdoc")) => "papers.none",
            _ => continue,
        };
        block |= key != "papers.none";
        says.push(json!({ "key": key, "vars": { "name": r.s("name") } }));
    }
    Ok(json!({ "block": block, "says": says }))
}

pub fn files(cx: &Cx, owner: &str, id: i64) -> Out<Value> {
    let rows = cx.rows("SELECT id, name, kind, size, line_id FROM files WHERE owner = ?1 AND owner_id = ?2 ORDER BY id", (owner, id))?;
    Ok(rows.into_iter().map(|r| Value::Object(r.0)).collect())
}
